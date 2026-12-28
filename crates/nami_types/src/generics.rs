use std::collections::{BTreeSet, HashMap};

use nami_lexer::Span;
use nami_parser::ast::{
    BinaryOp, BindingPattern, Block, ElseBranch, Expr, ExprKind, FunctionDecl, InterfaceDecl, Item,
    Param, Program, Stmt, StructField, SwitchArm, TemplatePart, TypeDecl, TypeExpr, TypeKind,
};

use crate::{Type, TypeError, resolve_type};

/// Monomorphizes all generic `type Foo<T>` and `function bar<T>(...)` declarations into
/// concrete, non-generic AST nodes, validating interface bounds (`T: Interface`) along the way.
pub fn monomorphize(program: &Program) -> Result<Program, Vec<TypeError>> {
    let has_generics = program.items.iter().any(|item| match item {
        Item::TypeDecl(td) => !td.type_params.is_empty(),
        Item::Function(fd) => !fd.type_params.is_empty(),
        _ => false,
    });
    if !has_generics {
        return Ok(program.clone());
    }

    let mut mono = Monomorphizer::new(program);
    let mut concrete_items = Vec::new();

    for item in &program.items {
        match item {
            Item::TypeDecl(td) if !td.type_params.is_empty() => {}
            Item::Function(fd) if !fd.type_params.is_empty() => {}
            Item::TypeDecl(td) => {
                let mut fields = Vec::with_capacity(td.fields.len());
                for f in &td.fields {
                    let ty = mono.rewrite_type(&f.ty, &HashMap::new());
                    fields.push(StructField { ty, ..f.clone() });
                }
                concrete_items.push(Item::TypeDecl(TypeDecl {
                    fields,
                    ..td.clone()
                }));
            }
            Item::Function(fd) => {
                let mut scope = HashMap::new();
                let mut params = Vec::with_capacity(fd.params.len());
                for p in &fd.params {
                    let ty = mono.rewrite_type(&p.ty, &HashMap::new());
                    scope.insert(p.name.clone(), resolve_type(&ty));
                    params.push(Param { ty, ..p.clone() });
                }
                let receiver = fd
                    .receiver
                    .as_ref()
                    .map(|r| mono.rewrite_type(r, &HashMap::new()));
                let return_type = fd
                    .return_type
                    .as_ref()
                    .map(|r| mono.rewrite_type(r, &HashMap::new()));
                let body = mono.rewrite_block(&fd.body, &HashMap::new(), &mut scope);
                concrete_items.push(Item::Function(FunctionDecl {
                    receiver,
                    params,
                    return_type,
                    body,
                    ..fd.clone()
                }));
            }
            other => concrete_items.push(other.clone()),
        }
    }

    if !mono.errors.is_empty() {
        return Err(mono.errors);
    }

    let mut out_items = Vec::with_capacity(
        mono.generated_types.len() + concrete_items.len() + mono.generated_fns.len(),
    );
    let mut concrete_fns = Vec::new();
    for item in concrete_items {
        if matches!(item, Item::Function(_)) {
            concrete_fns.push(item);
        } else {
            out_items.push(item);
        }
    }
    for td in mono.generated_types {
        out_items.push(Item::TypeDecl(td));
    }
    out_items.extend(concrete_fns);
    for fd in mono.generated_fns {
        out_items.push(Item::Function(fd));
    }

    Ok(Program { items: out_items })
}

struct Monomorphizer {
    generic_types: HashMap<String, TypeDecl>,
    generic_fns: HashMap<String, FunctionDecl>,
    concrete_structs: HashMap<String, Vec<(String, Type)>>,
    interfaces: HashMap<String, InterfaceDecl>,
    fn_returns: HashMap<String, Type>,
    method_returns: HashMap<(String, String), Type>,
    emitted_types: BTreeSet<String>,
    emitted_fns: BTreeSet<String>,
    generated_types: Vec<TypeDecl>,
    generated_fns: Vec<FunctionDecl>,
    errors: Vec<TypeError>,
}

