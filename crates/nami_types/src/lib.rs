use std::collections::{HashMap, HashSet};
use std::fmt;

use nami_lexer::Span;
use nami_parser::ast::{
    BinaryOp, BindingPattern, Block, ElseBranch, Expr, ExprKind, FunctionDecl, Item, Program, Stmt,
    TemplatePart, TypeExpr, TypeKind, UnaryOp,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Type {
    Int,
    Float,
    Bool,
    String,
    Void,
    Error,
    Null,
    Named(String),
    Nullable(Box<Type>),
    Tuple(Vec<Type>),
    /// Used internally for builtins like `println` that accept any single value.
    AnyBuiltin,
    Unknown,
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Type::Int => write!(f, "int"),
            Type::Float => write!(f, "float"),
            Type::Bool => write!(f, "bool"),
            Type::String => write!(f, "string"),
            Type::Void => write!(f, "void"),
            Type::Error => write!(f, "Error"),
            Type::Null => write!(f, "null"),
            Type::Named(name) => write!(f, "{name}"),
            Type::Nullable(inner) => write!(f, "{inner}?"),
            Type::Tuple(elems) => {
                let parts: Vec<String> = elems.iter().map(ToString::to_string).collect();
                write!(f, "[{}]", parts.join(", "))
            }
            Type::AnyBuiltin => write!(f, "any"),
            Type::Unknown => write!(f, "<unknown>"),
        }
    }
}

impl Type {
    pub fn is_nullable(&self) -> bool {
        matches!(self, Type::Nullable(_) | Type::Null)
    }

    pub fn unwrap_nullable(&self) -> Type {
        match self {
            Type::Nullable(inner) => (**inner).clone(),
            other => other.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeError {
    pub message: String,
    pub span: Span,
}

impl fmt::Display for TypeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Type error at {}:{}: {}",
            self.span.line, self.span.col, self.message
        )
    }
}

impl std::error::Error for TypeError {}

#[derive(Debug, Clone)]
pub struct FnSig {
    pub params: Vec<Type>,
    pub return_type: Type,
}

#[derive(Debug, Clone)]
pub struct StructFieldInfo {
    pub name: String,
    pub ty: Type,
    pub immutable: bool,
}

#[derive(Debug, Clone)]
pub struct MethodSig {
    pub params: Vec<Type>, // excludes receiver `self`
    pub return_type: Type,
    pub is_mutating: bool,
}

#[derive(Debug, Clone)]
struct Binding {
    ty: Type,
    mutable: bool,
    /// If set, this binding came from `[val, err]` destructuring where `err` is `Error?`.
    /// Accessing this binding is forbidden until the named `err` binding is narrowed to `null`.
    guarded_by_err: Option<String>,
    /// Tracks whether a nullable binding is currently narrowed to non-null or null.
    narrowed_non_null: bool,
}

#[derive(Debug, Clone)]
struct Scope {
    bindings: HashMap<String, Binding>,
}

pub struct TypeChecker {
    structs: HashMap<String, Vec<StructFieldInfo>>,
    functions: HashMap<String, FnSig>,
    methods: HashMap<(String, String), MethodSig>,
    scopes: Vec<Scope>,
    current_return: Type,
    pub errors: Vec<TypeError>,
}

pub fn check(program: &Program) -> Result<(), Vec<TypeError>> {
    let mut checker = TypeChecker::new();
    checker.check_program(program);
    if checker.errors.is_empty() {
        Ok(())
    } else {
        Err(checker.errors)
    }
}

impl Default for TypeChecker {
    fn default() -> Self {
        Self::new()
    }
}

impl TypeChecker {
    pub fn new() -> Self {
        let mut functions = HashMap::new();
        // Minimal v0.1 builtins matching the spec examples
        functions.insert(
            "println".to_string(),
            FnSig {
                params: vec![Type::AnyBuiltin],
                return_type: Type::Void,
            },
        );
        functions.insert(
            "Error".to_string(),
            FnSig {
                params: vec![Type::String],
                return_type: Type::Error,
            },
        );

        Self {
            structs: HashMap::new(),
            functions,
            methods: HashMap::new(),
            scopes: Vec::new(),
            current_return: Type::Void,
            errors: Vec::new(),
        }
    }

    pub fn check_program(&mut self, program: &Program) {
        let mutating_methods = infer_mutating_methods(program);

        // Pass 1a: register all struct type declarations
        for item in &program.items {
            if let Item::TypeDecl(td) = item {
                if self.structs.contains_key(&td.name) {
                    self.error(format!("duplicate type declaration `{}`", td.name), td.span);
                    continue;
                }
                let mut fields = Vec::with_capacity(td.fields.len());
                let mut seen = HashMap::new();
                for f in &td.fields {
                    if seen.insert(f.name.clone(), ()).is_some() {
                        self.error(
                            format!("duplicate field `{}` in type `{}`", f.name, td.name),
                            f.span,
                        );
                        continue;
                    }
                    let base = resolve_type(&f.ty);
                    let final_ty = if f.optional && !matches!(base, Type::Nullable(_)) {
                        Type::Nullable(Box::new(base))
                    } else {
                        base
                    };
                    fields.push(StructFieldInfo {
                        name: f.name.clone(),
                        ty: final_ty,
                        immutable: f.immutable,
                    });
                }
                self.structs.insert(td.name.clone(), fields);
            }
        }

        // Pass 1b: register all top-level functions and extension methods
        for item in &program.items {
            let Item::Function(func) = item else {
                continue;
            };
            let return_type = func
                .return_type
                .as_ref()
                .map(resolve_type)
                .unwrap_or(Type::Void);

            if let Some(recv_expr) = &func.receiver {
                let recv_ty = resolve_type(recv_expr);
                let recv_key = type_key(&recv_ty);
                let params: Vec<Type> = func
                    .params
                    .iter()
                    .skip(1)
                    .map(|p| resolve_type(&p.ty))
                    .collect();
                let key = (recv_key.clone(), func.name.clone());
                if self.methods.contains_key(&key) {
                    self.error(
                        format!("duplicate method declaration `{recv_key}.{}`", func.name),
                        func.span,
                    );
                } else {
                    let is_mutating = mutating_methods.contains(&key);
                    self.methods.insert(
                        key,
                        MethodSig {
                            params,
                            return_type,
                            is_mutating,
                        },
                    );
                }
            } else {
                let params = func.params.iter().map(|p| resolve_type(&p.ty)).collect();
                if self.functions.contains_key(&func.name) {
                    self.error(
                        format!("duplicate function declaration `{}`", func.name),
                        func.span,
                    );
                } else {
                    self.functions.insert(
                        func.name.clone(),
                        FnSig {
                            params,
                            return_type,
                        },
                    );
                }
            }
        }

        // Pass 2: type-check function & method bodies
        for item in &program.items {
            let Item::Function(func) = item else {
                continue;
            };
            self.check_function(func);
        }
    }

