pub mod generics;

pub use generics::monomorphize;

use std::collections::{HashMap, HashSet};
use std::fmt;

use nami_lexer::Span;
use nami_parser::ast::{
    BinaryOp, BindingPattern, Block, ElseBranch, Expr, ExprKind, FunctionDecl, Item, Program, Stmt,
    TagValue, TemplatePart, TypeExpr, TypeKind, UnaryOp,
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
    Weak(Box<Type>),
    Array(Box<Type>),
    Map(Box<Type>, Box<Type>),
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
            Type::Weak(inner) => write!(f, "weak {inner}?"),
            Type::Array(inner) => write!(f, "{inner}[]"),
            Type::Map(k, v) => write!(f, "Map<{k}, {v}>"),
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
        matches!(self, Type::Nullable(_) | Type::Weak(_) | Type::Null)
    }

    pub fn unwrap_nullable(&self) -> Type {
        match self {
            Type::Nullable(inner) | Type::Weak(inner) => (**inner).clone(),
            other => other.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeError {
    pub message: String,
    pub span: Span,
    pub item_index: Option<usize>,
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

#[derive(Debug, Clone)]
pub struct UnionVariantInfo {
    pub tag_value: TagValue,
    pub fields: Vec<(String, Type)>,
}

#[derive(Debug, Clone)]
pub struct UnionInfo {
    pub tag_field: String,
    pub variants: Vec<UnionVariantInfo>,
}

#[derive(Debug, Clone)]
pub struct InterfaceMethodInfo {
    pub name: String,
    pub params: Vec<Type>, // excludes `self`
    pub return_type: Type,
}

#[derive(Debug, Clone)]
pub struct InterfaceInfo {
    pub fields: Vec<(String, Type)>,
    pub methods: Vec<InterfaceMethodInfo>,
}

pub struct TypeChecker {
    structs: HashMap<String, Vec<StructFieldInfo>>,
    ref_types: HashSet<String>,
    unions: HashMap<String, UnionInfo>,
    interfaces: HashMap<String, InterfaceInfo>,
    functions: HashMap<String, FnSig>,
    methods: HashMap<(String, String), MethodSig>,
    scopes: Vec<Scope>,
    current_return: Type,
    loop_depth: usize,
    current_item: Option<usize>,
    pub errors: Vec<TypeError>,
}

#[derive(Debug, Clone)]
pub struct TypedProgram {
    pub structs: HashMap<String, Vec<StructFieldInfo>>,
    pub ref_types: HashSet<String>,
    pub unions: HashMap<String, UnionInfo>,
    pub interfaces: HashMap<String, InterfaceInfo>,
    pub functions: HashMap<String, FnSig>,
    pub methods: HashMap<(String, String), MethodSig>,
    pub mutating_methods: HashSet<(String, String)>,
}

pub fn check_typed(program: &Program) -> Result<TypedProgram, Vec<TypeError>> {
    let mut checker = TypeChecker::new();
    let mutating_methods = infer_mutating_methods(program);
    checker.check_program(program);
    if checker.errors.is_empty() {
        Ok(TypedProgram {
            structs: checker.structs,
            ref_types: checker.ref_types,
            unions: checker.unions,
            interfaces: checker.interfaces,
            functions: checker.functions,
            methods: checker.methods,
            mutating_methods,
        })
    } else {
        Err(checker.errors)
    }
}

pub fn check(program: &Program) -> Result<(), Vec<TypeError>> {
    check_typed(program).map(|_| ())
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
        functions.insert(
            "readFile".to_string(),
            FnSig {
                params: vec![Type::String],
                return_type: Type::Tuple(vec![
                    Type::String,
                    Type::Nullable(Box::new(Type::Error)),
                ]),
            },
        );
        functions.insert(
            "writeFile".to_string(),
            FnSig {
                params: vec![Type::String, Type::String],
                return_type: Type::Tuple(vec![
                    Type::Bool,
                    Type::Nullable(Box::new(Type::Error)),
                ]),
            },
        );
        functions.insert(
            "args".to_string(),
            FnSig {
                params: vec![],
                return_type: Type::Array(Box::new(Type::String)),
            },
        );
        functions.insert(
            "exit".to_string(),
            FnSig {
                params: vec![Type::Int],
                return_type: Type::Void,
            },
        );
        functions.insert(
            "parseJSON".to_string(),
            FnSig {
                params: vec![Type::String],
                return_type: Type::Tuple(vec![
                    Type::Named("JsonValue".to_string()),
                    Type::Nullable(Box::new(Type::Error)),
                ]),
            },
        );
        functions.insert(
            "toJSON".to_string(),
            FnSig {
                params: vec![Type::Named("JsonValue".to_string())],
                return_type: Type::String,
            },
        );
        functions.insert(
            "env".to_string(),
            FnSig {
                params: vec![Type::String],
                return_type: Type::Nullable(Box::new(Type::String)),
            },
        );
        functions.insert(
            "fileExists".to_string(),
            FnSig {
                params: vec![Type::String],
                return_type: Type::Bool,
            },
        );
        functions.insert(
            "removeFile".to_string(),
            FnSig {
                params: vec![Type::String],
                return_type: Type::Tuple(vec![
                    Type::Bool,
                    Type::Nullable(Box::new(Type::Error)),
                ]),
            },
        );
        functions.insert(
            "cwd".to_string(),
            FnSig {
                params: vec![],
                return_type: Type::Tuple(vec![
                    Type::String,
                    Type::Nullable(Box::new(Type::Error)),
                ]),
            },
        );

        let mut structs = HashMap::new();
        structs.insert(
            "JsonValue".to_string(),
            vec![StructFieldInfo {
                name: "length".to_string(),
                ty: Type::Int,
                immutable: true,
            }],
        );
        let mut ref_types = HashSet::new();
        ref_types.insert("JsonValue".to_string());

        let mut methods = HashMap::new();
        let jv = Type::Named("JsonValue".to_string());
        for (name, params, return_type) in [
            ("isNull", vec![], Type::Bool),
            ("asBool", vec![], Type::Nullable(Box::new(Type::Bool))),
            ("asInt", vec![], Type::Nullable(Box::new(Type::Int))),
            ("asFloat", vec![], Type::Nullable(Box::new(Type::Float))),
            ("asString", vec![], Type::Nullable(Box::new(Type::String))),
            ("get", vec![Type::String], Type::Nullable(Box::new(jv.clone()))),
            ("at", vec![Type::Int], Type::Nullable(Box::new(jv.clone()))),
        ] {
            methods.insert(
                ("JsonValue".to_string(), name.to_string()),
                MethodSig {
                    params,
                    return_type,
                    is_mutating: false,
                },
            );
        }

        Self {
            structs,
            ref_types,
            unions: HashMap::new(),
            interfaces: HashMap::new(),
            functions,
            methods,
            scopes: Vec::new(),
            current_return: Type::Void,
            loop_depth: 0,
            current_item: None,
            errors: Vec::new(),
        }
    }

    pub fn check_program(&mut self, program: &Program) {
        let mutating_methods = infer_mutating_methods(program);

        // Pass 1a: register all struct and discriminated union type declarations
        for (idx, item) in program.items.iter().enumerate() {
            self.current_item = Some(idx);
            match item {
                Item::InterfaceDecl(id) => {
                    if self.structs.contains_key(&id.name)
                        || self.unions.contains_key(&id.name)
                        || self.interfaces.contains_key(&id.name)
                    {
                        self.error(format!("duplicate type declaration `{}`", id.name), id.span);
                        continue;
                    }
                    let fields = id
                        .fields
                        .iter()
                        .map(|(n, ty)| (n.clone(), resolve_type(ty)))
                        .collect();
                    let methods = id
                        .methods
                        .iter()
                        .map(|m| InterfaceMethodInfo {
                            name: m.name.clone(),
                            params: m.params.iter().map(|p| resolve_type(&p.ty)).collect(),
                            return_type: m
                                .return_type
                                .as_ref()
                                .map(resolve_type)
                                .unwrap_or(Type::Void),
                        })
                        .collect();
                    self.interfaces
                        .insert(id.name.clone(), InterfaceInfo { fields, methods });
                }
                Item::TypeDecl(td) => {
                    if self.structs.contains_key(&td.name) || self.unions.contains_key(&td.name) {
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
                        let final_ty = if f.optional
                            && !matches!(base, Type::Nullable(_) | Type::Weak(_))
                        {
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
                    if td.is_ref {
                        self.ref_types.insert(td.name.clone());
                    }
                    self.structs.insert(td.name.clone(), fields);
                }
                Item::UnionDecl(ud) => {
                    if self.structs.contains_key(&ud.name) || self.unions.contains_key(&ud.name) {
                        self.error(format!("duplicate type declaration `{}`", ud.name), ud.span);
                        continue;
                    }
                    let Some(first) = ud.variants.first() else {
                        self.error(
                            format!("union `{}` must declare at least one variant", ud.name),
                            ud.span,
                        );
                        continue;
                    };
                    let tag_field = first.tag_field.clone();
                    let mut seen_tags = HashSet::new();
                    let mut variants = Vec::with_capacity(ud.variants.len());
                    for v in &ud.variants {
                        if v.tag_field != tag_field {
                            self.error(
                                format!(
                                    "all variants of union `{}` must share discriminant field `{tag_field}`, found `{}`",
                                    ud.name, v.tag_field
                                ),
                                v.span,
                            );
                            continue;
                        }
                        if !seen_tags.insert(v.tag_value.clone()) {
                            self.error(
                                format!(
                                    "duplicate variant tag `{}` in union `{}`",
                                    format_tag(&v.tag_value),
                                    ud.name
                                ),
                                v.span,
                            );
                            continue;
                        }
                        let fields = v
                            .fields
                            .iter()
                            .map(|(n, ty)| (n.clone(), resolve_type(ty)))
                            .collect();
                        variants.push(UnionVariantInfo {
                            tag_value: v.tag_value.clone(),
                            fields,
                        });
                    }
                    self.unions.insert(
                        ud.name.clone(),
                        UnionInfo {
                            tag_field,
                            variants,
                        },
                    );
                }
                _ => {}
            }
        }

        // Pass 1b: register all top-level functions and extension methods
        for (idx, item) in program.items.iter().enumerate() {
            self.current_item = Some(idx);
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
                if let std::collections::hash_map::Entry::Vacant(e) = self.methods.entry(key.clone()) {
                    let is_mutating = mutating_methods.contains(&key);
                    e.insert(MethodSig {
                        params,
                        return_type,
                        is_mutating,
                    });
                } else {
                    self.error(
                        format!("duplicate method declaration `{recv_key}.{}`", func.name),
                        func.span,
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

        // Pass 1c: validate that every `weak T?` refers to a declared `ref type`
        for (idx, item) in program.items.iter().enumerate() {
            self.current_item = Some(idx);
            match item {
                Item::TypeDecl(td) => {
                    for f in &td.fields {
                        let fty = resolve_type(&f.ty);
                        self.validate_weak_type(&fty, f.ty.span);
                    }
                }
                Item::UnionDecl(ud) => {
                    for v in &ud.variants {
                        for (_, fty_expr) in &v.fields {
                            let fty = resolve_type(fty_expr);
                            self.validate_weak_type(&fty, fty_expr.span);
                        }
                    }
                }
                Item::Function(func) => {
                    for p in &func.params {
                        let pty = resolve_type(&p.ty);
                        self.validate_weak_type(&pty, p.ty.span);
                    }
                    if let Some(rt) = &func.return_type {
                        let rty = resolve_type(rt);
                        self.validate_weak_type(&rty, rt.span);
                    }
                }
                _ => {}
            }
        }

        // Pass 2: type-check function & method bodies
        for (idx, item) in program.items.iter().enumerate() {
            self.current_item = Some(idx);
            let Item::Function(func) = item else {
                continue;
            };
            self.check_function(func);
        }
        self.current_item = None;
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

        for (idx, (param, ty)) in func.params.iter().zip(param_types).enumerate() {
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
                let expected_opt = ty.as_ref().map(|t| {
                    let resolved = resolve_type(t);
                    self.validate_weak_type(&resolved, t.span);
                    resolved
                });
                let val_ty = self.check_expr_with_expected(value, expected_opt.as_ref());
                match pattern {
                    BindingPattern::Ident(name) => {
                        let final_ty = if let Some(expected) = expected_opt {
                            if !self.is_assignable_or_iface(&val_ty, &expected, value.span) {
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
                            if let Some(fields) = self.structs.get(struct_name) {
                                if let Some(f) = fields.iter().find(|f| f.name == *property) {
                                    Some((struct_name.clone(), f.immutable, f.ty.clone()))
                                } else {
                                    self.error(
                                        format!("type `{struct_name}` has no field `{property}`"),
                                        *span,
                                    );
                                    None
                                }
                            } else {
                                self.error(
                                    format!("cannot assign field `{property}` on non-struct type `{struct_name}`"),
                                    *span,
                                );
                                None
                            }
                        } else {
                            if obj_ty != Type::Unknown {
                                self.error(
                                    format!("cannot assign field `{property}` on type `{obj_ty}`"),
                                    *span,
                                );
                            }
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
                    ExprKind::Index { object, index } => {
                        if let Some(root_name) = root_ident(object)
                            && let Some(binding) = self.lookup(root_name)
                            && !binding.mutable
                        {
                            self.error(
                                format!(
                                    "cannot mutate element on deeply immutable `const` array `{root_name}`"
                                ),
                                *span,
                            );
                        }
                        let obj_ty = self.check_expr(object);
                        let idx_ty = self.check_expr(index);
                        if idx_ty != Type::Int && idx_ty != Type::Unknown {
                            self.error(
                                format!("array index must be `int`, found `{idx_ty}`"),
                                index.span,
                            );
                        }
                        match obj_ty {
                            Type::Array(elem_ty) => {
                                if !is_assignable(&val_ty, &elem_ty) {
                                    self.error(
                                        format!(
                                            "cannot assign value of type `{val_ty}` to array element of type `{elem_ty}`"
                                        ),
                                        value.span,
                                    );
                                }
                            }
                            Type::Unknown => {}
                            other => {
                                self.error(
                                    format!("cannot index into non-array type `{other}`"),
                                    object.span,
                                );
                            }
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
                        if !self.is_assignable_or_iface(&actual, &expected, expr.span) {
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

                // Restore outer scope, then apply post-if narrowing for early-return / break / continue guards
                self.scopes = saved_scopes;
                let then_exits = then_returns || block_always_exits(then_block);
                let else_exits = else_returns
                    || match else_branch {
                        Some(ElseBranch::Block(b)) => block_always_exits(b),
                        Some(ElseBranch::If(s)) => stmt_always_exits(s),
                        None => false,
                    };
                if let Some((var, is_eq_null)) = null_check {
                    if then_exits && !else_exits {
                        if is_eq_null {
                            // `if (x == null) { return/break/continue; }` => `x` is non-null afterwards
                            self.narrow_to_non_null(&var);
                        } else {
                            // `if (err != null) { return/break/continue; }` => `err` is null & unlocks guarded values
                            self.narrow_to_null(&var);
                        }
                    } else if !then_exits && else_exits {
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
                self.loop_depth += 1;
                self.check_block(body);
                self.loop_depth -= 1;
                false
            }
            Stmt::ForOf {
                mutable,
                binding,
                iterable,
                body,
                ..
            } => {
                let iter_ty = self.check_expr(iterable);
                let elem_ty = match iter_ty {
                    Type::Array(inner) => *inner,
                    Type::Unknown => Type::Unknown,
                    other => {
                        self.error(
                            format!("`for ... of` requires an array type, found `{other}`"),
                            iterable.span,
                        );
                        Type::Unknown
                    }
                };
                self.push_scope();
                self.define(
                    binding.clone(),
                    Binding {
                        ty: elem_ty,
                        mutable: *mutable,
                        guarded_by_err: None,
                        narrowed_non_null: false,
                    },
                );
                self.loop_depth += 1;
                self.check_block(body);
                self.loop_depth -= 1;
                self.pop_scope();
                false
            }
            Stmt::ForClassic {
                init,
                condition,
                update,
                body,
                ..
            } => {
                self.push_scope();
                if let Some(init_stmt) = init {
                    self.check_stmt(init_stmt);
                }
                if let Some(cond_expr) = condition {
                    let cond_ty = self.check_expr(cond_expr);
                    if cond_ty != Type::Bool && cond_ty != Type::Unknown {
                        self.error(
                            format!("`for` condition must be `bool`, found `{cond_ty}`"),
                            cond_expr.span,
                        );
                    }
                }
                if let Some(upd_stmt) = update {
                    self.check_stmt(upd_stmt);
                }
                self.loop_depth += 1;
                self.check_block(body);
                self.loop_depth -= 1;
                self.pop_scope();
                false
            }
            Stmt::Break { span } => {
                if self.loop_depth == 0 {
                    self.error("`break` can only be used inside a loop".to_string(), *span);
                }
                false
            }
            Stmt::Continue { span } => {
                if self.loop_depth == 0 {
                    self.error("`continue` can only be used inside a loop".to_string(), *span);
                }
                false
            }
            Stmt::Expr(expr) => {
                self.check_expr(expr);
                false
            }
        }
    }

    fn check_expr_with_expected(&mut self, expr: &Expr, expected: Option<&Type>) -> Type {
        if let (ExprKind::Tuple(elems), Some(Type::Array(elem_ty))) = (&expr.kind, expected) {
            for e in elems {
                let actual = self.check_expr_with_expected(e, Some(elem_ty));
                if !self.is_assignable_or_iface(&actual, elem_ty, e.span) {
                    self.error(
                        format!(
                            "array element mismatch: expected `{elem_ty}`, found `{actual}`"
                        ),
                        e.span,
                    );
                }
            }
            return Type::Array(elem_ty.clone());
        }
        if let ExprKind::ObjectLit(entries) = &expr.kind {
            let expected_inner = match expected {
                Some(Type::Nullable(inner)) => Some(inner.as_ref()),
                other => other,
            };
            if let Some(Type::Map(key_ty, val_ty)) = expected_inner {
                if !matches!(key_ty.as_ref(), Type::String | Type::Int | Type::Bool) {
                    self.error(
                        format!(
                            "map key type must be `string`, `int`, or `bool`, got `{key_ty}`"
                        ),
                        expr.span,
                    );
                }
                if **val_ty == Type::Void {
                    self.error("map value type cannot be `void`".to_string(), expr.span);
                }
                if !entries.is_empty() {
                    self.error(
                        "map literal initializer must be empty `{}`; use `.set(k, v)` to insert entries"
                            .to_string(),
                        expr.span,
                    );
                    for (_, val) in entries {
                        self.check_expr(val);
                    }
                }
                return Type::Map(key_ty.clone(), val_ty.clone());
            }
            let Some(Type::Named(type_name)) = expected_inner else {
                self.error(
                    "object literal requires a target struct or union type annotation (e.g. `const u: User = { ... }`)"
                        .to_string(),
                    expr.span,
                );
                for (_, val) in entries {
                    self.check_expr(val);
                }
                return Type::Unknown;
            };

            // Discriminated union object literal: `{ ok: true, value: "hi" }`
            if let Some(union_info) = self.unions.get(type_name).cloned() {
                let Some((_, tag_expr)) = entries.iter().find(|(k, _)| k == &union_info.tag_field)
                else {
                    self.error(
                        format!(
                            "union `{type_name}` literal must specify discriminant field `{}`",
                            union_info.tag_field
                        ),
                        expr.span,
                    );
                    return Type::Unknown;
                };
                let Some(tag_val) = expr_to_tag_value(tag_expr) else {
                    self.error(
                        format!(
                            "discriminant field `{}` in `{type_name}` must be a bool or string literal",
                            union_info.tag_field
                        ),
                        tag_expr.span,
                    );
                    return Type::Unknown;
                };
                let Some(variant) = union_info
                    .variants
                    .iter()
                    .find(|v| v.tag_value == tag_val)
                else {
                    self.error(
                        format!(
                            "no variant in union `{type_name}` matches `{}: {}`",
                            union_info.tag_field,
                            format_tag(&tag_val)
                        ),
                        tag_expr.span,
                    );
                    return Type::Unknown;
                };

                let mut provided = HashMap::new();
                for (k, val_expr) in entries {
                    if k == &union_info.tag_field {
                        continue;
                    }
                    if provided.insert(k.clone(), ()).is_some() {
                        self.error(
                            format!("duplicate field `{k}` in `{type_name}` literal"),
                            val_expr.span,
                        );
                        continue;
                    }
                    let Some((_, expected_field_ty)) = variant.fields.iter().find(|(n, _)| n == k)
                    else {
                        self.error(
                            format!(
                                "variant `{}: {}` of `{type_name}` has no field `{k}`",
                                union_info.tag_field,
                                format_tag(&tag_val)
                            ),
                            val_expr.span,
                        );
                        self.check_expr(val_expr);
                        continue;
                    };
                    let actual = self.check_expr_with_expected(val_expr, Some(expected_field_ty));
                    if !is_assignable(&actual, expected_field_ty) {
                        self.error(
                            format!(
                                "field `{k}` in `{type_name}` expects `{expected_field_ty}`, found `{actual}`"
                            ),
                            val_expr.span,
                        );
                    }
                }
                for (f_name, f_ty) in &variant.fields {
                    if !provided.contains_key(f_name) {
                        self.error(
                            format!(
                                "missing required field `{f_name}: {f_ty}` for variant `{}: {}` of `{type_name}`",
                                union_info.tag_field,
                                format_tag(&tag_val)
                            ),
                            expr.span,
                        );
                    }
                }
                return Type::Named(type_name.clone());
            }

            let struct_name = type_name;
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
                if !provided.contains_key(&field.name)
                    && !matches!(field.ty, Type::Nullable(_) | Type::Weak(_))
                {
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
            ExprKind::Switch { subject, arms } => {
                let subj_ty = self.check_expr(subject);
                let Type::Named(union_name) = subj_ty else {
                    if subj_ty != Type::Unknown {
                        self.error(
                            format!("`switch` requires a discriminated union type, found `{subj_ty}`"),
                            subject.span,
                        );
                    }
                    return Type::Unknown;
                };
                let Some(union_info) = self.unions.get(&union_name).cloned() else {
                    self.error(
                        format!("type `{union_name}` is not a discriminated union"),
                        subject.span,
                    );
                    return Type::Unknown;
                };

                let mut covered: HashSet<TagValue> = HashSet::new();
                let mut result_ty: Option<Type> = None;

                for arm in arms {
                    if arm.tag_field != union_info.tag_field {
                        self.error(
                            format!(
                                "expected discriminant field `{}` in switch case on `{union_name}`, found `{}`",
                                union_info.tag_field, arm.tag_field
                            ),
                            arm.span,
                        );
                        continue;
                    }
                    let Some(variant) = union_info
                        .variants
                        .iter()
                        .find(|v| v.tag_value == arm.tag_value)
                    else {
                        self.error(
                            format!(
                                "unknown variant `{}: {}` for union `{union_name}`",
                                arm.tag_field,
                                format_tag(&arm.tag_value)
                            ),
                            arm.span,
                        );
                        continue;
                    };
                    if !covered.insert(arm.tag_value.clone()) {
                        self.error(
                            format!(
                                "duplicate switch case `{}: {}` for union `{union_name}`",
                                arm.tag_field,
                                format_tag(&arm.tag_value)
                            ),
                            arm.span,
                        );
                    }

                    self.push_scope();
                    for b_name in &arm.bindings {
                        let Some((_, f_ty)) = variant.fields.iter().find(|(n, _)| n == b_name)
                        else {
                            self.error(
                                format!(
                                    "variant `{}: {}` of `{union_name}` has no field `{b_name}`",
                                    arm.tag_field,
                                    format_tag(&arm.tag_value)
                                ),
                                arm.span,
                            );
                            continue;
                        };
                        self.define(
                            b_name.clone(),
                            Binding {
                                ty: f_ty.clone(),
                                mutable: false,
                                guarded_by_err: None,
                                narrowed_non_null: false,
                            },
                        );
                    }
                    let arm_ty = self.check_expr(&arm.body);
                    self.pop_scope();

                    if let Some(ref prev_ty) = result_ty {
                        if !is_assignable(&arm_ty, prev_ty) && !is_assignable(prev_ty, &arm_ty) {
                            self.error(
                                format!(
                                    "switch arm type mismatch: expected `{prev_ty}`, found `{arm_ty}`"
                                ),
                                arm.body.span,
                            );
                        }
                    } else {
                        result_ty = Some(arm_ty);
                    }
                }

                let missing: Vec<String> = union_info
                    .variants
                    .iter()
                    .filter(|v| !covered.contains(&v.tag_value))
                    .map(|v| format!("{{ {}: {} }}", union_info.tag_field, format_tag(&v.tag_value)))
                    .collect();
                if !missing.is_empty() {
                    self.error(
                        format!(
                            "non-exhaustive switch on `{union_name}`: missing case(s): {}",
                            missing.join(", ")
                        ),
                        expr.span,
                    );
                }

                result_ty.unwrap_or(Type::Void)
            }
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

                    // Built-in string methods
                    if obj_ty == Type::String
                        && matches!(
                            property.as_str(),
                            "trim"
                                | "toUpper"
                                | "toLower"
                                | "includes"
                                | "startsWith"
                                | "endsWith"
                                | "replace"
                                | "split"
                        )
                    {
                        match property.as_str() {
                            "trim" | "toUpper" | "toLower" => {
                                if !args.is_empty() {
                                    self.error(
                                        format!(
                                            "string `{property}` expects 0 arguments, found {}",
                                            args.len()
                                        ),
                                        expr.span,
                                    );
                                }
                                return Type::String;
                            }
                            "includes" | "startsWith" | "endsWith" | "split" => {
                                if args.len() != 1 {
                                    self.error(
                                        format!(
                                            "string `{property}` expects 1 argument, found {}",
                                            args.len()
                                        ),
                                        expr.span,
                                    );
                                } else {
                                    let actual =
                                        self.check_expr_with_expected(&args[0], Some(&Type::String));
                                    if !is_assignable(&actual, &Type::String) {
                                        self.error(
                                            format!(
                                                "string `{property}` argument must be `string`, found `{actual}`"
                                            ),
                                            args[0].span,
                                        );
                                    }
                                }
                                return match property.as_str() {
                                    "split" => Type::Array(Box::new(Type::String)),
                                    _ => Type::Bool,
                                };
                            }
                            "replace" => {
                                if args.len() != 2 {
                                    self.error(
                                        format!(
                                            "string `replace` expects 2 arguments, found {}",
                                            args.len()
                                        ),
                                        expr.span,
                                    );
                                } else {
                                    for arg in args {
                                        let actual = self
                                            .check_expr_with_expected(arg, Some(&Type::String));
                                        if !is_assignable(&actual, &Type::String) {
                                            self.error(
                                                format!(
                                                    "string `replace` arguments must be `string`, found `{actual}`"
                                                ),
                                                arg.span,
                                            );
                                        }
                                    }
                                }
                                return Type::String;
                            }
                            _ => unreachable!(),
                        }
                    }

                    // Built-in hash map methods
                    if let Type::Map(key_ty, val_ty) = &obj_ty
                        && matches!(
                            property.as_str(),
                            "set" | "get" | "has" | "delete" | "keys" | "values" | "clear"
                        )
                    {
                        if !matches!(key_ty.as_ref(), Type::String | Type::Int | Type::Bool) {
                            self.error(
                                format!(
                                    "map key type must be `string`, `int`, or `bool`, got `{key_ty}`"
                                ),
                                expr.span,
                            );
                        }
                        let is_mutating = matches!(property.as_str(), "set" | "delete" | "clear");
                        if is_mutating {
                            match root_ident(object) {
                                Some(var_name) => {
                                    if let Some(binding) = self.lookup(var_name)
                                        && !binding.mutable
                                    {
                                        self.error(
                                            format!(
                                                "cannot call mutating method `{property}` on `const` map `{var_name}`"
                                            ),
                                            expr.span,
                                        );
                                    }
                                }
                                None => {
                                    self.error(
                                        format!(
                                            "cannot call mutating method `{property}` on a temporary map"
                                        ),
                                        expr.span,
                                    );
                                }
                            }
                        }
                        match property.as_str() {
                            "set" => {
                                if args.len() != 2 {
                                    self.error(
                                        format!(
                                            "map `set` expects 2 arguments (key, value), found {}",
                                            args.len()
                                        ),
                                        expr.span,
                                    );
                                    return Type::Void;
                                }
                                let kt = self.check_expr_with_expected(&args[0], Some(key_ty));
                                if !is_assignable(&kt, key_ty) {
                                    self.error(
                                        format!(
                                            "map `set` key type mismatch: expected `{key_ty}`, got `{kt}`"
                                        ),
                                        args[0].span,
                                    );
                                }
                                let vt = self.check_expr_with_expected(&args[1], Some(val_ty));
                                if !self.is_assignable_or_iface(&vt, val_ty, args[1].span) {
                                    self.error(
                                        format!(
                                            "map `set` value type mismatch: expected `{val_ty}`, got `{vt}`"
                                        ),
                                        args[1].span,
                                    );
                                }
                                return Type::Void;
                            }
                            "get" => {
                                if args.len() != 1 {
                                    self.error(
                                        format!(
                                            "map `get` expects 1 argument (key), found {}",
                                            args.len()
                                        ),
                                        expr.span,
                                    );
                                    return Type::Nullable(val_ty.clone());
                                }
                                let kt = self.check_expr_with_expected(&args[0], Some(key_ty));
                                if !is_assignable(&kt, key_ty) {
                                    self.error(
                                        format!(
                                            "map `get` key type mismatch: expected `{key_ty}`, got `{kt}`"
                                        ),
                                        args[0].span,
                                    );
                                }
                                return if matches!(val_ty.as_ref(), Type::Nullable(_)) {
                                    (**val_ty).clone()
                                } else {
                                    Type::Nullable(val_ty.clone())
                                };
                            }
                            "has" | "delete" => {
                                if args.len() != 1 {
                                    self.error(
                                        format!(
                                            "map `{property}` expects 1 argument (key), found {}",
                                            args.len()
                                        ),
                                        expr.span,
                                    );
                                    return Type::Bool;
                                }
                                let kt = self.check_expr_with_expected(&args[0], Some(key_ty));
                                if !is_assignable(&kt, key_ty) {
                                    self.error(
                                        format!(
                                            "map `{property}` key type mismatch: expected `{key_ty}`, got `{kt}`"
                                        ),
                                        args[0].span,
                                    );
                                }
                                return Type::Bool;
                            }
                            "keys" => {
                                if !args.is_empty() {
                                    self.error(
                                        format!(
                                            "map `keys` expects 0 arguments, found {}",
                                            args.len()
                                        ),
                                        expr.span,
                                    );
                                }
                                return Type::Array(key_ty.clone());
                            }
                            "values" => {
                                if !args.is_empty() {
                                    self.error(
                                        format!(
                                            "map `values` expects 0 arguments, found {}",
                                            args.len()
                                        ),
                                        expr.span,
                                    );
                                }
                                return Type::Array(val_ty.clone());
                            }
                            "clear" => {
                                if !args.is_empty() {
                                    self.error(
                                        format!(
                                            "map `clear` expects 0 arguments, found {}",
                                            args.len()
                                        ),
                                        expr.span,
                                    );
                                }
                                return Type::Void;
                            }
                            _ => unreachable!(),
                        }
                    }

                    // Built-in dynamic array methods
                    if let Type::Array(elem_ty) = &obj_ty
                        && matches!(
                            property.as_str(),
                            "push"
                                | "pop"
                                | "isEmpty"
                                | "first"
                                | "last"
                                | "contains"
                                | "indexOf"
                                | "clear"
                                | "shift"
                                | "unshift"
                                | "reverse"
                                | "join"
                                | "map"
                                | "filter"
                                | "find"
                                | "forEach"
                        )
                    {
                        if matches!(property.as_str(), "map" | "filter" | "find" | "forEach") {
                            if args.len() != 1 {
                                self.error(
                                    format!(
                                        "array `{property}` expects 1 arrow function argument, found {}",
                                        args.len()
                                    ),
                                    expr.span,
                                );
                                return Type::Unknown;
                            }
                            let ExprKind::Arrow { param, body } = &args[0].kind else {
                                self.error(
                                    format!(
                                        "array `{property}` expects an arrow function (e.g. `x => ...`)"
                                    ),
                                    args[0].span,
                                );
                                return Type::Unknown;
                            };
                            self.push_scope();
                            self.define(
                                param.clone(),
                                Binding {
                                    ty: (**elem_ty).clone(),
                                    mutable: false,
                                    guarded_by_err: None,
                                    narrowed_non_null: false,
                                },
                            );
                            let body_ty = self.check_expr(body);
                            self.pop_scope();

                            return match property.as_str() {
                                "map" => Type::Array(Box::new(body_ty)),
                                "filter" => {
                                    if body_ty != Type::Bool && body_ty != Type::Unknown {
                                        self.error(
                                            format!(
                                                "array `filter` predicate must return `bool`, found `{body_ty}`"
                                            ),
                                            body.span,
                                        );
                                    }
                                    Type::Array(elem_ty.clone())
                                }
                                "find" => {
                                    if body_ty != Type::Bool && body_ty != Type::Unknown {
                                        self.error(
                                            format!(
                                                "array `find` predicate must return `bool`, found `{body_ty}`"
                                            ),
                                            body.span,
                                        );
                                    }
                                    Type::Nullable(elem_ty.clone())
                                }
                                "forEach" => Type::Void,
                                _ => unreachable!(),
                            };
                        }
                        let is_mutating = matches!(
                            property.as_str(),
                            "push" | "pop" | "clear" | "shift" | "unshift" | "reverse"
                        );
                        if is_mutating {
                            match root_ident(object) {
                                Some(var_name) => {
                                    if let Some(binding) = self.lookup(var_name)
                                        && !binding.mutable
                                    {
                                        self.error(
                                            format!(
                                                "cannot call mutating method `{property}` on `const` array `{var_name}`"
                                            ),
                                            expr.span,
                                        );
                                    }
                                }
                                None => {
                                    self.error(
                                        format!(
                                            "cannot call mutating method `{property}` on a temporary array"
                                        ),
                                        expr.span,
                                    );
                                }
                            }
                        }
                        match property.as_str() {
                            "push" | "unshift" => {
                                if args.len() != 1 {
                                    self.error(
                                        format!(
                                            "array `{property}` expects 1 argument, found {}",
                                            args.len()
                                        ),
                                        expr.span,
                                    );
                                    return Type::Void;
                                }
                                let actual =
                                    self.check_expr_with_expected(&args[0], Some(elem_ty));
                                if !is_assignable(&actual, elem_ty) {
                                    self.error(
                                        format!(
                                            "array `{property}` argument mismatch: expected `{elem_ty}`, found `{actual}`"
                                        ),
                                        args[0].span,
                                    );
                                }
                                return Type::Void;
                            }
                            "pop" | "shift" | "first" | "last" => {
                                if !args.is_empty() {
                                    self.error(
                                        format!(
                                            "array `{property}` expects 0 arguments, found {}",
                                            args.len()
                                        ),
                                        expr.span,
                                    );
                                }
                                return Type::Nullable(elem_ty.clone());
                            }
                            "isEmpty" => {
                                if !args.is_empty() {
                                    self.error(
                                        format!(
                                            "array `isEmpty` expects 0 arguments, found {}",
                                            args.len()
                                        ),
                                        expr.span,
                                    );
                                }
                                return Type::Bool;
                            }
                            "clear" | "reverse" => {
                                if !args.is_empty() {
                                    self.error(
                                        format!(
                                            "array `{property}` expects 0 arguments, found {}",
                                            args.len()
                                        ),
                                        expr.span,
                                    );
                                }
                                return Type::Void;
                            }
                            "contains" | "indexOf" => {
                                if !matches!(
                                    elem_ty.as_ref(),
                                    Type::Int | Type::Float | Type::Bool | Type::String
                                ) {
                                    self.error(
                                        format!(
                                            "array `{property}` is only supported for primitive/string elements, found `{elem_ty}`"
                                        ),
                                        expr.span,
                                    );
                                }
                                if args.len() != 1 {
                                    self.error(
                                        format!(
                                            "array `{property}` expects 1 argument, found {}",
                                            args.len()
                                        ),
                                        expr.span,
                                    );
                                } else {
                                    let actual =
                                        self.check_expr_with_expected(&args[0], Some(elem_ty));
                                    if !is_assignable(&actual, elem_ty) {
                                        self.error(
                                            format!(
                                                "array `{property}` argument mismatch: expected `{elem_ty}`, found `{actual}`"
                                            ),
                                            args[0].span,
                                        );
                                    }
                                }
                                return if property == "contains" {
                                    Type::Bool
                                } else {
                                    Type::Nullable(Box::new(Type::Int))
                                };
                            }
                            "join" => {
                                if **elem_ty != Type::String {
                                    self.error(
                                        format!(
                                            "array `join` is currently supported only on `string[]`, found `{elem_ty}[]`"
                                        ),
                                        expr.span,
                                    );
                                }
                                if args.len() != 1 {
                                    self.error(
                                        format!("array `join` expects 1 argument, found {}", args.len()),
                                        expr.span,
                                    );
                                } else {
                                    let actual =
                                        self.check_expr_with_expected(&args[0], Some(&Type::String));
                                    if !is_assignable(&actual, &Type::String) {
                                        self.error(
                                            format!(
                                                "array `join` separator must be `string`, found `{actual}`"
                                            ),
                                            args[0].span,
                                        );
                                    }
                                }
                                return Type::String;
                            }
                            _ => unreachable!(),
                        }
                    }

                    // Method call on an interface value
                    if let Type::Named(ref iface_name) = obj_ty
                        && let Some(iface) = self.interfaces.get(iface_name).cloned()
                    {
                        let Some(m) = iface.methods.iter().find(|m| m.name == *property) else {
                            self.error(
                                format!("interface `{iface_name}` has no method `{property}`"),
                                callee.span,
                            );
                            return Type::Unknown;
                        };
                        if args.len() != m.params.len() {
                            self.error(
                                format!(
                                    "method `{iface_name}.{property}` expects {} argument(s), found {}",
                                    m.params.len(),
                                    args.len()
                                ),
                                expr.span,
                            );
                            return m.return_type.clone();
                        }
                        for (arg, expected) in args.iter().zip(m.params.iter()) {
                            let actual = self.check_expr_with_expected(arg, Some(expected));
                            if !self.is_assignable_or_iface(&actual, expected, arg.span) {
                                self.error(
                                    format!(
                                        "argument type mismatch in call to `{iface_name}.{property}`: expected `{expected}`, found `{actual}`"
                                    ),
                                    arg.span,
                                );
                            }
                        }
                        return m.return_type.clone();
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
                    if !self.is_assignable_or_iface(&actual, expected, arg.span) {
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
                    (Type::Array(_), "length") => Type::Int,
                    (Type::Map(_, _), "length") => Type::Int,
                    (Type::Named(type_name), prop) => {
                        if let Some(iface) = self.interfaces.get(&type_name) {
                            if let Some((_, field_ty)) = iface.fields.iter().find(|(n, _)| n == prop)
                            {
                                field_ty.clone()
                            } else {
                                self.error(
                                    format!("interface `{type_name}` has no field `{prop}`"),
                                    expr.span,
                                );
                                Type::Unknown
                            }
                        } else if let Some(fields) = self.structs.get(&type_name) {
                            if let Some(field) = fields.iter().find(|f| f.name == prop) {
                                field.ty.clone()
                            } else {
                                self.error(
                                    format!("type `{type_name}` has no member `{prop}`"),
                                    expr.span,
                                );
                                Type::Unknown
                            }
                        } else {
                            self.error(format!("unknown type `{type_name}`"), expr.span);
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
            ExprKind::OptionalMember { object, property } => {
                let obj_ty = self.check_expr(object);
                let inner_ty = match obj_ty {
                    Type::Nullable(inner) | Type::Weak(inner) => *inner,
                    Type::Unknown => return Type::Unknown,
                    other => {
                        self.error(
                            format!("`?.` requires a nullable type, found `{other}` (use `.{property}` instead)"),
                            expr.span,
                        );
                        return Type::Unknown;
                    }
                };
                let field_ty = match (inner_ty, property.as_str()) {
                    (Type::Error, "message") => Type::String,
                    (Type::String, "length") => Type::Int,
                    (Type::Array(_), "length") => Type::Int,
                    (Type::Map(_, _), "length") => Type::Int,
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
                            return Type::Unknown;
                        }
                    }
                    (Type::Unknown, _) => return Type::Unknown,
                    (other, prop) => {
                        self.error(
                            format!("type `{other}` has no member `{prop}`"),
                            expr.span,
                        );
                        return Type::Unknown;
                    }
                };
                // Auto-flatten: `User?.email` (where `email?: string`) becomes `string?`, not `string??`
                if matches!(field_ty, Type::Nullable(_) | Type::Weak(_)) {
                    field_ty
                } else {
                    Type::Nullable(Box::new(field_ty))
                }
            }
            ExprKind::Try { expr: inner } => {
                let inner_ty = self.check_expr(inner);
                if inner_ty == Type::Unknown {
                    return Type::Unknown;
                }
                match inner_ty {
                    Type::Tuple(elems)
                        if elems.len() == 2
                            && matches!(&elems[1], Type::Nullable(e) if **e == Type::Error) =>
                    {
                        let ret_ok = matches!(
                            &self.current_return,
                            Type::Tuple(r)
                                if r.len() == 2
                                    && matches!(&r[1], Type::Nullable(e) if **e == Type::Error)
                        );
                        if !ret_ok {
                            self.error(
                                format!(
                                    "`?` on `[T, Error?]` requires the enclosing function to return `[U, Error?]`, found `{}`",
                                    self.current_return
                                ),
                                expr.span,
                            );
                            return Type::Unknown;
                        }
                        elems[0].clone()
                    }
                    Type::Nullable(unwrapped) => {
                        if !matches!(&self.current_return, Type::Nullable(_)) {
                            self.error(
                                format!(
                                    "`?` on nullable `{unwrapped}?` requires the enclosing function to return a nullable type `U?`, found `{}`",
                                    self.current_return
                                ),
                                expr.span,
                            );
                            return Type::Unknown;
                        }
                        *unwrapped
                    }
                    other => {
                        self.error(
                            format!("`?` can only be applied to `[T, Error?]` or `T?`, found `{other}`"),
                            expr.span,
                        );
                        Type::Unknown
                    }
                }
            }
            ExprKind::Arrow { .. } => {
                self.error(
                    "arrow functions are currently supported as arguments to `map`, `filter`, `find`, and `forEach`"
                        .to_string(),
                    expr.span,
                );
                Type::Unknown
            }
            ExprKind::Index { object, index } => {
                let obj_ty = self.check_expr(object);
                let idx_ty = self.check_expr(index);
                if idx_ty != Type::Int && idx_ty != Type::Unknown {
                    self.error(
                        format!("index expression must be `int`, found `{idx_ty}`"),
                        index.span,
                    );
                }
                match obj_ty {
                    Type::Array(elem_ty) => *elem_ty,
                    Type::Unknown => Type::Unknown,
                    other => {
                        self.error(
                            format!("cannot index into non-array type `{other}`"),
                            object.span,
                        );
                        Type::Unknown
                    }
                }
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

    fn is_assignable_or_iface(&mut self, actual: &Type, expected: &Type, span: Span) -> bool {
        if is_assignable(actual, expected) {
            return true;
        }
        if let Type::Named(iface_name) = expected
            && let Some(iface) = self.interfaces.get(iface_name).cloned()
        {
            match self.check_satisfies_interface(actual, iface_name, &iface) {
                Ok(()) => return true,
                Err(reason) => {
                    self.error(reason, span);
                    return true; // already reported specific reason
                }
            }
        }
        false
    }

    fn check_satisfies_interface(
        &self,
        actual: &Type,
        iface_name: &str,
        iface: &InterfaceInfo,
    ) -> Result<(), String> {
        let Type::Named(struct_name) = actual else {
            return Err(format!(
                "type `{actual}` does not satisfy interface `{iface_name}`"
            ));
        };
        let Some(fields) = self.structs.get(struct_name) else {
            return Err(format!(
                "type `{struct_name}` does not satisfy interface `{iface_name}`"
            ));
        };
        for (req_name, req_ty) in &iface.fields {
            let Some(f) = fields.iter().find(|f| f.name == *req_name) else {
                return Err(format!(
                    "type `{struct_name}` does not satisfy interface `{iface_name}`: missing field `{req_name}: {req_ty}`"
                ));
            };
            if f.ty != *req_ty {
                return Err(format!(
                    "type `{struct_name}` does not satisfy interface `{iface_name}`: field `{req_name}` has type `{}` (expected `{req_ty}`)",
                    f.ty
                ));
            }
        }
        for req_m in &iface.methods {
            let key = (struct_name.clone(), req_m.name.clone());
            let Some(m) = self.methods.get(&key) else {
                return Err(format!(
                    "type `{struct_name}` does not satisfy interface `{iface_name}`: missing method `{}`",
                    req_m.name
                ));
            };
            if m.params != req_m.params || m.return_type != req_m.return_type {
                return Err(format!(
                    "type `{struct_name}` does not satisfy interface `{iface_name}`: method `{}` has incompatible signature",
                    req_m.name
                ));
            }
        }
        Ok(())
    }

    fn validate_weak_type(&mut self, ty: &Type, span: Span) {
        match ty {
            Type::Weak(inner) => {
                if !matches!(inner.as_ref(), Type::Named(name) if self.ref_types.contains(name)) {
                    self.error(
                        format!(
                            "`weak` references are only supported for `ref type` (got `weak {inner}?`)"
                        ),
                        span,
                    );
                }
            }
            Type::Nullable(inner) | Type::Array(inner) => self.validate_weak_type(inner, span),
            Type::Map(k, v) => {
                self.validate_weak_type(k, span);
                self.validate_weak_type(v, span);
            }
            Type::Tuple(elems) => {
                for e in elems {
                    self.validate_weak_type(e, span);
                }
            }
            _ => {}
        }
    }

    fn error(&mut self, message: String, span: Span) {
        self.errors.push(TypeError {
            message,
            span,
            item_index: self.current_item,
        });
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
        Stmt::ForOf { iterable, body, .. } => {
            expr_mutates_self(iterable, recv_key, mutating)
                || block_mutates_self(body, recv_key, mutating)
        }
        Stmt::ForClassic {
            init,
            condition,
            update,
            body,
            ..
        } => {
            init.as_deref()
                .is_some_and(|s| stmt_mutates_self(s, recv_key, mutating))
                || condition
                    .as_ref()
                    .is_some_and(|e| expr_mutates_self(e, recv_key, mutating))
                || update
                    .as_deref()
                    .is_some_and(|s| stmt_mutates_self(s, recv_key, mutating))
                || block_mutates_self(body, recv_key, mutating)
        }
        Stmt::Expr(e) => expr_mutates_self(e, recv_key, mutating),
        Stmt::Break { .. } | Stmt::Continue { .. } => false,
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
        ExprKind::Member { object, .. }
        | ExprKind::OptionalMember { object, .. }
        | ExprKind::Try { expr: object }
        | ExprKind::Arrow { body: object, .. } => expr_mutates_self(object, recv_key, mutating),
        ExprKind::Tuple(elems) => elems.iter().any(|e| expr_mutates_self(e, recv_key, mutating)),
        ExprKind::ObjectLit(entries) => entries
            .iter()
            .any(|(_, v)| expr_mutates_self(v, recv_key, mutating)),
        ExprKind::Switch { subject, arms } => {
            expr_mutates_self(subject, recv_key, mutating)
                || arms
                    .iter()
                    .any(|a| expr_mutates_self(&a.body, recv_key, mutating))
        }
        ExprKind::Template(parts) => parts.iter().any(|p| match p {
            TemplatePart::Expr(e) => expr_mutates_self(e, recv_key, mutating),
            TemplatePart::Literal(_) => false,
        }),
        _ => false,
    }
}

fn expr_to_tag_value(expr: &Expr) -> Option<TagValue> {
    match &expr.kind {
        ExprKind::Bool(b) => Some(TagValue::Bool(*b)),
        ExprKind::String(s) => Some(TagValue::String(s.clone())),
        _ => None,
    }
}

fn format_tag(tag: &TagValue) -> String {
    match tag {
        TagValue::Bool(b) => b.to_string(),
        TagValue::String(s) => format!("\"{s}\""),
    }
}

pub fn block_always_exits(block: &Block) -> bool {
    block.stmts.iter().any(stmt_always_exits)
}

pub fn stmt_always_exits(stmt: &Stmt) -> bool {
    match stmt {
        Stmt::Return { .. } | Stmt::Break { .. } | Stmt::Continue { .. } => true,
        Stmt::Expr(expr) => matches!(
            &expr.kind,
            ExprKind::Call { callee, .. }
                if matches!(&callee.kind, ExprKind::Ident(n) if n == "exit")
        ),
        Stmt::If {
            then_block,
            else_branch: Some(ElseBranch::Block(else_block)),
            ..
        } => block_always_exits(then_block) && block_always_exits(else_block),
        Stmt::If {
            then_block,
            else_branch: Some(ElseBranch::If(else_if)),
            ..
        } => block_always_exits(then_block) && stmt_always_exits(else_if),
        _ => false,
    }
}

pub fn resolve_type(ty: &TypeExpr) -> Type {
    match &ty.kind {
        TypeKind::Int => Type::Int,
        TypeKind::Float => Type::Float,
        TypeKind::Bool => Type::Bool,
        TypeKind::String => Type::String,
        TypeKind::Void => Type::Void,
        TypeKind::Error => Type::Error,
        TypeKind::Named(name) => Type::Named(name.clone()),
        TypeKind::Generic(name, args) => {
            let parts: Vec<String> = args
                .iter()
                .map(|a| resolve_type(a).to_string())
                .collect();
            Type::Named(format!("{name}__{}", parts.join("__")))
        }
        TypeKind::Nullable(inner) => Type::Nullable(Box::new(resolve_type(inner))),
        TypeKind::Weak(inner) => Type::Weak(Box::new(resolve_type(inner))),
        TypeKind::Array(inner) => Type::Array(Box::new(resolve_type(inner))),
        TypeKind::Map(k, v) => {
            Type::Map(Box::new(resolve_type(k)), Box::new(resolve_type(v)))
        }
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
        (Type::Null, Type::Nullable(_)) | (Type::Null, Type::Weak(_)) => true,
        (Type::Weak(a), Type::Nullable(b)) if a == b => true,
        (other, Type::Nullable(inner)) => is_assignable(other, inner),
        (Type::Weak(a), Type::Weak(b)) => a == b,
        (Type::Nullable(a), Type::Weak(b)) if a == b => true,
        (other, Type::Weak(inner)) if other == inner.as_ref() => true,
        (Type::Tuple(a), Type::Tuple(b)) if a.len() == b.len() => {
            a.iter().zip(b.iter()).all(|(x, y)| is_assignable(x, y))
        }
        _ => false,
    }
}

/// Extracts `(var_name, is_eq_null)` from `x == null`, `null == x`, `x != null`, `null != x`.
pub fn extract_null_check(expr: &Expr) -> Option<(String, bool)> {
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

    #[test]
    fn checks_discriminated_union_and_exhaustive_switch() {
        let ok = r#"
type ApiResult =
  | { ok: true, value: string }
  | { ok: false, error: string }

function handle(res: ApiResult): string {
  return switch (res) {
    case { ok: true, value } => `OK: ${value}`,
    case { ok: false, error } => `Error: ${error}`,
  }
}

function main(): void {
  const r: ApiResult = { ok: true, value: "nami" }
  println(handle(r))
}
"#;
        assert!(check_src(ok).is_ok());

        // Missing `ok: false` arm must fail exhaustiveness check
        let non_exhaustive = r#"
type ApiResult =
  | { ok: true, value: string }
  | { ok: false, error: string }

function handle(res: ApiResult): string {
  return switch (res) {
    case { ok: true, value } => `OK: ${value}`,
  }
}
"#;
        let errs = check_src(non_exhaustive).unwrap_err();
        assert!(errs[0].message.contains("non-exhaustive"));
    }

    #[test]
    fn checks_arrays_indexing_and_for_loops() {
        let ok = r#"
function main(): void {
  let nums: int[] = [10, 20, 30]
  nums[0] = 99
  let sum = 0
  for (const n of nums) {
    sum = sum + n
  }
  for (let i = 0; i < nums.length; i = i + 1) {
    println(nums[i])
  }
  println(sum)
}
"#;
        assert!(check_src(ok).is_ok());

        let bad_const_idx = r#"
function main(): void {
  const nums: int[] = [1, 2, 3]
  nums[0] = 9
}
"#;
        let errs = check_src(bad_const_idx).unwrap_err();
        assert!(errs[0].message.contains("deeply immutable"));
    }

    #[test]
    fn checks_dynamic_arrays_and_break_continue() {
        let ok = r#"
function main(): void {
  let nums: int[] = [1, 2]
  nums.push(3)
  const last = nums.pop() ?? 0
  for (let i = 0; i < 10; i = i + 1) {
    if (i == 2) {
      continue
    }
    if (i == 5) {
      break
    }
    println(i)
  }
  println(last)
}
"#;
        assert!(check_src(ok).is_ok());

        let bad_push = r#"
function main(): void {
  const nums: int[] = [1, 2]
  nums.push(3)
}
"#;
        let errs = check_src(bad_push).unwrap_err();
        assert!(errs[0].message.contains("mutating method"));

        let bad_break = "function main(): void { break }";
        let errs = check_src(bad_break).unwrap_err();
        assert!(errs[0].message.contains("inside a loop"));
    }

    #[test]
    fn checks_extended_array_methods() {
        let ok = r#"
function main(): void {
  let nums: int[] = [1, 2, 3]
  const empty = nums.isEmpty()
  const f = nums.first() ?? 0
  const l = nums.last() ?? 0
  const has2 = nums.contains(2)
  const idx = nums.indexOf(3) ?? -1
  nums.unshift(0)
  const s = nums.shift() ?? -1
  nums.reverse()
  nums.clear()
  const tags: string[] = ["a", "b", "c"]
  const joined = tags.join(", ")
  println(`${empty} ${f} ${l} ${has2} ${idx} ${s} ${joined}`)
}
"#;
        assert!(check_src(ok).is_ok());

        // `clear` on `const` must fail
        let bad_clear = r#"
function main(): void {
  const nums: int[] = [1, 2]
  nums.clear()
}
"#;
        let errs = check_src(bad_clear).unwrap_err();
        assert!(errs[0].message.contains("mutating method"));
    }

    #[test]
    fn checks_error_propagation_and_optional_chaining() {
        let ok = r#"
type User = {
  id!: int
  name: string
  email?: string
}

function parseAge(raw: string): [int, Error?] {
  const n = toInt(raw)
  if (n == null) {
    return [0, Error("invalid")]
  }
  return [n, null]
}

function doubleAge(raw: string): [int, Error?] {
  const age = parseAge(raw)?
  return [age * 2, null]
}

function parsePlusOne(raw: string): int? {
  const n = toInt(raw)?
  return n + 1
}

function getEmail(user: User?): string {
  return user?.email ?? "none"
}

function getName(user: User?): string {
  return user?.name ?? "guest"
}

function main(): void {
  const [d, err] = doubleAge("21")
  if (err != null) {
    println(err.message)
    return
  }
  println(d)
  println(parsePlusOne("41") ?? 0)
  const u: User? = null
  println(getEmail(u))
  println(getName(u))
}
"#;
        assert!(check_src(ok).is_ok());

        // `?` in a `void` function must fail
        let bad_try = r#"
function main(): void {
  const n = toInt("1")?
  println(n)
}
"#;
        assert!(check_src(bad_try).is_err());

        // `?.` on non-nullable struct must fail
        let bad_opt = r#"
type User = { name: string }
function get(u: User): string {
  return u?.name ?? "x"
}
"#;
        assert!(check_src(bad_opt).is_err());
    }

    #[test]
    fn checks_structural_interfaces() {
        let ok = r#"
interface Named {
  name: string
  greet(self): string
}

type User = {
  id!: int
  name: string
}

function User.greet(self): string {
  return `Hi, ${self.name}`
}

function show(x: Named): void {
  println(`${x.name}: ${x.greet()}`)
}

function main(): void {
  const alice: User = { id: 1, name: "Alice" }
  show(alice)
}
"#;
        assert!(check_src(ok).is_ok());

        let missing_method = r#"
interface Named {
  name: string
  greet(self): string
}

type Bot = {
  name: string
}

function show(x: Named): void {
  println(x.name)
}

function main(): void {
  const b: Bot = { name: "R2" }
  show(b)
}
"#;
        let errs = check_src(missing_method).unwrap_err();
        assert!(errs[0].message.contains("missing method `greet`"));
    }

    #[test]
    fn checks_higher_order_array_methods_with_arrow_functions() {
        let ok = r#"
function main(): void {
  const nums: int[] = [1, 2, 3, 4]
  const factor = 10
  const scaled = nums.map(x => x * factor)
  const big = scaled.filter(n => n > 20)
  const first = big.find(n => n == 30) ?? -1
  const labels = big.map(n => `#${n}`)
  labels.forEach(s => println(s))
  println(first)
}
"#;
        assert!(check_src(ok).is_ok());

        let bad_filter = r#"
function main(): void {
  const nums: int[] = [1, 2, 3]
  const bad = nums.filter(x => x + 1)
  println(bad.length)
}
"#;
        let errs = check_src(bad_filter).unwrap_err();
        assert!(errs[0].message.contains("must return `bool`"));
    }

    #[test]
    fn checks_string_methods() {
        let ok = r#"
function main(): void {
  const s = "  Hello, Nami!  "
  const t = s.trim()
  const u = t.toUpper()
  const l = t.toLower()
  const has = t.includes("Nami")
  const sw = t.startsWith("Hello")
  const ew = t.endsWith("!")
  const rep = t.replace("Nami", "World")
  const parts = t.split(", ")
  println(`${u} ${l} ${has} ${sw} ${ew} ${rep} ${parts.length}`)
}
"#;
        assert!(check_src(ok).is_ok());

        let bad = r#"
function main(): void {
  const s = "hi"
  const b = s.includes(123)
  println(b)
}
"#;
        assert!(check_src(bad).is_err());
    }

    #[test]
    fn checks_maps_and_nested_maps() {
        let ok = r#"
function main(): void {
  let scores: Map<string, int> = {}
  scores.set("alice", 95)
  scores.set("bob", 88)
  const a = scores.get("alice") ?? 0
  const hasBob = scores.has("bob")
  const ks = scores.keys()
  const vs = scores.values()
  println(`${a} ${hasBob} ${ks.length} ${vs.length} ${scores.length}`)
  scores.delete("bob")
  scores.clear()

  let byId: Map<int, string> = {}
  byId.set(1, "one")

  let flags: Map<bool, string> = {}
  flags.set(true, "yes")

  let nested: Map<string, Map<string, int>> = {}
  let inner: Map<string, int> = {}
  inner.set("x", 42)
  nested.set("grp", inner)
}
"#;
        assert!(check_src(ok).is_ok());

        let bad_const = r#"
function main(): void {
  const m: Map<string, int> = {}
  m.set("a", 1)
}
"#;
        assert!(check_src(bad_const).is_err());

        let bad_key = r#"
function main(): void {
  let m: Map<float, int> = {}
  m.set(1.5, 1)
}
"#;
        assert!(check_src(bad_key).is_err());
    }

    #[test]
    fn monomorphizes_generics_and_checks_bounds() {
        let ok = r#"
interface Named {
  name: string
}

type User = {
  name: string
  age: int
}

type Box<T> = {
  value: T
}

function identity<T>(x: T): T {
  return x
}

function greet<T: Named>(item: T): string {
  return `Hi, ${item.name}!`
}

function main(): void {
  const n = identity(42)
  const s = identity("nami")
  const b: Box<int> = { value: n }
  const u: User = { name: "Nami", age: 1 }
  println(`${s} ${b.value} ${greet(u)}`)
}
"#;
        let parsed = nami_parser::parse(ok).expect("parse ok");
        let mono = monomorphize(&parsed).expect("monomorphize ok");
        assert!(check(&mono).is_ok());

        let bad_bound = r#"
interface Named {
  name: string
}

type Point = {
  x: int
  y: int
}

function greet<T: Named>(item: T): string {
  return item.name
}

function main(): void {
  const p: Point = { x: 1, y: 2 }
  println(greet(p))
}
"#;
        let parsed_bad = nami_parser::parse(bad_bound).expect("parse bad");
        let err = monomorphize(&parsed_bad).expect_err("should fail bound check");
        assert!(err[0].message.contains("does not satisfy bound `Named`"));
    }

    #[test]
    fn checks_ref_type_and_weak_references() {
        let ok_src = r#"
ref type Node = {
  name: string,
  child?: Node,
  parent?: weak Node
}

function main(): void {
  let parent: Node = { name: "root" }
  let child: Node = { name: "leaf", parent: parent }
  parent.child = child
  const pName = child.parent?.name ?? "gone"
  println(pName)
  const up: Node? = child.parent
  if (up != null) {
    println(up.name)
  }
}
"#;
        let program = parse(ok_src).unwrap();
        assert!(check(&program).is_ok(), "{:?}", check(&program));

        let bad_val_weak = r#"
type Point = { x: int, y: int }
function main(): void {
  const p: weak Point? = null
}
"#;
        let program = parse(bad_val_weak).unwrap();
        let errs = check(&program).unwrap_err();
        assert!(
            errs.iter()
                .any(|e| e.message.contains("`weak` references are only supported for `ref type`")),
            "unexpected errors: {errs:?}"
        );

        let bad_prim_weak = r#"
function main(): void {
  const w: weak int? = null
}
"#;
        let program = parse(bad_prim_weak).unwrap();
        let errs = check(&program).unwrap_err();
        assert!(
            errs.iter()
                .any(|e| e.message.contains("`weak` references are only supported for `ref type`")),
            "unexpected errors: {errs:?}"
        );
    }

    #[test]
    fn checks_json_builtins() {
        let src = r#"
function main(): void {
  const [doc, err] = parseJSON("{\"name\":\"Nami\",\"ok\":true,\"scores\":[1,2,3]}")
  if (err != null) {
    println(err.message)
    exit(1)
  }
  const name = doc.get("name")
  if (name != null) {
    println(name.asString() ?? "unknown")
  }
  const scores = doc.get("scores")
  if (scores != null) {
    println(scores.length)
    const first = scores.at(0)
    if (first != null) {
      println(first.asInt() ?? -1)
    }
  }
  println(toJSON(doc))
}
"#;
        let program = parse(src).unwrap();
        assert!(check(&program).is_ok(), "{:?}", check(&program));
    }
}