impl Monomorphizer {
    fn new(program: &Program) -> Self {
        let mut generic_types = HashMap::new();
        let mut generic_fns = HashMap::new();
        let mut concrete_structs = HashMap::new();
        let mut interfaces = HashMap::new();
        let mut fn_returns = HashMap::new();
        let mut method_returns = HashMap::new();

        fn_returns.insert("toInt".to_string(), Type::Nullable(Box::new(Type::Int)));
        fn_returns.insert("toFloat".to_string(), Type::Nullable(Box::new(Type::Float)));
        fn_returns.insert("toString".to_string(), Type::String);
        fn_returns.insert("toBool".to_string(), Type::Bool);
        fn_returns.insert("Error".to_string(), Type::Error);

        for item in &program.items {
            match item {
                Item::InterfaceDecl(id) => {
                    interfaces.insert(id.name.clone(), id.clone());
                }
                Item::TypeDecl(td) => {
                    if !td.type_params.is_empty() {
                        generic_types.insert(td.name.clone(), td.clone());
                    } else {
                        let fields = td
                            .fields
                            .iter()
                            .map(|f| {
                                let base = resolve_type(&f.ty);
                                let ft = if f.optional && !matches!(base, Type::Nullable(_)) {
                                    Type::Nullable(Box::new(base))
                                } else {
                                    base
                                };
                                (f.name.clone(), ft)
                            })
                            .collect();
                        concrete_structs.insert(td.name.clone(), fields);
                    }
                }
                Item::Function(fd) => {
                    if !fd.type_params.is_empty() {
                        generic_fns.insert(fd.name.clone(), fd.clone());
                    } else {
                        let ret = fd
                            .return_type
                            .as_ref()
                            .map(resolve_type)
                            .unwrap_or(Type::Void);
                        if let Some(recv) = &fd.receiver {
                            let key = crate::type_key(&resolve_type(recv));
                            method_returns.insert((key, fd.name.clone()), ret);
                        } else {
                            fn_returns.insert(fd.name.clone(), ret);
                        }
                    }
                }
                _ => {}
            }
        }

        Self {
            generic_types,
            generic_fns,
            concrete_structs,
            interfaces,
            fn_returns,
            method_returns,
            emitted_types: BTreeSet::new(),
            emitted_fns: BTreeSet::new(),
            generated_types: Vec::new(),
            generated_fns: Vec::new(),
            errors: Vec::new(),
        }
    }

    fn error(&mut self, message: String, span: Span) {
        self.errors.push(TypeError {
            message,
            span,
            item_index: None,
        });
    }