    fn check_function(&mut self, func: &FunctionDecl) {
        let (param_types, return_type, is_method) = if let Some(recv_expr) = &func.receiver {
            let recv_ty = resolve_type(recv_expr);
            let recv_key = type_key(&recv_ty);
            let sig = self
                .methods
                .get(&(recv_key, func.name.clone()))
                .cloned()
                .expect("method signature registered in pass 1");
            let mut all_params = Vec::with_capacity(1 + sig.params.len());
            all_params.push(recv_ty);
            all_params.extend(sig.params);
            (all_params, sig.return_type, true)
        } else {
            let sig = self
                .functions
                .get(&func.name)
                .cloned()
                .expect("function signature registered in pass 1");
            (sig.params, sig.return_type, false)
        };

        self.current_return = return_type;
        self.push_scope();

        for (idx, (param, ty)) in func.params.iter().zip(param_types.into_iter()).enumerate() {
            // Inside a method, `self` mutability is auto-inferred from the body
            // (field-level `id!` immutability is still strictly enforced!).
            let mutable = is_method && idx == 0 && param.name == "self";
            self.define(
                param.name.clone(),
                Binding {
                    ty,
                    mutable,
                    guarded_by_err: None,
                    narrowed_non_null: false,
                },
            );
        }

        let always_returns = self.check_block(&func.body);
        if self.current_return != Type::Void && !always_returns {
            let display_name = if let Some(recv) = &func.receiver {
                format!("{}.{}", type_key(&resolve_type(recv)), func.name)
            } else {
                func.name.clone()
            };
            self.error(
                format!(
                    "function `{display_name}` declares return type `{}` but not all paths return a value",
                    self.current_return
                ),
                func.span,
            );
        }

        self.pop_scope();
    }

    /// Checks a block and returns `true` if every execution path through the block returns.
    fn check_block(&mut self, block: &Block) -> bool {
        self.push_scope();
        let mut always_returns = false;
        for stmt in &block.stmts {
            if self.check_stmt(stmt) {
                always_returns = true;
            }
        }
        self.pop_scope();
        always_returns
    }

