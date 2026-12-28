use super::*;

impl TypeChecker {
    pub(super) fn check_expr_with_expected(
        &mut self,
        expr: &Expr,
        expected: Option<&Type>,
    ) -> Type {
        if let Some(exp) = expected {
            match (&expr.kind, exp) {
                (ExprKind::Int(n), Type::I32) if i32::try_from(*n).is_ok() => return Type::I32,
                (ExprKind::Int(n), Type::U8) if u8::try_from(*n).is_ok() => return Type::U8,
                (ExprKind::Int(n), Type::U32) if u32::try_from(*n).is_ok() => return Type::U32,
                (ExprKind::Int(n), Type::U64) if *n >= 0 => return Type::U64,
                (ExprKind::UInt(_), Type::U64) => return Type::U64,
                (ExprKind::Float(_), Type::F32) => return Type::F32,
                _ => {}
            }
        }
        if let (ExprKind::Tuple(elems), Some(Type::Array(elem_ty))) = (&expr.kind, expected) {
            for e in elems {
                let actual = self.check_expr_with_expected(e, Some(elem_ty));
                if !self.is_assignable_or_iface(&actual, elem_ty, e.span) {
                    self.error(
                        format!("array element mismatch: expected `{elem_ty}`, found `{actual}`"),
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
                        format!("map key type must be `string`, `int`, or `bool`, got `{key_ty}`"),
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
                let Some(variant) = union_info.variants.iter().find(|v| v.tag_value == tag_val)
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

    pub(super) fn check_expr(&mut self, expr: &Expr) -> Type {
        match &expr.kind {
            ExprKind::Int(_) => Type::Int,
            ExprKind::UInt(_) => Type::U64,
            ExprKind::Float(_) => Type::Float,
            ExprKind::Bool(_) => Type::Bool,
            ExprKind::String(_) => Type::String,
            ExprKind::Template(parts) => {
                for part in parts {
                    if let TemplatePart::Expr {
                        expr: inner,
                        format,
                    } = part
                    {
                        let inner_ty = self.check_expr(inner);
                        if !matches!(
                            inner_ty,
                            Type::Int
                                | Type::I32
                                | Type::U8
                                | Type::U32
                                | Type::U64
                                | Type::Float
                                | Type::F32
                                | Type::Bool
                                | Type::String
                                | Type::Unknown
                        ) {
                            self.error(
                                format!(
                                    "cannot interpolate value of type `{inner_ty}` into template string"
                                ),
                                inner.span,
                            );
                        } else if let Some(spec) = format {
                            match parse_format_spec(spec) {
                                Ok(FormatKind::FixedFloat { .. }) => {
                                    if !matches!(inner_ty, Type::Float | Type::F32 | Type::Unknown)
                                    {
                                        self.error(
                                            format!(
                                                "float format specifier `:{spec}` cannot be applied to `{inner_ty}`"
                                            ),
                                            inner.span,
                                        );
                                    }
                                }
                                Ok(_) => {
                                    if !matches!(
                                        inner_ty,
                                        Type::Int
                                            | Type::I32
                                            | Type::U8
                                            | Type::U32
                                            | Type::U64
                                            | Type::Unknown
                                    ) {
                                        self.error(
                                            format!(
                                                "integer format specifier `:{spec}` cannot be applied to `{inner_ty}`"
                                            ),
                                            inner.span,
                                        );
                                    }
                                }
                                Err(msg) => {
                                    self.error(msg, inner.span);
                                }
                            }
                        }
                    }
                }
                Type::String
            }
            ExprKind::Null => Type::Null,
            ExprKind::Ident(name) => {
                let Some(binding) = self.lookup(name).cloned() else {
                    let suggestion = closest_match(
                        name,
                        self.scopes
                            .iter()
                            .flat_map(|s| s.bindings.keys().map(String::as_str)),
                    );
                    let msg = match suggestion {
                        Some(hint) => {
                            format!("undefined variable `{name}`\nhelp: did you mean `{hint}`?")
                        }
                        None => format!("undefined variable `{name}`"),
                    };
                    self.error(msg, expr.span);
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
                let mut result_ty: Option<Type> = None;

                let unify_arm_ty = |checker: &mut TypeChecker,
                                    result_ty: &mut Option<Type>,
                                    arm_ty: Type,
                                    span: Span| {
                    if let Some(prev_ty) = result_ty {
                        if !is_assignable(&arm_ty, prev_ty) && !is_assignable(prev_ty, &arm_ty) {
                            checker.error(
                                format!(
                                    "switch arm type mismatch: expected `{prev_ty}`, found `{arm_ty}`"
                                ),
                                span,
                            );
                        }
                    } else {
                        *result_ty = Some(arm_ty);
                    }
                };

                match subj_ty {
                    Type::Named(union_name) => {
                        let Some(union_info) = self.unions.get(&union_name).cloned() else {
                            self.error(
                                format!("type `{union_name}` is not a discriminated union"),
                                subject.span,
                            );
                            return Type::Unknown;
                        };

                        let mut covered: HashSet<TagValue> = HashSet::new();
                        let mut has_default = false;

                        for arm in arms {
                            match &arm.pattern {
                                SwitchPattern::Variant {
                                    tag_field,
                                    tag_value,
                                    bindings,
                                } => {
                                    if tag_field != &union_info.tag_field {
                                        self.error(
                                            format!(
                                                "expected discriminant field `{}` in switch case on `{union_name}`, found `{tag_field}`",
                                                union_info.tag_field
                                            ),
                                            arm.span,
                                        );
                                        continue;
                                    }
                                    let Some(variant) = union_info
                                        .variants
                                        .iter()
                                        .find(|v| &v.tag_value == tag_value)
                                    else {
                                        self.error(
                                            format!(
                                                "unknown variant `{}: {}` for union `{union_name}`",
                                                tag_field,
                                                format_tag(tag_value)
                                            ),
                                            arm.span,
                                        );
                                        continue;
                                    };
                                    if !covered.insert(tag_value.clone()) {
                                        self.error(
                                            format!(
                                                "duplicate switch case `{}: {}` for union `{union_name}`",
                                                tag_field,
                                                format_tag(tag_value)
                                            ),
                                            arm.span,
                                        );
                                    }

                                    self.push_scope();
                                    for b_name in bindings {
                                        let Some((_, f_ty)) =
                                            variant.fields.iter().find(|(n, _)| n == b_name)
                                        else {
                                            self.error(
                                                format!(
                                                    "variant `{}: {}` of `{union_name}` has no field `{b_name}`",
                                                    tag_field,
                                                    format_tag(tag_value)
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
                                    unify_arm_ty(self, &mut result_ty, arm_ty, arm.body.span);
                                }
                                SwitchPattern::Default => {
                                    if has_default {
                                        self.error(
                                            "duplicate `default` arm in switch".to_string(),
                                            arm.span,
                                        );
                                        continue;
                                    }
                                    has_default = true;
                                    if covered.len() == union_info.variants.len() {
                                        self.error(
                                            format!(
                                                "unreachable `default` arm: all variants of `{union_name}` are already covered"
                                            ),
                                            arm.span,
                                        );
                                    }
                                    let arm_ty = self.check_expr(&arm.body);
                                    unify_arm_ty(self, &mut result_ty, arm_ty, arm.body.span);
                                }
                                _ => {
                                    self.error(
                                        format!(
                                            "expected variant pattern for union `{union_name}` in switch case"
                                        ),
                                        arm.span,
                                    );
                                }
                            }
                        }

                        if !has_default {
                            let missing: Vec<String> = union_info
                                .variants
                                .iter()
                                .filter(|v| !covered.contains(&v.tag_value))
                                .map(|v| {
                                    format!(
                                        "{{ {}: {} }}",
                                        union_info.tag_field,
                                        format_tag(&v.tag_value)
                                    )
                                })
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
                        }
                    }
                    Type::Int | Type::I32 | Type::U8 | Type::U32 | Type::U64 => {
                        let mut covered: HashSet<i64> = HashSet::new();
                        let mut has_default = false;
                        for arm in arms {
                            match &arm.pattern {
                                SwitchPattern::Int(v) => {
                                    if subj_ty == Type::U8 && !(0..=255).contains(v) {
                                        self.error(
                                            format!(
                                                "switch case `{v}` is out of range for `u8` (0..=255)"
                                            ),
                                            arm.span,
                                        );
                                    } else if subj_ty == Type::I32
                                        && !(i32::MIN as i64..=i32::MAX as i64).contains(v)
                                    {
                                        self.error(
                                            format!(
                                                "switch case `{v}` is out of range for `i32` ({}..={})",
                                                i32::MIN,
                                                i32::MAX
                                            ),
                                            arm.span,
                                        );
                                    }
                                    if !covered.insert(*v) {
                                        self.error(
                                            format!("duplicate switch case `{v}`"),
                                            arm.span,
                                        );
                                    }
                                    let arm_ty = self.check_expr(&arm.body);
                                    unify_arm_ty(self, &mut result_ty, arm_ty, arm.body.span);
                                }
                                SwitchPattern::Default => {
                                    if has_default {
                                        self.error(
                                            "duplicate `default` arm in switch".to_string(),
                                            arm.span,
                                        );
                                        continue;
                                    }
                                    has_default = true;
                                    let arm_ty = self.check_expr(&arm.body);
                                    unify_arm_ty(self, &mut result_ty, arm_ty, arm.body.span);
                                }
                                _ => {
                                    self.error(
                                        format!(
                                            "expected integer literal pattern for switch on `{subj_ty}`"
                                        ),
                                        arm.span,
                                    );
                                }
                            }
                        }
                        if !has_default {
                            self.error(
                                format!(
                                    "non-exhaustive switch on `{subj_ty}`: add a `default => ...` arm"
                                ),
                                expr.span,
                            );
                        }
                    }
                    Type::String => {
                        let mut covered: HashSet<String> = HashSet::new();
                        let mut has_default = false;
                        for arm in arms {
                            match &arm.pattern {
                                SwitchPattern::String(s) => {
                                    if !covered.insert(s.clone()) {
                                        self.error(
                                            format!("duplicate switch case `\"{s}\"`"),
                                            arm.span,
                                        );
                                    }
                                    let arm_ty = self.check_expr(&arm.body);
                                    unify_arm_ty(self, &mut result_ty, arm_ty, arm.body.span);
                                }
                                SwitchPattern::Default => {
                                    if has_default {
                                        self.error(
                                            "duplicate `default` arm in switch".to_string(),
                                            arm.span,
                                        );
                                        continue;
                                    }
                                    has_default = true;
                                    let arm_ty = self.check_expr(&arm.body);
                                    unify_arm_ty(self, &mut result_ty, arm_ty, arm.body.span);
                                }
                                _ => {
                                    self.error(
                                        "expected string literal pattern for switch on `string`"
                                            .to_string(),
                                        arm.span,
                                    );
                                }
                            }
                        }
                        if !has_default {
                            self.error(
                                "non-exhaustive switch on `string`: add a `default => ...` arm"
                                    .to_string(),
                                expr.span,
                            );
                        }
                    }
                    Type::Bool => {
                        let mut has_true = false;
                        let mut has_false = false;
                        let mut has_default = false;
                        for arm in arms {
                            match &arm.pattern {
                                SwitchPattern::Bool(true) => {
                                    if has_true {
                                        self.error(
                                            "duplicate switch case `true`".to_string(),
                                            arm.span,
                                        );
                                    }
                                    has_true = true;
                                    let arm_ty = self.check_expr(&arm.body);
                                    unify_arm_ty(self, &mut result_ty, arm_ty, arm.body.span);
                                }
                                SwitchPattern::Bool(false) => {
                                    if has_false {
                                        self.error(
                                            "duplicate switch case `false`".to_string(),
                                            arm.span,
                                        );
                                    }
                                    has_false = true;
                                    let arm_ty = self.check_expr(&arm.body);
                                    unify_arm_ty(self, &mut result_ty, arm_ty, arm.body.span);
                                }
                                SwitchPattern::Default => {
                                    if has_default {
                                        self.error(
                                            "duplicate `default` arm in switch".to_string(),
                                            arm.span,
                                        );
                                        continue;
                                    }
                                    has_default = true;
                                    if has_true && has_false {
                                        self.error(
                                            "unreachable `default` arm: both `true` and `false` are already covered"
                                                .to_string(),
                                            arm.span,
                                        );
                                    }
                                    let arm_ty = self.check_expr(&arm.body);
                                    unify_arm_ty(self, &mut result_ty, arm_ty, arm.body.span);
                                }
                                _ => {
                                    self.error(
                                        "expected boolean literal pattern (`true` or `false`) for switch on `bool`"
                                            .to_string(),
                                        arm.span,
                                    );
                                }
                            }
                        }
                        if !(has_default || (has_true && has_false)) {
                            self.error(
                                "non-exhaustive switch on `bool`: cover both `true` and `false` or add `default`"
                                    .to_string(),
                                expr.span,
                            );
                        }
                    }
                    Type::Unknown => return Type::Unknown,
                    other => {
                        self.error(
                            format!(
                                "`switch` requires a discriminated union, `int`, `i32`, `u8`, `string`, or `bool`, found `{other}`"
                            ),
                            subject.span,
                        );
                        return Type::Unknown;
                    }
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
                    UnaryOp::BitNot => {
                        if matches!(
                            ty,
                            Type::Int
                                | Type::I32
                                | Type::U8
                                | Type::U32
                                | Type::U64
                                | Type::Unknown
                        ) {
                            ty
                        } else {
                            self.error(
                                format!("bitwise `~` requires an integer operand, found `{ty}`"),
                                expr.span,
                            );
                            Type::Unknown
                        }
                    }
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
                    BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor => {
                        if lt == rt
                            && matches!(
                                lt,
                                Type::Int | Type::I32 | Type::U8 | Type::U32 | Type::U64
                            )
                        {
                            lt
                        } else {
                            self.error(
                                format!(
                                    "bitwise `{op:?}` requires identical integer operands (no implicit coercion), found `{lt}` and `{rt}`"
                                ),
                                expr.span,
                            );
                            Type::Unknown
                        }
                    }
                    BinaryOp::Shl | BinaryOp::Shr => {
                        let lhs_ok =
                            matches!(lt, Type::Int | Type::I32 | Type::U8 | Type::U32 | Type::U64);
                        let rhs_ok =
                            matches!(rt, Type::Int | Type::I32 | Type::U8 | Type::U32 | Type::U64);
                        if lhs_ok && rhs_ok {
                            lt
                        } else {
                            self.error(
                                format!(
                                    "shift `{op:?}` requires integer operands, found `{lt}` and `{rt}`"
                                ),
                                expr.span,
                            );
                            Type::Unknown
                        }
                    }
                    BinaryOp::Add
                    | BinaryOp::Sub
                    | BinaryOp::Mul
                    | BinaryOp::Div
                    | BinaryOp::Mod => {
                        if *op == BinaryOp::Add && lt == Type::String && rt == Type::String {
                            return Type::String;
                        }
                        if lt == rt
                            && matches!(
                                lt,
                                Type::Int
                                    | Type::I32
                                    | Type::U8
                                    | Type::U32
                                    | Type::U64
                                    | Type::Float
                                    | Type::F32
                            )
                        {
                            lt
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
                        if lt == rt
                            && matches!(
                                lt,
                                Type::Int
                                    | Type::I32
                                    | Type::U8
                                    | Type::U32
                                    | Type::U64
                                    | Type::Float
                                    | Type::F32
                            )
                        {
                            Type::Bool
                        } else {
                            self.error(
                                format!("cannot compare `{lt}` and `{rt}` with `{op:?}`"),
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
            ExprKind::JsonDecode { target_type, arg } => {
                if self.imported_std_origins.get("decode").map(String::as_str) != Some("std/json")
                    && !self.std_namespaces.values().any(|m| m == "std/json")
                {
                    self.error(
                        "`decode<T>` must be imported from `\"std/json\"`".to_string(),
                        expr.span,
                    );
                }
                let arg_ty = self.check_expr(arg);
                if arg_ty != Type::Unknown && arg_ty != Type::String {
                    self.error(
                        format!("`decode<T>` expects `string`, found `{arg_ty}`"),
                        arg.span,
                    );
                }
                let target_ty = resolve_type(target_type);
                Type::Tuple(vec![target_ty, Type::Nullable(Box::new(Type::Error))])
            }
            ExprKind::Call { callee, args } => {
                // Namespace stdlib call: `ns.fn(args...)`
                if let ExprKind::Member { object, property } = &callee.kind
                    && let ExprKind::Ident(ns) = &object.kind
                    && let Some(mod_path) = self.std_namespaces.get(ns).cloned()
                {
                    if mod_path == "std/json" && property == "encode" {
                        if args.len() != 1 {
                            self.error(
                                format!(
                                    "`{ns}.{property}` expects 1 argument, found {}",
                                    args.len()
                                ),
                                expr.span,
                            );
                        } else {
                            let _ = self.check_expr(&args[0]);
                        }
                        return Type::String;
                    }
                    if mod_path == "std/math"
                        && matches!(property.as_str(), "abs" | "min" | "max" | "clamp")
                    {
                        let expected_arity = match property.as_str() {
                            "abs" => 1,
                            "min" | "max" => 2,
                            "clamp" => 3,
                            _ => 1,
                        };
                        if args.len() != expected_arity {
                            self.error(
                                format!(
                                    "function `{ns}.{property}` expects {expected_arity} argument(s), found {}",
                                    args.len()
                                ),
                                expr.span,
                            );
                            return Type::Unknown;
                        }
                        let t0 = self.check_expr(&args[0]);
                        let is_num = matches!(
                            t0,
                            Type::Int
                                | Type::Float
                                | Type::I32
                                | Type::U8
                                | Type::U32
                                | Type::U64
                                | Type::F32
                        );
                        if !is_num && t0 != Type::Unknown {
                            self.error(
                                format!(
                                    "`{ns}.{property}` expects a numeric type (`int`, `float`, `i32`, `u8`, `f32`), found `{t0}`"
                                ),
                                args[0].span,
                            );
                            return Type::Unknown;
                        }
                        for arg in &args[1..] {
                            let ti = self.check_expr(arg);
                            if ti != t0 && ti != Type::Unknown && t0 != Type::Unknown {
                                self.error(
                                    format!(
                                        "`{ns}.{property}` requires identical argument types (no implicit coercion): expected `{t0}`, found `{ti}`"
                                    ),
                                    arg.span,
                                );
                            }
                        }
                        return t0;
                    }
                    let Some(module) = crate::stdlib::resolve_std_module(&mod_path) else {
                        return Type::Unknown;
                    };
                    let Some((_, sig)) = module
                        .functions
                        .iter()
                        .find(|(n, _)| *n == property.as_str())
                        .cloned()
                    else {
                        self.error(
                            format!("module `{mod_path}` does not export `{property}`"),
                            callee.span,
                        );
                        return Type::Unknown;
                    };
                    if args.len() != sig.params.len() {
                        self.error(
                            format!(
                                "function `{ns}.{property}` expects {} argument(s), found {}",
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
                                    "argument type mismatch in call to `{ns}.{property}`: expected `{expected}`, found `{actual}`"
                                ),
                                arg.span,
                            );
                        }
                    }
                    return sig.return_type;
                }
                // Direct JSON encoding: `encode(value)` accepts primitives, structs, arrays, maps, optionals
                if let ExprKind::Ident(name) = &callee.kind
                    && name == "encode"
                    && self.imported_std_origins.get("encode").map(String::as_str)
                        == Some("std/json")
                {
                    if args.len() != 1 {
                        self.error(
                            format!("`encode` expects 1 argument, found {}", args.len()),
                            expr.span,
                        );
                    } else {
                        let _ = self.check_expr(&args[0]);
                    }
                    return Type::String;
                }
                // Exact-match same-type overloads for named `std/math` imports (`abs`, `min`, `max`, `clamp`)
                if let ExprKind::Ident(name) = &callee.kind
                    && matches!(name.as_str(), "abs" | "min" | "max" | "clamp")
                    && self.imported_std_origins.get(name).map(String::as_str) == Some("std/math")
                {
                    let expected_arity = match name.as_str() {
                        "abs" => 1,
                        "min" | "max" => 2,
                        "clamp" => 3,
                        _ => 1,
                    };
                    if args.len() != expected_arity {
                        self.error(
                            format!(
                                "function `{name}` expects {expected_arity} argument(s), found {}",
                                args.len()
                            ),
                            expr.span,
                        );
                        return Type::Unknown;
                    }
                    let t0 = self.check_expr(&args[0]);
                    let is_num = matches!(
                        t0,
                        Type::Int
                            | Type::Float
                            | Type::I32
                            | Type::U8
                            | Type::U32
                            | Type::U64
                            | Type::F32
                    );
                    if !is_num && t0 != Type::Unknown {
                        self.error(
                            format!(
                                "`{name}` expects a numeric type (`int`, `float`, `i32`, `u8`, `f32`), found `{t0}`"
                            ),
                            args[0].span,
                        );
                        return Type::Unknown;
                    }
                    for arg in &args[1..] {
                        let ti = self.check_expr(arg);
                        if ti != t0 && ti != Type::Unknown && t0 != Type::Unknown {
                            self.error(
                                format!(
                                    "`{name}` requires identical argument types (no implicit coercion): expected `{t0}`, found `{ti}`"
                                ),
                                arg.span,
                            );
                        }
                    }
                    return t0;
                }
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
                                | "charCount"
                                | "chars"
                                | "codePointAt"
                                | "slice"
                                | "indexOf"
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
                            "charCount" => {
                                if !args.is_empty() {
                                    self.error(
                                        format!(
                                            "string `charCount` expects 0 arguments, found {}",
                                            args.len()
                                        ),
                                        expr.span,
                                    );
                                }
                                return Type::Int;
                            }
                            "chars" => {
                                if !args.is_empty() {
                                    self.error(
                                        format!(
                                            "string `chars` expects 0 arguments, found {}",
                                            args.len()
                                        ),
                                        expr.span,
                                    );
                                }
                                return Type::Array(Box::new(Type::String));
                            }
                            "codePointAt" => {
                                if args.len() != 1 {
                                    self.error(
                                        format!(
                                            "string `codePointAt` expects 1 argument, found {}",
                                            args.len()
                                        ),
                                        expr.span,
                                    );
                                } else {
                                    let actual =
                                        self.check_expr_with_expected(&args[0], Some(&Type::Int));
                                    if !is_assignable(&actual, &Type::Int) {
                                        self.error(
                                            format!(
                                                "string `codePointAt` argument must be `int`, found `{actual}`"
                                            ),
                                            args[0].span,
                                        );
                                    }
                                }
                                return Type::Nullable(Box::new(Type::Int));
                            }
                            "slice" => {
                                if args.len() != 2 {
                                    self.error(
                                        format!(
                                            "string `slice` expects 2 arguments, found {}",
                                            args.len()
                                        ),
                                        expr.span,
                                    );
                                } else {
                                    for arg in args {
                                        let actual =
                                            self.check_expr_with_expected(arg, Some(&Type::Int));
                                        if !is_assignable(&actual, &Type::Int) {
                                            self.error(
                                                format!(
                                                    "string `slice` argument must be `int`, found `{actual}`"
                                                ),
                                                arg.span,
                                            );
                                        }
                                    }
                                }
                                return Type::String;
                            }
                            "includes" | "startsWith" | "endsWith" | "split" | "indexOf" => {
                                if args.len() != 1 {
                                    self.error(
                                        format!(
                                            "string `{property}` expects 1 argument, found {}",
                                            args.len()
                                        ),
                                        expr.span,
                                    );
                                } else {
                                    let actual = self
                                        .check_expr_with_expected(&args[0], Some(&Type::String));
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
                                    "indexOf" => Type::Int,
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
                                        let actual =
                                            self.check_expr_with_expected(arg, Some(&Type::String));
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
                                let actual = self.check_expr_with_expected(&args[0], Some(elem_ty));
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
                                        format!(
                                            "array `join` expects 1 argument, found {}",
                                            args.len()
                                        ),
                                        expr.span,
                                    );
                                } else {
                                    let actual = self
                                        .check_expr_with_expected(&args[0], Some(&Type::String));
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
                    let Some(sig) = self
                        .methods
                        .get(&(recv_key.clone(), property.clone()))
                        .cloned()
                    else {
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

                if let ExprKind::Ident(fn_name) = &callee.kind
                    && let Some(binding) = self.lookup(fn_name).cloned()
                    && let Type::Fn(param_tys, ret_ty) = binding.ty
                {
                    if args.len() != param_tys.len() {
                        self.error(
                            format!(
                                "closure `{fn_name}` expects {} argument(s), found {}",
                                param_tys.len(),
                                args.len()
                            ),
                            expr.span,
                        );
                        return *ret_ty;
                    }
                    for (arg, expected) in args.iter().zip(param_tys.iter()) {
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
                    return *ret_ty;
                }
                let ExprKind::Ident(fn_name) = &callee.kind else {
                    self.error(
                        "only direct function calls are supported in v0.1".into(),
                        callee.span,
                    );
                    return Type::Unknown;
                };
                if matches!(
                    fn_name.as_str(),
                    "toInt"
                        | "toI32"
                        | "toU8"
                        | "toU32"
                        | "toU64"
                        | "toFloat"
                        | "toF32"
                        | "toString"
                        | "toBool"
                ) {
                    return self.check_conversion_builtin(fn_name, args, expr.span);
                }
                if fn_name == "assert" {
                    if args.is_empty() || args.len() > 2 {
                        self.error(
                            format!("`assert` expects 1 or 2 arguments, found {}", args.len()),
                            expr.span,
                        );
                        return Type::Void;
                    }
                    let cond_ty = self.check_expr(&args[0]);
                    if cond_ty != Type::Bool && cond_ty != Type::Unknown {
                        self.error(
                            format!("`assert` condition must be `bool`, found `{cond_ty}`"),
                            args[0].span,
                        );
                    }
                    if args.len() == 2 {
                        let msg_ty = self.check_expr(&args[1]);
                        if msg_ty != Type::String && msg_ty != Type::Unknown {
                            self.error(
                                format!("`assert` message must be `string`, found `{msg_ty}`"),
                                args[1].span,
                            );
                        }
                    }
                    return Type::Void;
                }
                if fn_name == "assertEq" {
                    if args.len() != 2 {
                        self.error(
                            format!("`assertEq` expects 2 arguments, found {}", args.len()),
                            expr.span,
                        );
                        return Type::Void;
                    }
                    let lt = self.check_expr(&args[0]);
                    let rt = self.check_expr(&args[1]);
                    if lt != Type::Unknown && rt != Type::Unknown {
                        if !matches!(lt, Type::Int | Type::Float | Type::Bool | Type::String) {
                            self.error(
                                format!(
                                    "`assertEq` supports `int`, `float`, `bool`, or `string`, found `{lt}`"
                                ),
                                args[0].span,
                            );
                        } else if lt != rt {
                            self.error(
                                format!(
                                    "`assertEq` operands must have the same type: found `{lt}` and `{rt}`"
                                ),
                                expr.span,
                            );
                        }
                    }
                    return Type::Void;
                }
                let Some(sig) = self.functions.get(fn_name).cloned() else {
                    let std_mods = crate::stdlib::find_std_modules_for_symbol(fn_name);
                    if std_mods.len() == 1 {
                        let std_mod = std_mods[0];
                        self.error(
                            format!(
                                "undefined function `{fn_name}`\nhelp: import it with `import {{ {fn_name} }} from \"{std_mod}\"`"
                            ),
                            callee.span,
                        );
                        return Type::Unknown;
                    } else if std_mods.len() > 1 {
                        let list = std_mods.join(", ");
                        self.error(
                            format!(
                                "undefined function `{fn_name}` (available in multiple stdlib modules: {list})\nhelp: use a namespace import such as `import * as ns from \"<module>\"`"
                            ),
                            callee.span,
                        );
                        return Type::Unknown;
                    }
                    let builtins = [
                        "toInt", "toI32", "toU8", "toU32", "toU64", "toFloat", "toF32", "toString",
                        "toBool", "assert", "assertEq",
                    ];
                    let suggestion = closest_match(
                        fn_name,
                        self.functions.keys().map(String::as_str).chain(builtins),
                    );
                    let msg = match suggestion {
                        Some(hint) => {
                            format!("undefined function `{fn_name}`\nhelp: did you mean `{hint}`?")
                        }
                        None => format!("undefined function `{fn_name}`"),
                    };
                    self.error(msg, callee.span);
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
                            if let Some((_, field_ty)) =
                                iface.fields.iter().find(|(n, _)| n == prop)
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
                        self.error(format!("type `{other}` has no member `{prop}`"), expr.span);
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
            ExprKind::Await { expr: inner } => {
                if !self.in_async {
                    self.error(
                        "`await` can only be used inside an `async function`".to_string(),
                        expr.span,
                    );
                }
                let inner_ty = self.check_expr(inner);
                match inner_ty {
                    Type::Promise(val_ty) => *val_ty,
                    Type::Unknown => Type::Unknown,
                    other => {
                        self.error(
                            format!("`await` expects a `Promise<T>`, found `{other}`"),
                            inner.span,
                        );
                        Type::Unknown
                    }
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
                            format!(
                                "`?` can only be applied to `[T, Error?]` or `T?`, found `{other}`"
                            ),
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
            ExprKind::Closure {
                params,
                return_type,
                body,
            } => {
                let param_types: Vec<Type> = params.iter().map(|p| resolve_type(&p.ty)).collect();
                let saved_ret = self.current_return.clone();
                let expected_ret = return_type.as_ref().map(resolve_type);
                self.current_return = expected_ret.clone().unwrap_or(Type::Unknown);
                self.push_scope();
                for (p, pty) in params.iter().zip(param_types.iter()) {
                    self.define(
                        p.name.clone(),
                        Binding {
                            ty: pty.clone(),
                            mutable: false,
                            guarded_by_err: None,
                            narrowed_non_null: false,
                        },
                    );
                }
                let mut inferred_ret = Type::Void;
                for stmt in &body.stmts {
                    if let Stmt::Return {
                        value: Some(val), ..
                    } = stmt
                    {
                        inferred_ret = self.check_expr_with_expected(val, expected_ret.as_ref());
                        break;
                    }
                }
                self.check_block(body);
                self.pop_scope();
                self.current_return = saved_ret;
                let final_ret = expected_ret.unwrap_or(inferred_ret);
                Type::Fn(param_types, Box::new(final_ret))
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

    pub(super) fn check_conversion_builtin(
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
            (
                "toInt",
                Type::Int
                | Type::I32
                | Type::U8
                | Type::U32
                | Type::U64
                | Type::Float
                | Type::F32
                | Type::Bool,
            ) => Type::Int,
            (
                "toI32",
                Type::Int
                | Type::I32
                | Type::U8
                | Type::U32
                | Type::U64
                | Type::Float
                | Type::F32
                | Type::Bool,
            ) => Type::I32,
            (
                "toU8",
                Type::Int
                | Type::I32
                | Type::U8
                | Type::U32
                | Type::U64
                | Type::Float
                | Type::F32
                | Type::Bool,
            ) => Type::U8,
            (
                "toU32",
                Type::Int
                | Type::I32
                | Type::U8
                | Type::U32
                | Type::U64
                | Type::Float
                | Type::F32
                | Type::Bool,
            ) => Type::U32,
            (
                "toU64",
                Type::Int
                | Type::I32
                | Type::U8
                | Type::U32
                | Type::U64
                | Type::Float
                | Type::F32
                | Type::Bool,
            ) => Type::U64,
            ("toFloat", Type::String) => Type::Nullable(Box::new(Type::Float)),
            (
                "toFloat",
                Type::Int
                | Type::I32
                | Type::U8
                | Type::U32
                | Type::U64
                | Type::Float
                | Type::F32
                | Type::Bool,
            ) => Type::Float,
            (
                "toF32",
                Type::Int
                | Type::I32
                | Type::U8
                | Type::U32
                | Type::U64
                | Type::Float
                | Type::F32
                | Type::Bool,
            ) => Type::F32,
            (
                "toString",
                Type::Int
                | Type::I32
                | Type::U8
                | Type::U32
                | Type::U64
                | Type::Float
                | Type::F32
                | Type::Bool
                | Type::String,
            ) => Type::String,
            (
                "toBool",
                Type::Int
                | Type::I32
                | Type::U8
                | Type::U32
                | Type::U64
                | Type::Float
                | Type::F32
                | Type::Bool
                | Type::String,
            ) => Type::Bool,
            _ => {
                self.error(
                    format!("`{name}` does not support argument of type `{arg_ty}`"),
                    args[0].span,
                );
                Type::Unknown
            }
        }
    }
}