    fn rewrite_type(&mut self, ty: &TypeExpr, subst: &HashMap<String, TypeExpr>) -> TypeExpr {
        match &ty.kind {
            TypeKind::Named(name) => {
                if let Some(rep) = subst.get(name) {
                    return rep.clone();
                }
                ty.clone()
            }
            TypeKind::Qualified { .. } => ty.clone(),
            TypeKind::Generic(name, args) => {
                let rewritten_args: Vec<TypeExpr> =
                    args.iter().map(|a| self.rewrite_type(a, subst)).collect();
                let Some(td) = self.generic_types.get(name).cloned() else {
                    self.error(format!("unknown generic type `{name}`"), ty.span);
                    return TypeExpr {
                        kind: TypeKind::Named(name.clone()),
                        span: ty.span,
                    };
                };
                if rewritten_args.len() != td.type_params.len() {
                    self.error(
                        format!(
                            "generic type `{name}` expects {} type argument(s), got {}",
                            td.type_params.len(),
                            rewritten_args.len()
                        ),
                        ty.span,
                    );
                    return TypeExpr {
                        kind: TypeKind::Named(name.clone()),
                        span: ty.span,
                    };
                }
                let mut inner_subst = HashMap::new();
                let mut mangle_parts = Vec::with_capacity(rewritten_args.len());
                for (tp, arg_expr) in td.type_params.iter().zip(rewritten_args.iter()) {
                    let arg_ty = resolve_type(arg_expr);
                    if let Some(bound) = &tp.bound {
                        self.check_bound(&arg_ty, bound, &tp.name, ty.span);
                    }
                    mangle_parts.push(mangle_type(&arg_ty));
                    inner_subst.insert(tp.name.clone(), arg_expr.clone());
                }
                let mangled = format!("{name}__{}", mangle_parts.join("__"));
                if self.emitted_types.insert(mangled.clone()) {
                    let mut fields = Vec::with_capacity(td.fields.len());
                    let mut field_tys = Vec::with_capacity(td.fields.len());
                    for f in &td.fields {
                        let f_ty = self.rewrite_type(&f.ty, &inner_subst);
                        let resolved = resolve_type(&f_ty);
                        let ft = if f.optional && !matches!(resolved, Type::Nullable(_)) {
                            Type::Nullable(Box::new(resolved))
                        } else {
                            resolved
                        };
                        field_tys.push((f.name.clone(), ft));
                        fields.push(StructField {
                            ty: f_ty,
                            ..f.clone()
                        });
                    }
                    self.concrete_structs.insert(mangled.clone(), field_tys);
                    self.generated_types.push(TypeDecl {
                        exported: td.exported,
                        is_ref: td.is_ref,
                        name: mangled.clone(),
                        type_params: Vec::new(),
                        fields,
                        span: td.span,
                    });
                }
                TypeExpr {
                    kind: TypeKind::Named(mangled),
                    span: ty.span,
                }
            }
            TypeKind::Nullable(inner) => TypeExpr {
                kind: TypeKind::Nullable(Box::new(self.rewrite_type(inner, subst))),
                span: ty.span,
            },
            TypeKind::Weak(inner) => TypeExpr {
                kind: TypeKind::Weak(Box::new(self.rewrite_type(inner, subst))),
                span: ty.span,
            },
            TypeKind::Array(inner) => TypeExpr {
                kind: TypeKind::Array(Box::new(self.rewrite_type(inner, subst))),
                span: ty.span,
            },
            TypeKind::Map(k, v) => TypeExpr {
                kind: TypeKind::Map(
                    Box::new(self.rewrite_type(k, subst)),
                    Box::new(self.rewrite_type(v, subst)),
                ),
                span: ty.span,
            },
            TypeKind::Tuple(elems) => TypeExpr {
                kind: TypeKind::Tuple(elems.iter().map(|e| self.rewrite_type(e, subst)).collect()),
                span: ty.span,
            },
            TypeKind::Fn(params, ret) => TypeExpr {
                kind: TypeKind::Fn(
                    params.iter().map(|p| self.rewrite_type(p, subst)).collect(),
                    Box::new(self.rewrite_type(ret, subst)),
                ),
                span: ty.span,
            },
            _ => ty.clone(),
        }
    }

    fn check_bound(&mut self, actual: &Type, iface_name: &str, param_name: &str, span: Span) {
        let Some(iface) = self.interfaces.get(iface_name).cloned() else {
            self.error(
                format!("unknown interface bound `{iface_name}` for type parameter `{param_name}`"),
                span,
            );
            return;
        };
        let key = crate::type_key(actual);
        if let Type::Named(struct_name) = actual
            && struct_name == iface_name
        {
            return;
        }
        for (fname, _) in &iface.fields {
            let has_field = match actual {
                Type::Named(struct_name) => self
                    .concrete_structs
                    .get(struct_name)
                    .is_some_and(|fs| fs.iter().any(|(n, _)| n == fname)),
                Type::String => fname == "length",
                Type::Error => fname == "message",
                _ => false,
            };
            if !has_field {
                self.error(
                    format!(
                        "type `{actual}` does not satisfy bound `{iface_name}` for `{param_name}` (missing field `{fname}`)"
                    ),
                    span,
                );
            }
        }
        for m in &iface.methods {
            let has_method = self
                .method_returns
                .contains_key(&(key.clone(), m.name.clone()));
            if !has_method {
                self.error(
                    format!(
                        "type `{actual}` does not satisfy bound `{iface_name}` for `{param_name}` (missing method `{}`)",
                        m.name
                    ),
                    span,
                );
            }
        }
    }

    fn rewrite_block(
        &mut self,
        block: &Block,
        subst: &HashMap<String, TypeExpr>,
        scope: &mut HashMap<String, Type>,
    ) -> Block {
        let mut inner_scope = scope.clone();
        let stmts = block
            .stmts
            .iter()
            .map(|s| self.rewrite_stmt(s, subst, &mut inner_scope))
            .collect();
        Block {
            stmts,
            span: block.span,
        }
    }