    /// Checks a statement and returns `true` if it guarantees returning from the current function.
    fn check_stmt(&mut self, stmt: &Stmt) -> bool {
        match stmt {
            Stmt::VarDecl {
                mutable,
                pattern,
                ty,
                value,
                span,
            } => {
                let expected_opt = ty.as_ref().map(resolve_type);
                let val_ty = self.check_expr_with_expected(value, expected_opt.as_ref());
                match pattern {
                    BindingPattern::Ident(name) => {
                        let final_ty = if let Some(expected) = expected_opt {
                            if !is_assignable(&val_ty, &expected) {
                                self.error(
                                    format!(
                                        "cannot assign value of type `{val_ty}` to `{name}: {expected}`"
                                    ),
                                    value.span,
                                );
                            }
                            expected
                        } else if val_ty == Type::Null {
                            self.error(
                                format!(
                                    "cannot infer type of `{name}` from `null`; add an explicit nullable type annotation"
                                ),
                                *span,
                            );
                            Type::Unknown
                        } else {
                            val_ty
                        };
                        self.define(
                            name.clone(),
                            Binding {
                                ty: final_ty,
                                mutable: *mutable,
                                guarded_by_err: None,
                                narrowed_non_null: false,
                            },
                        );
                    }
                    BindingPattern::Tuple(names) => {
                        let elem_types = match &val_ty {
                            Type::Tuple(elems) => elems.clone(),
                            Type::Unknown => vec![Type::Unknown; names.len()],
                            other => {
                                self.error(
                                    format!(
                                        "cannot destructure non-tuple value of type `{other}`"
                                    ),
                                    value.span,
                                );
                                vec![Type::Unknown; names.len()]
                            }
                        };

                        if elem_types.len() != names.len() {
                            self.error(
                                format!(
                                    "tuple destructuring expects {} binding(s), but expression has {} element(s)",
                                    names.len(),
                                    elem_types.len()
                                ),
                                *span,
                            );
                        }

                        // Detect Go-style `[val, err]` where the second element is `Error?`
                        let guard_err_name = if names.len() == 2
                            && elem_types
                                .get(1)
                                .is_some_and(|t| matches!(t, Type::Nullable(inner) if **inner == Type::Error))
                        {
                            Some(names[1].clone())
                        } else {
                            None
                        };

                        for (idx, name) in names.iter().enumerate() {
                            let elem_ty = elem_types.get(idx).cloned().unwrap_or(Type::Unknown);
                            let guarded_by_err = if idx == 0 {
                                guard_err_name.clone()
                            } else {
                                None
                            };
                            self.define(
                                name.clone(),
                                Binding {
                                    ty: elem_ty,
                                    mutable: *mutable,
                                    guarded_by_err,
                                    narrowed_non_null: false,
                                },
                            );
                        }
                    }
                }
                false
            }
            Stmt::Assign {
                target,
                value,
                span,
            } => {
                let val_ty = self.check_expr(value);
                match &target.kind {
                    ExprKind::Ident(name) => {
                        let Some(binding) = self.lookup(name).cloned() else {
                            self.error(format!("undefined variable `{name}`"), target.span);
                            return false;
                        };
                        if !binding.mutable {
                            self.error(
                                format!(
                                    "cannot reassign `const` variable `{name}`; declare it with `let` if mutation is intended"
                                ),
                                *span,
                            );
                        }
                        if !is_assignable(&val_ty, &binding.ty) {
                            self.error(
                                format!(
                                    "cannot assign value of type `{val_ty}` to `{name}` of type `{}`",
                                    binding.ty
                                ),
                                value.span,
                            );
                        }
                    }
                    ExprKind::Member { object, property } => {
                        let obj_ty = self.check_expr(object);
                        let field_info = if let Type::Named(ref struct_name) = obj_ty {
                            self.structs
                                .get(struct_name)
                                .and_then(|fields| fields.iter().find(|f| f.name == *property))
                                .map(|f| (struct_name.clone(), f.immutable, f.ty.clone()))
                        } else {
                            None
                        };
                        if let Some((struct_name, is_imm, field_ty)) = field_info {
                            if is_imm {
                                self.error(
                                    format!(
                                        "cannot mutate immutable field `{struct_name}.{property}` declared with `!`"
                                    ),
                                    *span,
                                );
                            }
                            if !is_assignable(&val_ty, &field_ty) {
                                self.error(
                                    format!(
                                        "cannot assign value of type `{val_ty}` to field `{struct_name}.{property}` of type `{field_ty}`"
                                    ),
                                    value.span,
                                );
                            }
                        }
                        // Deep const check: if root binding is `const`, reject property mutation
                        if let Some(root_name) = root_ident(object)
                            && let Some(binding) = self.lookup(root_name)
                            && !binding.mutable
                        {
                            self.error(
                                format!(
                                    "cannot mutate field on deeply immutable `const` variable `{root_name}`"
                                ),
                                *span,
                            );
                        }
                    }
                    _ => {
                        self.error("invalid assignment target".to_string(), target.span);
                    }
                }
                false
            }
            Stmt::Return { value, span } => {
                let expected = self.current_return.clone();
                match value {
                    None => {
                        if expected != Type::Void {
                            self.error(
                                format!("missing return value; expected `{expected}`"),
                                *span,
                            );
                        }
                    }
                    Some(expr) => {
                        let actual = self.check_expr_with_expected(expr, Some(&expected));
                        if !is_assignable(&actual, &expected) {
                            self.error(
                                format!(
                                    "return type mismatch: expected `{expected}`, found `{actual}`"
                                ),
                                expr.span,
                            );
                        }
                    }
                }
                true
            }
            Stmt::If {
                condition,
                then_block,
                else_branch,
                ..
            } => {
                let cond_ty = self.check_expr(condition);
                if cond_ty != Type::Bool && cond_ty != Type::Unknown {
                    self.error(
                        format!("`if` condition must be `bool`, found `{cond_ty}`"),
                        condition.span,
                    );
                }

                let null_check = extract_null_check(condition);

                // Save outer bindings before branching so we can apply narrowing cleanly
                let saved_scopes = self.scopes.clone();

                // Then branch narrowing
                if let Some((var, is_eq_null)) = &null_check {
                    if *is_eq_null {
                        self.narrow_to_null(var);
                    } else {
                        self.narrow_to_non_null(var);
                    }
                }
                let then_returns = self.check_block(then_block);

                // Restore before else branch
                self.scopes = saved_scopes.clone();

                let else_returns = match else_branch {
                    None => false,
                    Some(ElseBranch::Block(else_block)) => {
                        if let Some((var, is_eq_null)) = &null_check {
                            if *is_eq_null {
                                self.narrow_to_non_null(var);
                            } else {
                                self.narrow_to_null(var);
                            }
                        }
                        self.check_block(else_block)
                    }
                    Some(ElseBranch::If(else_if)) => {
                        if let Some((var, is_eq_null)) = &null_check {
                            if *is_eq_null {
                                self.narrow_to_non_null(var);
                            } else {
                                self.narrow_to_null(var);
                            }
                        }
                        self.check_stmt(else_if)
                    }
                };

                // Restore outer scope, then apply post-if narrowing for early-return guards
                self.scopes = saved_scopes;
                if let Some((var, is_eq_null)) = null_check {
                    if then_returns && !else_returns {
                        if is_eq_null {
                            // `if (x == null) { return ...; }` => `x` is non-null afterwards
                            self.narrow_to_non_null(&var);
                        } else {
                            // `if (err != null) { return ...; }` => `err` is null & unlocks guarded values
                            self.narrow_to_null(&var);
                        }
                    } else if !then_returns && else_returns {
                        if is_eq_null {
                            self.narrow_to_null(&var);
                        } else {
                            self.narrow_to_non_null(&var);
                        }
                    }
                }

                then_returns && else_returns
            }
            Stmt::While {
                condition, body, ..
            } => {
                let cond_ty = self.check_expr(condition);
                if cond_ty != Type::Bool && cond_ty != Type::Unknown {
                    self.error(
                        format!("`while` condition must be `bool`, found `{cond_ty}`"),
                        condition.span,
                    );
                }
                self.check_block(body);
                false
            }
            Stmt::Expr(expr) => {
                self.check_expr(expr);
                false
            }
        }
    }

