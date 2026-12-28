use super::*;

impl TypeChecker {
    pub(super) fn check_block(&mut self, block: &Block) -> bool {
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
    pub(super) fn check_stmt(&mut self, stmt: &Stmt) -> bool {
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
                                    format!("cannot destructure non-tuple value of type `{other}`"),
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
                            && elem_types.get(1).is_some_and(
                                |t| matches!(t, Type::Nullable(inner) if **inner == Type::Error),
                            ) {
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
                        if let ExprKind::Ident(name) = &expr.kind
                            && self.view_params.contains(name)
                        {
                            self.error(
                                format!("cannot return non-escaping `view` parameter `{name}`"),
                                expr.span,
                            );
                        }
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
                    self.error(
                        "`continue` can only be used inside a loop".to_string(),
                        *span,
                    );
                }
                false
            }
            Stmt::Arena { body, .. } => {
                self.push_scope();
                let returns = self.check_block(body);
                self.pop_scope();
                returns
            }
            Stmt::Expr(expr) => {
                self.check_expr(expr);
                false
            }
        }
    }

    pub(super) fn push_scope(&mut self) {
        self.scopes.push(Scope {
            bindings: HashMap::new(),
        });
    }

    pub(super) fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    pub(super) fn define(&mut self, name: String, binding: Binding) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.bindings.insert(name, binding);
        }
    }

    pub(super) fn lookup(&self, name: &str) -> Option<&Binding> {
        for scope in self.scopes.iter().rev() {
            if let Some(b) = scope.bindings.get(name) {
                return Some(b);
            }
        }
        None
    }

    pub(super) fn lookup_mut(&mut self, name: &str) -> Option<&mut Binding> {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(b) = scope.bindings.get_mut(name) {
                return Some(b);
            }
        }
        None
    }

    pub(super) fn narrow_to_non_null(&mut self, var: &str) {
        if let Some(binding) = self.lookup_mut(var) {
            binding.narrowed_non_null = true;
        }
    }

    pub(super) fn narrow_to_null(&mut self, err_var: &str) {
        // When `err_var` is proven to be `null`, unlock any bindings guarded by it.
        for scope in self.scopes.iter_mut().rev() {
            for binding in scope.bindings.values_mut() {
                if binding.guarded_by_err.as_deref() == Some(err_var) {
                    binding.guarded_by_err = None;
                }
            }
        }
    }

    pub(super) fn is_assignable_or_iface(
        &mut self,
        actual: &Type,
        expected: &Type,
        span: Span,
    ) -> bool {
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

    pub(super) fn check_satisfies_interface(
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

    pub(super) fn validate_weak_type(&mut self, ty: &Type, span: Span) {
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

    pub(super) fn error(&mut self, message: String, span: Span) {
        self.errors.push(TypeError {
            message,
            span,
            item_index: self.current_item,
        });
    }
}