    fn rewrite_stmt(
        &mut self,
        stmt: &Stmt,
        subst: &HashMap<String, TypeExpr>,
        scope: &mut HashMap<String, Type>,
    ) -> Stmt {
        match stmt {
            Stmt::VarDecl {
                mutable,
                pattern,
                ty,
                value,
                span,
            } => {
                let new_ty = ty.as_ref().map(|t| self.rewrite_type(t, subst));
                let new_val = self.rewrite_expr(value, subst, scope);
                if let BindingPattern::Ident(name) = pattern {
                    let var_ty = new_ty
                        .as_ref()
                        .map(resolve_type)
                        .unwrap_or_else(|| self.infer_simple(&new_val, scope));
                    scope.insert(name.clone(), var_ty);
                }
                Stmt::VarDecl {
                    mutable: *mutable,
                    pattern: pattern.clone(),
                    ty: new_ty,
                    value: new_val,
                    span: *span,
                }
            }
            Stmt::Assign {
                target,
                value,
                span,
            } => Stmt::Assign {
                target: self.rewrite_expr(target, subst, scope),
                value: self.rewrite_expr(value, subst, scope),
                span: *span,
            },
            Stmt::Return { value, span } => Stmt::Return {
                value: value.as_ref().map(|v| self.rewrite_expr(v, subst, scope)),
                span: *span,
            },
            Stmt::If {
                condition,
                then_block,
                else_branch,
                span,
            } => Stmt::If {
                condition: self.rewrite_expr(condition, subst, scope),
                then_block: self.rewrite_block(then_block, subst, scope),
                else_branch: else_branch.as_ref().map(|eb| match eb {
                    ElseBranch::Block(b) => ElseBranch::Block(self.rewrite_block(b, subst, scope)),
                    ElseBranch::If(s) => {
                        ElseBranch::If(Box::new(self.rewrite_stmt(s, subst, scope)))
                    }
                }),
                span: *span,
            },
            Stmt::While {
                condition,
                body,
                span,
            } => Stmt::While {
                condition: self.rewrite_expr(condition, subst, scope),
                body: self.rewrite_block(body, subst, scope),
                span: *span,
            },
            Stmt::ForOf {
                mutable,
                binding,
                iterable,
                body,
                span,
            } => {
                let iter_new = self.rewrite_expr(iterable, subst, scope);
                let mut inner = scope.clone();
                if let Type::Array(elem) = self.infer_simple(&iter_new, scope) {
                    inner.insert(binding.clone(), *elem);
                }
                Stmt::ForOf {
                    mutable: *mutable,
                    binding: binding.clone(),
                    iterable: iter_new,
                    body: self.rewrite_block(body, subst, &mut inner),
                    span: *span,
                }
            }
            Stmt::ForClassic {
                init,
                condition,
                update,
                body,
                span,
            } => {
                let mut inner = scope.clone();
                let new_init = init
                    .as_ref()
                    .map(|i| Box::new(self.rewrite_stmt(i, subst, &mut inner)));
                let new_cond = condition
                    .as_ref()
                    .map(|c| self.rewrite_expr(c, subst, &mut inner));
                let new_upd = update
                    .as_ref()
                    .map(|u| Box::new(self.rewrite_stmt(u, subst, &mut inner)));
                Stmt::ForClassic {
                    init: new_init,
                    condition: new_cond,
                    update: new_upd,
                    body: self.rewrite_block(body, subst, &mut inner),
                    span: *span,
                }
            }
            Stmt::Expr(e) => Stmt::Expr(self.rewrite_expr(e, subst, scope)),
            Stmt::Break { span } => Stmt::Break { span: *span },
            Stmt::Continue { span } => Stmt::Continue { span: *span },
            Stmt::Arena { body, span } => Stmt::Arena {
                body: self.rewrite_block(body, subst, scope),
                span: *span,
            },
        }
    }