    fn check_expr_with_expected(&mut self, expr: &Expr, expected: Option<&Type>) -> Type {
        if let ExprKind::ObjectLit(entries) = &expr.kind {
            let Some(Type::Named(struct_name)) = expected else {
                self.error(
                    "object literal requires a target struct type annotation (e.g. `const u: User = { ... }`)"
                        .to_string(),
                    expr.span,
                );
                for (_, val) in entries {
                    self.check_expr(val);
                }
                return Type::Unknown;
            };
            let Some(fields) = self.structs.get(struct_name).cloned() else {
                self.error(format!("unknown struct type `{struct_name}`"), expr.span);
                for (_, val) in entries {
                    self.check_expr(val);
                }
                return Type::Unknown;
            };

            let mut provided = HashMap::new();
            for (k, val_expr) in entries {
                if provided.insert(k.clone(), ()).is_some() {
                    self.error(
                        format!("duplicate field `{k}` in `{struct_name}` literal"),
                        val_expr.span,
                    );
                    continue;
                }
                let Some(field) = fields.iter().find(|f| f.name == *k) else {
                    self.error(
                        format!("type `{struct_name}` has no field `{k}`"),
                        val_expr.span,
                    );
                    self.check_expr(val_expr);
                    continue;
                };
                let expected_field_ty = &field.ty;
                let actual = self.check_expr_with_expected(val_expr, Some(expected_field_ty));
                if !is_assignable(&actual, expected_field_ty) {
                    self.error(
                        format!(
                            "field `{k}` in `{struct_name}` expects `{expected_field_ty}`, found `{actual}`"
                        ),
                        val_expr.span,
                    );
                }
            }

            for field in &fields {
                if !provided.contains_key(&field.name) && !matches!(field.ty, Type::Nullable(_)) {
                    self.error(
                        format!(
                            "missing required field `{}: {}` in `{struct_name}` literal",
                            field.name, field.ty
                        ),
                        expr.span,
                    );
                }
            }

            return Type::Named(struct_name.clone());
        }
        self.check_expr(expr)
    }

    fn check_expr(&mut self, expr: &Expr) -> Type {
        match &expr.kind {
            ExprKind::Int(_) => Type::Int,
            ExprKind::Float(_) => Type::Float,
            ExprKind::Bool(_) => Type::Bool,
            ExprKind::String(_) => Type::String,
            ExprKind::Template(parts) => {
                for part in parts {
                    if let TemplatePart::Expr(inner) = part {
                        let inner_ty = self.check_expr(inner);
                        if !matches!(
                            inner_ty,
                            Type::Int | Type::Float | Type::Bool | Type::String | Type::Unknown
                        ) {
                            self.error(
                                format!(
                                    "cannot interpolate value of type `{inner_ty}` into template string"
                                ),
                                inner.span,
                            );
                        }
                    }
                }
                Type::String
            }
            ExprKind::Null => Type::Null,
            ExprKind::Ident(name) => {
                let Some(binding) = self.lookup(name).cloned() else {
                    self.error(format!("undefined variable `{name}`"), expr.span);
                    return Type::Unknown;
                };
                if let Some(err_name) = &binding.guarded_by_err {
                    self.error(
                        format!(
                            "cannot use `{name}` before checking error `{err_name}` (add `if ({err_name} != null) {{ return ...; }}`)"
                        ),
                        expr.span,
                    );
                    return Type::Unknown;
                }
                if binding.narrowed_non_null {
                    binding.ty.unwrap_nullable()
                } else {
                    binding.ty
                }
            }
            ExprKind::Tuple(elems) => {
                let elem_types = elems.iter().map(|e| self.check_expr(e)).collect();
                Type::Tuple(elem_types)
            }
            ExprKind::ObjectLit(_) => self.check_expr_with_expected(expr, None),
            ExprKind::Unary { op, expr: inner } => {
                let ty = self.check_expr(inner);
                match op {
                    UnaryOp::Neg => match ty {
                        Type::Int | Type::Float | Type::Unknown => ty,
                        other => {
                            self.error(
                                format!("unary `-` expects `int` or `float`, found `{other}`"),
                                expr.span,
                            );
                            Type::Unknown
                        }
                    },
                    UnaryOp::Not => match ty {
                        Type::Bool | Type::Unknown => Type::Bool,
                        other => {
                            self.error(
                                format!("unary `!` expects `bool`, found `{other}`"),
                                expr.span,
                            );
                            Type::Unknown
                        }
                    },
                }
            }
            ExprKind::Binary { left, op, right } => {
                // Allow `x == null` / `x != null` without requiring `x` to be unguarded Error
                let lt = self.check_expr(left);
                let rt = self.check_expr(right);

                if lt == Type::Unknown || rt == Type::Unknown {
                    return match op {
                        BinaryOp::Eq
                        | BinaryOp::NotEq
                        | BinaryOp::Lt
                        | BinaryOp::LtEq
                        | BinaryOp::Gt
                        | BinaryOp::GtEq
                        | BinaryOp::And
                        | BinaryOp::Or => Type::Bool,
                        _ => Type::Unknown,
                    };
                }

                match op {
                    BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod => {
                        if *op == BinaryOp::Add && lt == Type::String && rt == Type::String {
                            return Type::String;
                        }
                        if lt == Type::Int && rt == Type::Int {
                            Type::Int
                        } else if lt == Type::Float && rt == Type::Float {
                            Type::Float
                        } else {
                            self.error(
                                format!(
                                    "implicit conversion is not allowed: cannot apply `{op:?}` to `{lt}` and `{rt}`"
                                ),
                                expr.span,
                            );
                            Type::Unknown
                        }
                    }
                    BinaryOp::Lt | BinaryOp::LtEq | BinaryOp::Gt | BinaryOp::GtEq => {
                        if (lt == Type::Int && rt == Type::Int)
                            || (lt == Type::Float && rt == Type::Float)
                        {
                            Type::Bool
                        } else {
                            self.error(
                                format!(
                                    "cannot compare `{lt}` and `{rt}` with `{op:?}`"
                                ),
                                expr.span,
                            );
                            Type::Unknown
                        }
                    }
                    BinaryOp::Eq | BinaryOp::NotEq => {
                        let compatible = lt == rt
                            || (lt.is_nullable() && rt == Type::Null)
                            || (rt.is_nullable() && lt == Type::Null)
                            || (lt.is_nullable() && lt.unwrap_nullable() == rt)
                            || (rt.is_nullable() && rt.unwrap_nullable() == lt);
                        if !compatible {
                            self.error(
                                format!("cannot compare `{lt}` and `{rt}` for equality"),
                                expr.span,
                            );
                        }
                        Type::Bool
                    }
                    BinaryOp::And | BinaryOp::Or => {
                        if lt != Type::Bool || rt != Type::Bool {
                            self.error(
                                format!("logical `{op:?}` expects `bool` operands, found `{lt}` and `{rt}`"),
                                expr.span,
                            );
                        }
                        Type::Bool
                    }
                    BinaryOp::Coalesce => match lt {
                        Type::Nullable(inner) => {
                            if is_assignable(&rt, &inner) {
                                *inner
                            } else if is_assignable(&rt, &Type::Nullable(inner.clone())) {
                                Type::Nullable(inner)
                            } else {
                                self.error(
                                    format!(
                                        "right side of `??` has incompatible type `{rt}`, expected `{inner}` or `{inner}?`"
                                    ),
                                    right.span,
                                );
                                Type::Unknown
                            }
                        }
                        Type::Null => rt,
                        other => {
                            self.error(
                                format!("left side of `??` must be nullable, found `{other}`"),
                                left.span,
                            );
                            Type::Unknown
                        }
                    },
                }
            }
            ExprKind::Call { callee, args } => {
                // Method call: `obj.method(args...)`
                if let ExprKind::Member { object, property } = &callee.kind {
                    let obj_ty = self.check_expr(object);
                    if obj_ty == Type::Unknown {
                        return Type::Unknown;
                    }
                    let recv_key = type_key(&obj_ty);
                    let Some(sig) = self.methods.get(&(recv_key.clone(), property.clone())).cloned() else {
                        self.error(
                            format!("type `{obj_ty}` has no method `{property}`"),
                            callee.span,
                        );
                        return Type::Unknown;
                    };
                    if sig.is_mutating {
                        match root_ident(object) {
                            Some(var_name) => {
                                if let Some(binding) = self.lookup(var_name)
                                    && !binding.mutable
                                {
                                    self.error(
                                        format!(
                                            "cannot call mutating method `{recv_key}.{property}` on `const` variable `{var_name}`"
                                        ),
                                        expr.span,
                                    );
                                }
                            }
                            None => {
                                self.error(
                                    format!(
                                        "cannot call mutating method `{recv_key}.{property}` on a temporary value"
                                    ),
                                    expr.span,
                                );
                            }
                        }
                    }
                    if args.len() != sig.params.len() {
                        self.error(
                            format!(
                                "method `{recv_key}.{property}` expects {} argument(s), found {}",
                                sig.params.len(),
                                args.len()
                            ),
                            expr.span,
                        );
                        return sig.return_type;
                    }
                    for (arg, expected) in args.iter().zip(sig.params.iter()) {
                        let actual = self.check_expr_with_expected(arg, Some(expected));
                        if !is_assignable(&actual, expected) {
                            self.error(
                                format!(
                                    "argument type mismatch in call to `{recv_key}.{property}`: expected `{expected}`, found `{actual}`"
                                ),
                                arg.span,
                            );
                        }
                    }
                    return sig.return_type;
                }

                let ExprKind::Ident(fn_name) = &callee.kind else {
                    self.error("only direct function calls are supported in v0.1".into(), callee.span);
                    return Type::Unknown;
                };
                if matches!(fn_name.as_str(), "toInt" | "toFloat" | "toString" | "toBool") {
                    return self.check_conversion_builtin(fn_name, args, expr.span);
                }
                let Some(sig) = self.functions.get(fn_name).cloned() else {
                    self.error(format!("undefined function `{fn_name}`"), callee.span);
                    return Type::Unknown;
                };
                if args.len() != sig.params.len() {
                    self.error(
                        format!(
                            "function `{fn_name}` expects {} argument(s), found {}",
                            sig.params.len(),
                            args.len()
                        ),
                        expr.span,
                    );
                    return sig.return_type;
                }
                for (arg, expected) in args.iter().zip(sig.params.iter()) {
                    let actual = self.check_expr_with_expected(arg, Some(expected));
                    if !is_assignable(&actual, expected) {
                        self.error(
                            format!(
                                "argument type mismatch in call to `{fn_name}`: expected `{expected}`, found `{actual}`"
                            ),
                            arg.span,
                        );
                    }
                }
                sig.return_type
            }
            ExprKind::Member { object, property } => {
                let obj_ty = self.check_expr(object);
                match (obj_ty, property.as_str()) {
                    (Type::Error, "message") => Type::String,
                    (Type::String, "length") => Type::Int,
                    (Type::Named(struct_name), prop) => {
                        let Some(fields) = self.structs.get(&struct_name) else {
                            self.error(format!("unknown type `{struct_name}`"), expr.span);
                            return Type::Unknown;
                        };
                        if let Some(field) = fields.iter().find(|f| f.name == prop) {
                            field.ty.clone()
                        } else {
                            self.error(
                                format!("type `{struct_name}` has no member `{prop}`"),
                                expr.span,
                            );
                            Type::Unknown
                        }
                    }
                    (Type::Nullable(inner), _) => {
                        self.error(
                            format!(
                                "cannot access `.{property}` on nullable type `{inner}?`; check for `null` first"
                            ),
                            expr.span,
                        );
                        Type::Unknown
                    }
                    (Type::Unknown, _) => Type::Unknown,
                    (other, _) => {
                        self.error(
                            format!("type `{other}` has no member `{property}`"),
                            expr.span,
                        );
                        Type::Unknown
                    }
                }
            }
            ExprKind::Index { object, index } => {
                let _obj_ty = self.check_expr(object);
                let idx_ty = self.check_expr(index);
                if idx_ty != Type::Int && idx_ty != Type::Unknown {
                    self.error(
                        format!("index expression must be `int`, found `{idx_ty}`"),
                        index.span,
                    );
                }
                Type::Unknown
            }
        }
    }