    #[allow(clippy::only_used_in_recursion)]
    fn rewrite_expr(
        &mut self,
        expr: &Expr,
        subst: &HashMap<String, TypeExpr>,
        scope: &mut HashMap<String, Type>,
    ) -> Expr {
        let kind = match &expr.kind {
            ExprKind::Call { callee, args } => {
                let new_args: Vec<Expr> = args
                    .iter()
                    .map(|a| self.rewrite_expr(a, subst, scope))
                    .collect();
                if let ExprKind::Ident(fn_name) = &callee.kind
                    && let Some(fd) = self.generic_fns.get(fn_name).cloned()
                {
                    let mangled = self.instantiate_fn(&fd, &new_args, scope, expr.span);
                    return Expr {
                        kind: ExprKind::Call {
                            callee: Box::new(Expr {
                                kind: ExprKind::Ident(mangled),
                                span: callee.span,
                            }),
                            args: new_args,
                        },
                        span: expr.span,
                    };
                }
                ExprKind::Call {
                    callee: Box::new(self.rewrite_expr(callee, subst, scope)),
                    args: new_args,
                }
            }
            ExprKind::Binary { op, left, right } => ExprKind::Binary {
                op: *op,
                left: Box::new(self.rewrite_expr(left, subst, scope)),
                right: Box::new(self.rewrite_expr(right, subst, scope)),
            },
            ExprKind::Unary { op, expr: inner } => ExprKind::Unary {
                op: *op,
                expr: Box::new(self.rewrite_expr(inner, subst, scope)),
            },
            ExprKind::Try { expr: inner } => ExprKind::Try {
                expr: Box::new(self.rewrite_expr(inner, subst, scope)),
            },
            ExprKind::Await { expr: inner } => ExprKind::Await {
                expr: Box::new(self.rewrite_expr(inner, subst, scope)),
            },
            ExprKind::Member { object, property } => ExprKind::Member {
                object: Box::new(self.rewrite_expr(object, subst, scope)),
                property: property.clone(),
            },
            ExprKind::OptionalMember { object, property } => ExprKind::OptionalMember {
                object: Box::new(self.rewrite_expr(object, subst, scope)),
                property: property.clone(),
            },
            ExprKind::Index { object, index } => ExprKind::Index {
                object: Box::new(self.rewrite_expr(object, subst, scope)),
                index: Box::new(self.rewrite_expr(index, subst, scope)),
            },
            ExprKind::Tuple(elems) => ExprKind::Tuple(
                elems
                    .iter()
                    .map(|e| self.rewrite_expr(e, subst, scope))
                    .collect(),
            ),
            ExprKind::ObjectLit(entries) => ExprKind::ObjectLit(
                entries
                    .iter()
                    .map(|(k, v)| (k.clone(), self.rewrite_expr(v, subst, scope)))
                    .collect(),
            ),
            ExprKind::Template(parts) => ExprKind::Template(
                parts
                    .iter()
                    .map(|p| match p {
                        TemplatePart::Literal(s) => TemplatePart::Literal(s.clone()),
                        TemplatePart::Expr { expr: e, format } => TemplatePart::Expr {
                            expr: self.rewrite_expr(e, subst, scope),
                            format: format.clone(),
                        },
                    })
                    .collect(),
            ),
            ExprKind::Switch { subject, arms } => ExprKind::Switch {
                subject: Box::new(self.rewrite_expr(subject, subst, scope)),
                arms: arms
                    .iter()
                    .map(|arm| SwitchArm {
                        body: self.rewrite_expr(&arm.body, subst, scope),
                        ..arm.clone()
                    })
                    .collect(),
            },
            ExprKind::Arrow { param, body } => ExprKind::Arrow {
                param: param.clone(),
                body: Box::new(self.rewrite_expr(body, subst, scope)),
            },
            ExprKind::Closure {
                params,
                return_type,
                body,
            } => ExprKind::Closure {
                params: params
                    .iter()
                    .map(|p| Param {
                        name: p.name.clone(),
                        ty: self.rewrite_type(&p.ty, subst),
                        is_view: p.is_view,
                        span: p.span,
                    })
                    .collect(),
                return_type: return_type.as_ref().map(|t| self.rewrite_type(t, subst)),
                body: self.rewrite_block(body, subst, scope),
            },
            other => other.clone(),
        };
        Expr {
            kind,
            span: expr.span,
        }
    }