    fn check_conversion_builtin(
        &mut self,
        name: &str,
        args: &[Expr],
        span: Span,
    ) -> Type {
        if args.len() != 1 {
            self.error(
                format!("function `{name}` expects 1 argument, found {}", args.len()),
                span,
            );
            return Type::Unknown;
        }
        let arg_ty = self.check_expr(&args[0]);
        if arg_ty == Type::Unknown {
            return Type::Unknown;
        }
        match (name, &arg_ty) {
            ("toInt", Type::String) => Type::Nullable(Box::new(Type::Int)),
            ("toInt", Type::Int | Type::Float | Type::Bool) => Type::Int,
            ("toFloat", Type::String) => Type::Nullable(Box::new(Type::Float)),
            ("toFloat", Type::Int | Type::Float | Type::Bool) => Type::Float,
            ("toString", Type::Int | Type::Float | Type::Bool | Type::String) => Type::String,
            ("toBool", Type::Int | Type::Float | Type::Bool | Type::String) => Type::Bool,
            _ => {
                self.error(
                    format!("`{name}` does not support argument of type `{arg_ty}`"),
                    args[0].span,
                );
                Type::Unknown
            }
        }
    }

    fn push_scope(&mut self) {
        self.scopes.push(Scope {
            bindings: HashMap::new(),
        });
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn define(&mut self, name: String, binding: Binding) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.bindings.insert(name, binding);
        }
    }

    fn lookup(&self, name: &str) -> Option<&Binding> {
        for scope in self.scopes.iter().rev() {
            if let Some(b) = scope.bindings.get(name) {
                return Some(b);
            }
        }
        None
    }

    fn lookup_mut(&mut self, name: &str) -> Option<&mut Binding> {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(b) = scope.bindings.get_mut(name) {
                return Some(b);
            }
        }
        None
    }

    fn narrow_to_non_null(&mut self, var: &str) {
        if let Some(binding) = self.lookup_mut(var) {
            binding.narrowed_non_null = true;
        }
    }

    fn narrow_to_null(&mut self, err_var: &str) {
        // When `err_var` is proven to be `null`, unlock any bindings guarded by it.
        for scope in self.scopes.iter_mut().rev() {
            for binding in scope.bindings.values_mut() {
                if binding.guarded_by_err.as_deref() == Some(err_var) {
                    binding.guarded_by_err = None;
                }
            }
        }
    }

    fn error(&mut self, message: String, span: Span) {
        self.errors.push(TypeError { message, span });
    }
}

pub fn type_key(ty: &Type) -> String {
    match ty {
        Type::Int => "int".to_string(),
        Type::Float => "float".to_string(),
        Type::Bool => "bool".to_string(),
        Type::String => "string".to_string(),
        Type::Void => "void".to_string(),
        Type::Error => "Error".to_string(),
        Type::Null => "null".to_string(),
        Type::Named(name) => name.clone(),
        other => other.to_string(),
    }
}

/// Automatically infers which extension methods mutate `self` (direct field assignment
/// or calling another mutating method on `self`). Shared by `nami_types` and `nami_codegen_c`.
pub fn infer_mutating_methods(program: &Program) -> HashSet<(String, String)> {
    let mut mutating = HashSet::new();
    let methods: Vec<(&FunctionDecl, String)> = program
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Function(func) => func
                .receiver
                .as_ref()
                .map(|r| (func, type_key(&resolve_type(r)))),
            _ => None,
        })
        .collect();

    loop {
        let mut changed = false;
        for (func, recv_key) in &methods {
            let key = (recv_key.clone(), func.name.clone());
            if mutating.contains(&key) {
                continue;
            }
            if block_mutates_self(&func.body, recv_key, &mutating) {
                mutating.insert(key);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    mutating
}

fn block_mutates_self(
    block: &Block,
    recv_key: &str,
    mutating: &HashSet<(String, String)>,
) -> bool {
    block
        .stmts
        .iter()
        .any(|s| stmt_mutates_self(s, recv_key, mutating))
}

fn stmt_mutates_self(
    stmt: &Stmt,
    recv_key: &str,
    mutating: &HashSet<(String, String)>,
) -> bool {
    match stmt {
        Stmt::Assign { target, value, .. } => {
            root_ident(target) == Some("self") || expr_mutates_self(value, recv_key, mutating)
        }
        Stmt::VarDecl { value, .. } => expr_mutates_self(value, recv_key, mutating),
        Stmt::Return { value: Some(v), .. } => expr_mutates_self(v, recv_key, mutating),
        Stmt::Return { value: None, .. } => false,
        Stmt::If {
            condition,
            then_block,
            else_branch,
            ..
        } => {
            expr_mutates_self(condition, recv_key, mutating)
                || block_mutates_self(then_block, recv_key, mutating)
                || match else_branch {
                    Some(ElseBranch::Block(b)) => block_mutates_self(b, recv_key, mutating),
                    Some(ElseBranch::If(s)) => stmt_mutates_self(s, recv_key, mutating),
                    None => false,
                }
        }
        Stmt::While {
            condition, body, ..
        } => {
            expr_mutates_self(condition, recv_key, mutating)
                || block_mutates_self(body, recv_key, mutating)
        }
        Stmt::Expr(e) => expr_mutates_self(e, recv_key, mutating),
    }
}

fn expr_mutates_self(
    expr: &Expr,
    recv_key: &str,
    mutating: &HashSet<(String, String)>,
) -> bool {
    match &expr.kind {
        ExprKind::Call { callee, args } => {
            if let ExprKind::Member { object, property } = &callee.kind
                && matches!(&object.kind, ExprKind::Ident(n) if n == "self")
                && mutating.contains(&(recv_key.to_string(), property.clone()))
            {
                return true;
            }
            expr_mutates_self(callee, recv_key, mutating)
                || args.iter().any(|a| expr_mutates_self(a, recv_key, mutating))
        }
        ExprKind::Unary { expr: inner, .. } => expr_mutates_self(inner, recv_key, mutating),
        ExprKind::Binary { left, right, .. } => {
            expr_mutates_self(left, recv_key, mutating)
                || expr_mutates_self(right, recv_key, mutating)
        }
        ExprKind::Member { object, .. } => expr_mutates_self(object, recv_key, mutating),
        ExprKind::Tuple(elems) => elems.iter().any(|e| expr_mutates_self(e, recv_key, mutating)),
        ExprKind::ObjectLit(entries) => entries
            .iter()
            .any(|(_, v)| expr_mutates_self(v, recv_key, mutating)),
        ExprKind::Template(parts) => parts.iter().any(|p| match p {
            TemplatePart::Expr(e) => expr_mutates_self(e, recv_key, mutating),
            TemplatePart::Literal(_) => false,
        }),
        _ => false,
    }
}

fn resolve_type(ty: &TypeExpr) -> Type {
    match &ty.kind {
        TypeKind::Int => Type::Int,
        TypeKind::Float => Type::Float,
        TypeKind::Bool => Type::Bool,
        TypeKind::String => Type::String,
        TypeKind::Void => Type::Void,
        TypeKind::Error => Type::Error,
        TypeKind::Named(name) => Type::Named(name.clone()),
        TypeKind::Nullable(inner) => Type::Nullable(Box::new(resolve_type(inner))),
        TypeKind::Tuple(elems) => Type::Tuple(elems.iter().map(resolve_type).collect()),
    }
}

fn is_assignable(actual: &Type, expected: &Type) -> bool {
    if actual == expected || *actual == Type::Unknown || *expected == Type::Unknown {
        return true;
    }
    if *expected == Type::AnyBuiltin {
        return true;
    }
    match (actual, expected) {
        (Type::Null, Type::Nullable(_)) => true,
        (other, Type::Nullable(inner)) => is_assignable(other, inner),
        (Type::Tuple(a), Type::Tuple(b)) if a.len() == b.len() => {
            a.iter().zip(b.iter()).all(|(x, y)| is_assignable(x, y))
        }
        _ => false,
    }
}

/// Extracts `(var_name, is_eq_null)` from `x == null`, `null == x`, `x != null`, `null != x`.
fn extract_null_check(expr: &Expr) -> Option<(String, bool)> {
    let ExprKind::Binary { left, op, right } = &expr.kind else {
        return None;
    };
    let is_eq_null = match op {
        BinaryOp::Eq => true,
        BinaryOp::NotEq => false,
        _ => return None,
    };
    match (&left.kind, &right.kind) {
        (ExprKind::Ident(name), ExprKind::Null) => Some((name.clone(), is_eq_null)),
        (ExprKind::Null, ExprKind::Ident(name)) => Some((name.clone(), is_eq_null)),
        _ => None,
    }
}

fn root_ident(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Ident(name) => Some(name.as_str()),
        ExprKind::Member { object, .. } => root_ident(object),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nami_parser::parse;

    fn check_src(src: &str) -> Result<(), Vec<TypeError>> {
        let program = parse(src).expect("source should parse");
        check(&program)
    }

    #[test]
    fn accepts_hello_nm() {
        let src = r#"
function add(a: int, b: int): int {
  return a + b;
}

function main(): void {
  const sum = add(10, 32);
  println(sum);
}
"#;
        assert!(check_src(src).is_ok());
    }

    #[test]
    fn rejects_implicit_int_float_coercion() {
        let src = r#"
function bad(): float {
  return 1 + 2.5;
}
"#;
        let errs = check_src(src).unwrap_err();
        assert!(errs[0].message.contains("implicit conversion"));
    }

    #[test]
    fn enforces_const_vs_let() {
        let ok = r#"
function main(): void {
  let count = 0;
  count = count + 1;
  println(count);
}
"#;
        assert!(check_src(ok).is_ok());

        let bad = r#"
function main(): void {
  const count = 0;
  count = 1;
}
"#;
        let errs = check_src(bad).unwrap_err();
        assert!(errs[0].message.contains("const"));
    }

    #[test]
    fn enforces_go_style_error_narrowing() {
        let bad = r#"
function parseAge(input: string): [int, Error?] {
  const n = toInt(input);
  if (n == null) {
    return [0, Error("angka tidak valid")];
  }
  return [n, null];
}

function main(): void {
  const [age, err] = parseAge("25");
  println(age);
}
"#;
        let errs = check_src(bad).unwrap_err();
        assert!(errs[0].message.contains("before checking error `err`"));

        let ok = r#"
function parseAge(input: string): [int, Error?] {
  const n = toInt(input);
  if (n == null) {
    return [0, Error("angka tidak valid")];
  }
  return [n, null];
}

function main(): void {
  const [age, err] = parseAge("25");
  if (err != null) {
    println(err.message);
    return;
  }
  println(age);
}
"#;
        assert!(check_src(ok).is_ok());
    }

    #[test]
    fn rejects_member_access_on_nullable_without_check() {
        let src = r#"
function show(err: Error?): void {
  println(err.message);
}
"#;
        let errs = check_src(src).unwrap_err();
        assert!(errs[0].message.contains("nullable"));
    }

    #[test]
    fn supports_null_coalesce_and_forward_calls() {
        let src = r#"
function main(): void {
  const n = toInt("42") ?? 0;
  println(double(n));
}

function double(x: int): int {
  return x * 2;
}
"#;
        assert!(check_src(src).is_ok());
    }

    #[test]
    fn checks_template_string_interpolation() {
        let ok = r#"
function greeting(name: string, age: int): string {
  return `Hello, ${name}! Age: ${age}, ok=${true}, pi=${3.14}`;
}
"#;
        assert!(check_src(ok).is_ok());

        let bad = r#"
function bad(n: int?): string {
  return `Value: ${n}`;
}
"#;
        let errs = check_src(bad).unwrap_err();
        assert!(errs[0].message.contains("cannot interpolate"));
    }

    #[test]
    fn checks_type_conversion_builtins() {
        let ok = r#"
function main(): void {
  const a = toInt("42") ?? 0
  const b = toInt(3.9)
  const c = toInt(true)
  const d = toFloat("3.14") ?? 0.0
  const e = toFloat(a)
  const f = toString(b)
  const g = toString(d)
  const h = toString(true)
  const i = toBool(0)
  const j = toBool(0.0)
  const k = toBool("")
  const l = toBool("nami")
  println(`${a} ${b} ${c} ${d} ${e} ${f} ${g} ${h} ${i} ${j} ${k} ${l}`)
}
"#;
        assert!(check_src(ok).is_ok());

        // Strict `!` rejects non-bool
        let bad_bang = r#"
function main(): void {
  const x = !1
  println(x)
}
"#;
        assert!(check_src(bad_bang).is_err());

        // `toInt` rejects nullable without narrowing
        let bad_conv = r#"
function main(): void {
  const x = toInt(toInt("1"))
}
"#;
        assert!(check_src(bad_conv).is_err());
    }

    #[test]
    fn checks_structs_optional_fields_and_deep_const() {
        let ok = r#"
type User = {
  id: int
  name: string
  email?: string
}

function makeUser(): User {
  return { id: 1, name: "Nami" }
}

function main(): void {
  let u: User = makeUser()
  u.name = "Wave"
  println(`${u.id}: ${u.name}`)
}
"#;
        assert!(check_src(ok).is_ok());

        let bad_const = r#"
type User = {
  id: int
  name: string
}

function main(): void {
  const u: User = { id: 1, name: "Nami" }
  u.name = "Hack"
}
"#;
        let errs = check_src(bad_const).unwrap_err();
        assert!(errs[0].message.contains("deeply immutable"));
    }

    #[test]
    fn checks_auto_inferred_methods_and_immutable_fields() {
        let ok = r#"
type User = {
  id!: int
  name: string
  email?: string
}

function User.greeting(self): string {
  return `Hello, ${self.name}`
}

function User.rename(self, next: string): void {
  self.name = next
}

function int.double(self): int {
  return self * 2
}

function main(): void {
  const alice: User = { id: 1, name: "Alice" }
  println(alice.greeting())

  let bob: User = { id: 2, name: "Bob" }
  bob.rename("Robert")
  println(bob.greeting())

  const n = 21
  println(n.double())
}
"#;
        assert!(check_src(ok).is_ok());

        // Calling mutating method on `const` must fail
        let bad_const_call = r#"
type User = {
  id!: int
  name: string
}

function User.rename(self, next: string): void {
  self.name = next
}

function main(): void {
  const alice: User = { id: 1, name: "Alice" }
  alice.rename("Eve")
}
"#;
        let errs = check_src(bad_const_call).unwrap_err();
        assert!(errs[0].message.contains("mutating method"));

        // Mutating `!` field inside method must fail
        let bad_imm_field = r#"
type User = {
  id!: int
  name: string
}

function User.resetId(self): void {
  self.id = 0
}
"#;
        let errs = check_src(bad_imm_field).unwrap_err();
        assert!(errs[0].message.contains("immutable field"));
    }
}