    fn instantiate_fn(
        &mut self,
        fd: &FunctionDecl,
        args: &[Expr],
        scope: &HashMap<String, Type>,
        call_span: Span,
    ) -> String {
        let mut inferred: HashMap<String, Type> = HashMap::new();
        for (p, a) in fd.params.iter().zip(args.iter()) {
            let actual = self.infer_simple(a, scope);
            unify_type(&p.ty.kind, &actual, &mut inferred);
        }

        let mut inner_subst = HashMap::new();
        let mut mangle_parts = Vec::with_capacity(fd.type_params.len());
        for tp in &fd.type_params {
            let Some(conc) = inferred.get(&tp.name).cloned() else {
                self.error(
                    format!(
                        "cannot infer type argument `{}` for generic function `{}`",
                        tp.name, fd.name
                    ),
                    call_span,
                );
                return fd.name.clone();
            };
            if let Some(bound) = &tp.bound {
                self.check_bound(&conc, bound, &tp.name, call_span);
            }
            mangle_parts.push(mangle_type(&conc));
            inner_subst.insert(tp.name.clone(), type_to_expr(&conc, tp.span));
        }

        let mangled = format!("{}__{}", fd.name, mangle_parts.join("__"));
        if self.emitted_fns.insert(mangled.clone()) {
            let mut fn_scope = HashMap::new();
            let params: Vec<Param> = fd
                .params
                .iter()
                .map(|p| {
                    let ty = self.rewrite_type(&p.ty, &inner_subst);
                    fn_scope.insert(p.name.clone(), resolve_type(&ty));
                    Param { ty, ..p.clone() }
                })
                .collect();
            let return_type = fd
                .return_type
                .as_ref()
                .map(|r| self.rewrite_type(r, &inner_subst));
            let ret_resolved = return_type.as_ref().map(resolve_type).unwrap_or(Type::Void);
            self.fn_returns.insert(mangled.clone(), ret_resolved);
            let body = self.rewrite_block(&fd.body, &inner_subst, &mut fn_scope);
            self.generated_fns.push(FunctionDecl {
                exported: false,
                is_async: fd.is_async,
                receiver: None,
                name: mangled.clone(),
                type_params: Vec::new(),
                params,
                return_type,
                body,
                span: fd.span,
            });
        }
        mangled
    }

    fn infer_simple(&self, expr: &Expr, scope: &HashMap<String, Type>) -> Type {
        match &expr.kind {
            ExprKind::Int(_) => Type::Int,
            ExprKind::Float(_) => Type::Float,
            ExprKind::Bool(_) => Type::Bool,
            ExprKind::String(_) | ExprKind::Template(_) => Type::String,
            ExprKind::Null => Type::Null,
            ExprKind::Ident(n) => scope.get(n).cloned().unwrap_or(Type::Unknown),
            ExprKind::Tuple(elems) if !elems.is_empty() => {
                let t0 = self.infer_simple(&elems[0], scope);
                if elems.iter().all(|e| self.infer_simple(e, scope) == t0) {
                    Type::Array(Box::new(t0))
                } else {
                    Type::Tuple(elems.iter().map(|e| self.infer_simple(e, scope)).collect())
                }
            }
            ExprKind::Member { object, property } => {
                let obj = self.infer_simple(object, scope);
                match (obj, property.as_str()) {
                    (Type::String, "length")
                    | (Type::Array(_), "length")
                    | (Type::Map(_, _), "length") => Type::Int,
                    (Type::Error, "message") => Type::String,
                    (Type::Named(sn), prop) => self
                        .concrete_structs
                        .get(&sn)
                        .and_then(|fs| fs.iter().find(|(n, _)| n == prop))
                        .map(|(_, t)| t.clone())
                        .unwrap_or(Type::Unknown),
                    _ => Type::Unknown,
                }
            }
            ExprKind::Call { callee, .. } => match &callee.kind {
                ExprKind::Ident(n) => self.fn_returns.get(n).cloned().unwrap_or(Type::Unknown),
                ExprKind::Member { object, property } => {
                    let obj = self.infer_simple(object, scope);
                    let key = crate::type_key(&obj);
                    self.method_returns
                        .get(&(key, property.clone()))
                        .cloned()
                        .unwrap_or(Type::Unknown)
                }
                _ => Type::Unknown,
            },
            ExprKind::Binary { op, .. } => match op {
                BinaryOp::Eq
                | BinaryOp::NotEq
                | BinaryOp::Lt
                | BinaryOp::LtEq
                | BinaryOp::Gt
                | BinaryOp::GtEq
                | BinaryOp::And
                | BinaryOp::Or => Type::Bool,
                BinaryOp::Add => Type::Int,
                _ => Type::Int,
            },
            _ => Type::Unknown,
        }
    }
}

fn unify_type(param: &TypeKind, actual: &Type, out: &mut HashMap<String, Type>) {
    match (param, actual) {
        (TypeKind::Named(name), conc) if *conc != Type::Unknown => {
            out.entry(name.clone()).or_insert_with(|| conc.clone());
        }
        (TypeKind::Array(p_inner), Type::Array(a_inner)) => {
            unify_type(&p_inner.kind, a_inner, out);
        }
        (TypeKind::Nullable(p_inner), Type::Nullable(a_inner)) => {
            unify_type(&p_inner.kind, a_inner, out);
        }
        (TypeKind::Weak(p_inner), Type::Weak(a_inner)) => {
            unify_type(&p_inner.kind, a_inner, out);
        }
        (TypeKind::Map(pk, pv), Type::Map(ak, av)) => {
            unify_type(&pk.kind, ak, out);
            unify_type(&pv.kind, av, out);
        }
        (TypeKind::Generic(pname, pargs), Type::Named(aname)) => {
            if let Some(rest) = aname.strip_prefix(&format!("{pname}__")) {
                let parts: Vec<&str> = rest.split("__").collect();
                if parts.len() == pargs.len() {
                    for (pa, part) in pargs.iter().zip(parts.iter()) {
                        let parsed = unmangle_type(part);
                        unify_type(&pa.kind, &parsed, out);
                    }
                }
            }
        }
        _ => {}
    }
}

fn mangle_type(ty: &Type) -> String {
    match ty {
        Type::Int => "int".to_string(),
        Type::Float => "float".to_string(),
        Type::Bool => "bool".to_string(),
        Type::String => "string".to_string(),
        Type::Void => "void".to_string(),
        Type::Ptr => "ptr".to_string(),
        Type::Error => "Error".to_string(),
        Type::Named(n) => n.clone(),
        Type::Nullable(inner) => format!("opt_{}", mangle_type(inner)),
        Type::Array(inner) => format!("arr_{}", mangle_type(inner)),
        Type::Map(k, v) => format!("map_{}_{}", mangle_type(k), mangle_type(v)),
        Type::Promise(inner) => format!("promise_{}", mangle_type(inner)),
        _ => "unknown".to_string(),
    }
}

fn unmangle_type(s: &str) -> Type {
    match s {
        "int" => Type::Int,
        "float" => Type::Float,
        "bool" => Type::Bool,
        "string" => Type::String,
        "void" => Type::Void,
        "ptr" => Type::Ptr,
        "Error" => Type::Error,
        other => Type::Named(other.to_string()),
    }
}

fn type_to_expr(ty: &Type, span: Span) -> TypeExpr {
    let kind = match ty {
        Type::Int => TypeKind::Int,
        Type::I32 => TypeKind::I32,
        Type::U8 => TypeKind::U8,
        Type::U32 => TypeKind::U32,
        Type::U64 => TypeKind::U64,
        Type::Float => TypeKind::Float,
        Type::F32 => TypeKind::F32,
        Type::Bool => TypeKind::Bool,
        Type::String => TypeKind::String,
        Type::Void => TypeKind::Void,
        Type::Ptr => TypeKind::Ptr,
        Type::Error => TypeKind::Error,
        Type::Named(n) => TypeKind::Named(n.clone()),
        Type::Nullable(inner) => TypeKind::Nullable(Box::new(type_to_expr(inner, span))),
        Type::Weak(inner) => TypeKind::Weak(Box::new(type_to_expr(inner, span))),
        Type::Array(inner) => TypeKind::Array(Box::new(type_to_expr(inner, span))),
        Type::Map(k, v) => TypeKind::Map(
            Box::new(type_to_expr(k, span)),
            Box::new(type_to_expr(v, span)),
        ),
        Type::Promise(inner) => TypeKind::Promise(Box::new(type_to_expr(inner, span))),
        Type::Tuple(elems) => {
            TypeKind::Tuple(elems.iter().map(|e| type_to_expr(e, span)).collect())
        }
        Type::Fn(params, ret) => TypeKind::Fn(
            params.iter().map(|p| type_to_expr(p, span)).collect(),
            Box::new(type_to_expr(ret, span)),
        ),
        _ => TypeKind::Named("unknown".to_string()),
    };
    TypeExpr { kind, span }
}
