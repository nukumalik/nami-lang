use super::*;

impl CGenerator {
    pub(super) fn emit_template_with_temps(
        &mut self,
        parts: &[TemplatePart],
    ) -> Result<(String, Vec<String>), CodegenError> {
        let mut temps = Vec::new();
        let has_expr = parts.iter().any(|p| matches!(p, TemplatePart::Expr(_)));
        let all_fast = has_expr
            && parts.iter().all(|p| match p {
                TemplatePart::Literal(_) => true,
                TemplatePart::Expr(e) => {
                    matches!(self.infer_expr(e), Type::String | Type::Int | Type::Bool)
                }
            });
        if all_fast {
            // Fast single-allocation template interpolation (zero `vsnprintf` overhead).
            let mut segs: Vec<(String, String)> = Vec::with_capacity(parts.len());
            for part in parts {
                match part {
                    TemplatePart::Literal(lit) => {
                        if !lit.is_empty() {
                            let esc = escape_c_string(lit);
                            segs.push((esc, format!("(size_t){}", lit.len())));
                        }
                    }
                    TemplatePart::Expr(inner) => {
                        let ty = self.infer_expr(inner);
                        let expr_c = self.emit_expr(inner)?;
                        match ty {
                            Type::String => {
                                let ptr_expr = if is_borrowed_expr(inner)
                                    || matches!(inner.kind, ExprKind::String(_))
                                {
                                    format!("({expr_c}).ptr")
                                } else {
                                    let tmp = self.next_tmp("tstr");
                                    self.write_indent();
                                    writeln!(self.out, "const nami_str_t {tmp} = {expr_c};")
                                        .unwrap();
                                    temps.push(tmp.clone());
                                    format!("{tmp}.ptr")
                                };
                                let lp = self.next_tmp("tp");
                                let ll = self.next_tmp("tl");
                                self.write_indent();
                                writeln!(self.out, "const char* {lp} = {ptr_expr};").unwrap();
                                self.write_indent();
                                writeln!(self.out, "const size_t {ll} = strlen({lp});").unwrap();
                                segs.push((lp, ll));
                            }
                            Type::Int => {
                                let ibuf = self.next_tmp("tib");
                                let ip = self.next_tmp("tip");
                                let il = self.next_tmp("til");
                                let iv = self.next_tmp("tiv");
                                self.write_indent();
                                writeln!(self.out, "char {ibuf}[24];").unwrap();
                                self.write_indent();
                                writeln!(self.out, "const int64_t {iv} = {expr_c};").unwrap();
                                self.write_indent();
                                writeln!(
                                    self.out,
                                    "uint64_t {iv}_u = ({iv} < 0) ? ((uint64_t)(-({iv} + 1)) + UINT64_C(1)) : (uint64_t){iv};"
                                )
                                .unwrap();
                                self.write_indent();
                                writeln!(
                                    self.out,
                                    "char* {ip} = {ibuf} + sizeof({ibuf}); do {{ *--{ip} = (char)('0' + ({iv}_u % 10)); {iv}_u /= 10; }} while ({iv}_u != 0); if ({iv} < 0) *--{ip} = '-';"
                                )
                                .unwrap();
                                self.write_indent();
                                writeln!(
                                    self.out,
                                    "const size_t {il} = (size_t)(({ibuf} + sizeof({ibuf})) - {ip});"
                                )
                                .unwrap();
                                segs.push((ip, il));
                            }
                            Type::Bool => {
                                let bp = self.next_tmp("tbp");
                                let bl = self.next_tmp("tbl");
                                self.write_indent();
                                writeln!(
                                    self.out,
                                    "const char* {bp} = ({expr_c}) ? \"true\" : \"false\";"
                                )
                                .unwrap();
                                self.write_indent();
                                writeln!(self.out, "const size_t {bl} = ({bp}[0] == 't') ? 4 : 5;")
                                    .unwrap();
                                segs.push((bp, bl));
                            }
                            _ => unreachable!(),
                        }
                    }
                }
            }
            let total_expr = segs
                .iter()
                .map(|(_, l)| l.as_str())
                .collect::<Vec<_>>()
                .join(" + ");
            let res_var = self.next_tmp("tpl");
            let buf_var = self.next_tmp("tbuf");
            let cur_var = self.next_tmp("tcur");
            self.write_indent();
            writeln!(self.out, "char* {buf_var} = NULL;").unwrap();
            self.write_indent();
            writeln!(
                self.out,
                "const nami_str_t {res_var} = nami_str_alloc({total_expr} + 1, &{buf_var});"
            )
            .unwrap();
            self.write_indent();
            writeln!(self.out, "if ({buf_var}) {{").unwrap();
            self.indent += 1;
            self.write_indent();
            writeln!(self.out, "char* {cur_var} = {buf_var};").unwrap();
            for (ptr, len) in &segs {
                self.write_indent();
                writeln!(
                    self.out,
                    "memcpy({cur_var}, {ptr}, {len}); {cur_var} += {len};"
                )
                .unwrap();
            }
            self.write_indent();
            writeln!(self.out, "*{cur_var} = '\\0';").unwrap();
            self.indent -= 1;
            self.write_indent();
            writeln!(self.out, "}}").unwrap();
            return Ok((res_var, temps));
        }

        let mut fmt_buf = String::new();
        let mut args = Vec::new();
        for part in parts {
            match part {
                TemplatePart::Literal(lit) => {
                    for ch in lit.chars() {
                        match ch {
                            '%' => fmt_buf.push_str("%%"),
                            '"' => fmt_buf.push_str("\\\""),
                            '\\' => fmt_buf.push_str("\\\\"),
                            '\n' => fmt_buf.push_str("\\n"),
                            '\t' => fmt_buf.push_str("\\t"),
                            '\r' => fmt_buf.push_str("\\r"),
                            other => fmt_buf.push(other),
                        }
                    }
                }
                TemplatePart::Expr(inner) => {
                    let ty = self.infer_expr(inner);
                    let expr_c = self.emit_expr(inner)?;
                    match ty {
                        Type::Int => {
                            fmt_buf.push_str("%\" PRId64 \"");
                            args.push(expr_c);
                        }
                        Type::Float => {
                            fmt_buf.push_str("%g");
                            args.push(expr_c);
                        }
                        Type::Bool => {
                            fmt_buf.push_str("%s");
                            args.push(format!("({expr_c}) ? \"true\" : \"false\""));
                        }
                        Type::String => {
                            fmt_buf.push_str("%s");
                            if is_borrowed_expr(inner) || matches!(inner.kind, ExprKind::String(_))
                            {
                                args.push(format!("({expr_c}).ptr"));
                            } else {
                                let tmp = self.next_tmp("tstr");
                                self.write_indent();
                                writeln!(self.out, "const nami_str_t {tmp} = {expr_c};").unwrap();
                                args.push(format!("{tmp}.ptr"));
                                temps.push(tmp);
                            }
                        }
                        other => {
                            return Err(CodegenError {
                                message: format!(
                                    "template interpolation codegen does not support type `{other}`"
                                ),
                            });
                        }
                    }
                }
            }
        }
        let expr_c = if args.is_empty() {
            format!("nami_str_lit(\"{fmt_buf}\")")
        } else {
            format!("nami_format(\"{fmt_buf}\", {})", args.join(", "))
        };
        Ok((expr_c, temps))
    }

    pub(super) fn emit_println(&mut self, arg: &Expr) -> Result<(), CodegenError> {
        let ty = self.infer_expr(arg);
        if let ExprKind::Template(parts) = &arg.kind {
            let (fmt_c, temps) = self.emit_template_with_temps(parts)?;
            let tmp = self.next_tmp("pstr");
            self.write_indent();
            writeln!(self.out, "const nami_str_t {tmp} = {fmt_c};").unwrap();
            self.write_indent();
            writeln!(self.out, "printf(\"%s\\n\", {tmp}.ptr);").unwrap();
            self.write_indent();
            writeln!(self.out, "nami_str_release({tmp});").unwrap();
            for t in temps.into_iter().rev() {
                self.write_indent();
                writeln!(self.out, "nami_str_release({t});").unwrap();
            }
            return Ok(());
        }
        let arg_c = self.emit_expr(arg)?;
        self.write_indent();
        match ty {
            Type::Int => writeln!(self.out, "printf(\"%\" PRId64 \"\\n\", {arg_c});").unwrap(),
            Type::Float => writeln!(self.out, "printf(\"%g\\n\", {arg_c});").unwrap(),
            Type::Bool => writeln!(
                self.out,
                "printf(\"%s\\n\", ({arg_c}) ? \"true\" : \"false\");"
            )
            .unwrap(),
            Type::String => {
                if is_borrowed_expr(arg) || matches!(arg.kind, ExprKind::String(_)) {
                    writeln!(self.out, "printf(\"%s\\n\", ({arg_c}).ptr);").unwrap();
                } else {
                    let tmp = self.next_tmp("pstr");
                    writeln!(self.out, "const nami_str_t {tmp} = {arg_c};").unwrap();
                    self.write_indent();
                    writeln!(self.out, "printf(\"%s\\n\", {tmp}.ptr);").unwrap();
                    self.write_indent();
                    writeln!(self.out, "nami_str_release({tmp});").unwrap();
                }
            }
            other => {
                return Err(CodegenError {
                    message: format!("println codegen does not support type `{other}` yet"),
                });
            }
        }
        Ok(())
    }

    pub(super) fn emit_expr_as(
        &mut self,
        expr: &Expr,
        expected: Option<&Type>,
    ) -> Result<String, CodegenError> {
        if let Some(exp) = expected {
            if let Type::Named(iface_name) = exp
                && self.interfaces.contains_key(iface_name)
            {
                let actual = self.infer_expr(expr);
                if let Type::Named(concrete) = actual
                    && concrete != *iface_name
                {
                    self.ensure_iface_vtable(&concrete, iface_name)?;
                    let obj_c = self.emit_expr(expr)?;
                    return Ok(format!(
                        "({iface_name}){{ .data = &{obj_c}, .vtable = &__{concrete}_as_{iface_name}_vtable }}"
                    ));
                }
            }
            match exp {
                Type::Weak(_) => {
                    let weak_ty = c_type_name(exp)?;
                    if matches!(expr.kind, ExprKind::Null) {
                        return Ok(format!("({weak_ty}){{ .ptr = NULL }}"));
                    }
                    let actual = self.infer_expr(expr);
                    let raw_c = self.emit_expr(expr)?;
                    return match actual {
                        Type::Weak(_) => {
                            if is_borrowed_expr(expr) {
                                Ok(format!("{weak_ty}_retain({raw_c})"))
                            } else {
                                Ok(raw_c)
                            }
                        }
                        Type::Nullable(_) => {
                            let tmp = self.next_tmp("wopt");
                            let opt_c = c_type_name(&actual)?;
                            self.write_indent();
                            writeln!(self.out, "const {opt_c} {tmp} = {raw_c};").unwrap();
                            Ok(format!(
                                "({tmp}.has_value ? {weak_ty}_from_strong({tmp}.value) : ({weak_ty}){{ .ptr = NULL }})"
                            ))
                        }
                        _ => Ok(format!("{weak_ty}_from_strong({raw_c})")),
                    };
                }
                Type::Nullable(inner) => {
                    let opt_ty = c_type_name(exp)?;
                    if matches!(expr.kind, ExprKind::Null) {
                        return Ok(format!("({opt_ty}){{ .has_value = false }}"));
                    }
                    let actual = self.infer_expr(expr);
                    if let Type::Weak(_) = actual {
                        let weak_ty = c_type_name(&actual)?;
                        let raw_c = self.emit_expr(expr)?;
                        return Ok(format!("{weak_ty}_load({raw_c})"));
                    }
                    if !matches!(actual, Type::Nullable(_)) {
                        let raw_inner_c = self.emit_expr_as(expr, Some(inner))?;
                        let inner_c = if self.type_has_heap(inner) && is_borrowed_expr(expr) {
                            self.retain_expr_for_type(inner, &raw_inner_c)?
                        } else {
                            raw_inner_c
                        };
                        return Ok(format!(
                            "({opt_ty}){{ .has_value = true, .value = {inner_c} }}"
                        ));
                    }
                }
                Type::Map(_, _) => {
                    if let ExprKind::ObjectLit(entries) = &expr.kind
                        && entries.is_empty()
                    {
                        let map_c = c_type_name(exp)?;
                        return Ok(format!(
                            "({map_c}){{ .entries = NULL, .length = INT64_C(0), .cap = INT64_C(0) }}"
                        ));
                    }
                }
                Type::Array(elem_ty) => {
                    if let ExprKind::Tuple(elems) = &expr.kind {
                        let arr_c = c_type_name(exp)?;
                        let elem_c = c_type_name(elem_ty)?;
                        if elems.is_empty() {
                            return Ok(format!(
                                "({arr_c}){{ .data = NULL, .length = INT64_C(0), .cap = INT64_C(0), .heap = false }}"
                            ));
                        }
                        let mut rendered = Vec::with_capacity(elems.len());
                        for e in elems {
                            rendered.push(self.emit_expr_as(e, Some(elem_ty))?);
                        }
                        return Ok(format!(
                            "({arr_c}){{ .data = ({elem_c}[]){{ {} }}, .length = INT64_C({}), .cap = INT64_C(0), .heap = false }}",
                            rendered.join(", "),
                            elems.len()
                        ));
                    }
                }
                Type::Tuple(exp_elems) => {
                    if let ExprKind::Tuple(expr_elems) = &expr.kind {
                        let tuple_ty = c_type_name(exp)?;
                        let mut parts = Vec::with_capacity(expr_elems.len());
                        for (i, (e, t)) in expr_elems.iter().zip(exp_elems.iter()).enumerate() {
                            parts.push(format!(".v{i} = {}", self.emit_expr_as(e, Some(t))?));
                        }
                        return Ok(format!("({tuple_ty}){{ {} }}", parts.join(", ")));
                    }
                }
                Type::Named(type_name) => {
                    if let ExprKind::ObjectLit(entries) = &expr.kind {
                        if let Some(union_info) = self.unions.get(type_name).cloned() {
                            let (_, tag_expr) = entries
                                .iter()
                                .find(|(k, _)| k == &union_info.tag_field)
                                .ok_or_else(|| CodegenError {
                                    message: format!(
                                        "missing tag field `{}` in `{type_name}` literal",
                                        union_info.tag_field
                                    ),
                                })?;
                            let tag_val = match &tag_expr.kind {
                                ExprKind::Bool(b) => TagValue::Bool(*b),
                                ExprKind::String(s) => TagValue::String(s.clone()),
                                _ => {
                                    return Err(CodegenError {
                                        message: "union tag must be bool or string literal"
                                            .to_string(),
                                    });
                                }
                            };
                            let (idx, variant) = union_info
                                .variants
                                .iter()
                                .enumerate()
                                .find(|(_, v)| v.tag_value == tag_val)
                                .ok_or_else(|| CodegenError {
                                    message: format!("unknown variant for union `{type_name}`"),
                                })?;
                            let mut parts = Vec::with_capacity(variant.fields.len());
                            for (fname, fty) in &variant.fields {
                                if let Some((_, val_expr)) =
                                    entries.iter().find(|(k, _)| k == fname)
                                {
                                    let val_ty = self.infer_expr(val_expr);
                                    let raw_val_c = self.emit_expr_as(val_expr, Some(fty))?;
                                    let val_c = if self
                                        .needs_retain_after_emit_as(val_expr, &val_ty, fty)
                                    {
                                        self.retain_expr_for_type(fty, &raw_val_c)?
                                    } else {
                                        raw_val_c
                                    };
                                    parts.push(format!(".{fname} = {val_c}"));
                                }
                            }
                            return if parts.is_empty() {
                                Ok(format!(
                                    "({type_name}){{ .tag = {idx}, .data.v{idx} = {{ ._empty = 0 }} }}"
                                ))
                            } else {
                                Ok(format!(
                                    "({type_name}){{ .tag = {idx}, .data.v{idx} = {{ {} }} }}",
                                    parts.join(", ")
                                ))
                            };
                        }
                        let struct_name = type_name;
                        let fields =
                            self.structs
                                .get(struct_name)
                                .cloned()
                                .ok_or_else(|| CodegenError {
                                    message: format!("unknown struct type `{struct_name}`"),
                                })?;
                        let mut parts = Vec::with_capacity(fields.len());
                        for (fname, fty) in &fields {
                            if let Some((_, val_expr)) = entries.iter().find(|(k, _)| k == fname) {
                                let val_ty = self.infer_expr(val_expr);
                                let raw_val_c = self.emit_expr_as(val_expr, Some(fty))?;
                                let val_c =
                                    if self.needs_retain_after_emit_as(val_expr, &val_ty, fty) {
                                        self.retain_expr_for_type(fty, &raw_val_c)?
                                    } else {
                                        raw_val_c
                                    };
                                parts.push(format!(".{fname} = {val_c}"));
                            } else if matches!(fty, Type::Nullable(_)) {
                                let opt_ty = c_type_name(fty)?;
                                parts
                                    .push(format!(".{fname} = ({opt_ty}){{ .has_value = false }}"));
                            } else if matches!(fty, Type::Weak(_)) {
                                let weak_ty = c_type_name(fty)?;
                                parts.push(format!(".{fname} = ({weak_ty}){{ .ptr = NULL }}"));
                            }
                        }
                        if self.ref_types.contains(struct_name) {
                            return Ok(format!(
                                "{struct_name}_new(({struct_name}_box){{ {} }})",
                                parts.join(", ")
                            ));
                        }
                        return Ok(format!("({struct_name}){{ {} }}", parts.join(", ")));
                    }
                }
                _ => {}
            }
        }
        self.emit_expr(expr)
    }

    pub(super) fn ensure_iface_vtable(
        &mut self,
        concrete: &str,
        iface_name: &str,
    ) -> Result<(), CodegenError> {
        let key = (concrete.to_string(), iface_name.to_string());
        if !self.iface_vtables_emitted.insert(key) {
            return Ok(());
        }
        let info = self
            .interfaces
            .get(iface_name)
            .cloned()
            .ok_or_else(|| CodegenError {
                message: format!("unknown interface `{iface_name}`"),
            })?;
        let mut entries = Vec::new();
        for (fname, fty) in &info.fields {
            let c_ret = c_type_name(fty)?;
            let thunk = format!("__{concrete}_as_{iface_name}_get_{fname}");
            writeln!(
                self.vtable_buf,
                "static {c_ret} {thunk}(const void* p) {{ return ((const {concrete}*)p)->{fname}; }}"
            )
            .unwrap();
            entries.push(format!(".get_{fname} = {thunk}"));
        }
        for m in &info.methods {
            let c_ret = c_type_name(&m.return_type)?;
            let thunk = format!("__{concrete}_as_{iface_name}_{}", m.name);
            let mut params = vec!["const void* p".to_string()];
            let mut call_args = vec![format!("*(const {concrete}*)p")];
            for (idx, pt) in m.params.iter().enumerate() {
                params.push(format!("{} a{idx}", c_type_name(pt)?));
                call_args.push(format!("a{idx}"));
            }
            let ret_kw = if m.return_type == Type::Void {
                ""
            } else {
                "return "
            };
            writeln!(
                self.vtable_buf,
                "static {c_ret} {thunk}({}) {{ {ret_kw}{concrete}_{}({}); }}",
                params.join(", "),
                m.name,
                call_args.join(", ")
            )
            .unwrap();
            entries.push(format!(".{} = {thunk}", m.name));
        }
        writeln!(
            self.vtable_buf,
            "static const {iface_name}_vtable_t __{concrete}_as_{iface_name}_vtable = {{ {} }};",
            entries.join(", ")
        )
        .unwrap();
        Ok(())
    }

    pub(super) fn emit_expr(&mut self, expr: &Expr) -> Result<String, CodegenError> {
        match &expr.kind {
            ExprKind::Int(v) => {
                if *v == i64::MIN {
                    Ok("(-INT64_C(9223372036854775807) - 1)".to_string())
                } else {
                    Ok(format!("INT64_C({v})"))
                }
            }
            ExprKind::Float(v) => {
                let s = format!("{v}");
                if s.contains('.') || s.contains('e') || s.contains('E') {
                    Ok(s)
                } else {
                    Ok(format!("{s}.0"))
                }
            }
            ExprKind::Bool(v) => Ok(if *v { "true" } else { "false" }.to_string()),
            ExprKind::String(s) => Ok(format!("nami_str_lit({})", escape_c_string(s))),
            ExprKind::Template(parts) => {
                let mut fmt_buf = String::new();
                let mut args = Vec::new();
                for part in parts {
                    match part {
                        TemplatePart::Literal(lit) => {
                            for ch in lit.chars() {
                                match ch {
                                    '%' => fmt_buf.push_str("%%"),
                                    '"' => fmt_buf.push_str("\\\""),
                                    '\\' => fmt_buf.push_str("\\\\"),
                                    '\n' => fmt_buf.push_str("\\n"),
                                    '\t' => fmt_buf.push_str("\\t"),
                                    '\r' => fmt_buf.push_str("\\r"),
                                    other => fmt_buf.push(other),
                                }
                            }
                        }
                        TemplatePart::Expr(inner) => {
                            let ty = self.infer_expr(inner);
                            let expr_c = self.emit_expr(inner)?;
                            match ty {
                                Type::Int => {
                                    fmt_buf.push_str("%\" PRId64 \"");
                                    args.push(expr_c);
                                }
                                Type::Float => {
                                    fmt_buf.push_str("%g");
                                    args.push(expr_c);
                                }
                                Type::Bool => {
                                    fmt_buf.push_str("%s");
                                    args.push(format!("({expr_c}) ? \"true\" : \"false\""));
                                }
                                Type::String => {
                                    fmt_buf.push_str("%s");
                                    args.push(format!("({expr_c}).ptr"));
                                }
                                other => {
                                    return Err(CodegenError {
                                        message: format!(
                                            "template interpolation codegen does not support type `{other}`"
                                        ),
                                    });
                                }
                            }
                        }
                    }
                }
                if args.is_empty() {
                    Ok(format!("nami_str_lit(\"{fmt_buf}\")"))
                } else {
                    Ok(format!("nami_format(\"{fmt_buf}\", {})", args.join(", ")))
                }
            }
            ExprKind::Null => Ok("NULL".to_string()),
            ExprKind::Ident(name) => {
                if self.narrowed_non_null.contains(name) {
                    if matches!(self.lookup(name), Some(Type::Weak(_))) {
                        Ok(format!("{name}.ptr"))
                    } else {
                        Ok(format!("{name}.value"))
                    }
                } else {
                    Ok(name.clone())
                }
            }
            ExprKind::Unary { op, expr: inner } => {
                let op_str = match op {
                    UnaryOp::Neg => "-",
                    UnaryOp::Not => "!",
                };
                Ok(format!("({op_str}{})", self.emit_expr(inner)?))
            }
            ExprKind::Binary { left, op, right } => {
                // Handle nullable checks: `x == null` / `x != null`
                if matches!(op, BinaryOp::Eq | BinaryOp::NotEq) {
                    match (&left.kind, &right.kind) {
                        (ExprKind::Ident(name), ExprKind::Null)
                        | (ExprKind::Null, ExprKind::Ident(name)) => {
                            let is_eq = matches!(op, BinaryOp::Eq);
                            let is_weak = matches!(self.lookup(name), Some(Type::Weak(_)));
                            return Ok(if is_weak {
                                if is_eq {
                                    format!("({name}.ptr == NULL || {name}.ptr->strong_rc == 0)")
                                } else {
                                    format!("({name}.ptr != NULL && {name}.ptr->strong_rc > 0)")
                                }
                            } else if is_eq {
                                format!("(!{name}.has_value)")
                            } else {
                                format!("({name}.has_value)")
                            });
                        }
                        _ => {}
                    }
                    // Also handle member/expr `== null` / `!= null` for weak & optional fields!
                    let (side_expr, is_null_cmp) = if matches!(right.kind, ExprKind::Null) {
                        (Some(left.as_ref()), true)
                    } else if matches!(left.kind, ExprKind::Null) {
                        (Some(right.as_ref()), true)
                    } else {
                        (None, false)
                    };
                    if is_null_cmp
                        && let Some(e) = side_expr
                    {
                        let ety = self.infer_expr(e);
                        let is_eq = matches!(op, BinaryOp::Eq);
                        if matches!(ety, Type::Weak(_)) {
                            let ec = self.emit_expr(e)?;
                            return Ok(if is_eq {
                                format!("({ec}.ptr == NULL || {ec}.ptr->strong_rc == 0)")
                            } else {
                                format!("({ec}.ptr != NULL && {ec}.ptr->strong_rc > 0)")
                            });
                        }
                        if matches!(ety, Type::Nullable(_)) {
                            let ec = self.emit_expr(e)?;
                            return Ok(if is_eq {
                                format!("(!{ec}.has_value)")
                            } else {
                                format!("({ec}.has_value)")
                            });
                        }
                    }
                }

                // Handle null-coalescing `lhs ?? rhs`
                if *op == BinaryOp::Coalesce {
                    let lt = self.infer_expr(left);
                    let lhs_c = self.emit_expr(left)?;
                    let rhs_c = self.emit_expr(right)?;
                    let helper = match lt {
                        Type::Nullable(inner) => match *inner {
                            Type::Int => "nami_opt_int_or",
                            Type::Float => "nami_opt_float_or",
                            Type::Bool => "nami_opt_bool_or",
                            Type::String => "nami_opt_string_or",
                            other => {
                                return Err(CodegenError {
                                    message: format!("`??` codegen does not support `{other}?` yet"),
                                });
                            }
                        },
                        other => {
                            return Err(CodegenError {
                                message: format!("left side of `??` must be nullable, got `{other}`"),
                            });
                        }
                    };
                    return Ok(format!("{helper}({lhs_c}, {rhs_c})"));
                }

                let lt = self.infer_expr(left);
                let rt = self.infer_expr(right);
                if *op == BinaryOp::Add && lt == Type::String && rt == Type::String {
                    let drop_a = !is_borrowed_expr(left) && !matches!(left.kind, ExprKind::String(_));
                    let drop_b = !is_borrowed_expr(right) && !matches!(right.kind, ExprKind::String(_));
                    return Ok(format!(
                        "nami_str_concat({}, {}, {drop_a}, {drop_b})",
                        self.emit_expr(left)?,
                        self.emit_expr(right)?
                    ));
                }
                if *op == BinaryOp::Div && lt == Type::Int && rt == Type::Int {
                    if let ExprKind::Int(k) = right.kind
                        && k != 0
                        && k != -1
                    {
                        return Ok(format!("({} / INT64_C({k}))", self.emit_expr(left)?));
                    }
                    return Ok(format!(
                        "nami_div_i64({}, {})",
                        self.emit_expr(left)?,
                        self.emit_expr(right)?
                    ));
                }
                if *op == BinaryOp::Mod && lt == Type::Int && rt == Type::Int {
                    if let ExprKind::Int(k) = right.kind
                        && k != 0
                        && k != -1
                    {
                        return Ok(format!("({} % INT64_C({k}))", self.emit_expr(left)?));
                    }
                    return Ok(format!(
                        "nami_mod_i64({}, {})",
                        self.emit_expr(left)?,
                        self.emit_expr(right)?
                    ));
                }

                let op_str = match op {
                    BinaryOp::Or => "||",
                    BinaryOp::And => "&&",
                    BinaryOp::Eq => "==",
                    BinaryOp::NotEq => "!=",
                    BinaryOp::Lt => "<",
                    BinaryOp::LtEq => "<=",
                    BinaryOp::Gt => ">",
                    BinaryOp::GtEq => ">=",
                    BinaryOp::Add => "+",
                    BinaryOp::Sub => "-",
                    BinaryOp::Mul => "*",
                    BinaryOp::Div => "/",
                    BinaryOp::Mod => "%",
                    BinaryOp::Coalesce => unreachable!(),
                };
                Ok(format!(
                    "({} {op_str} {})",
                    self.emit_expr(left)?,
                    self.emit_expr(right)?
                ))
            }
            ExprKind::Call { callee, args } => {
                // Method call: `obj.method(args...)` -> `Type_method(obj, args...)` or `Type_method(&obj, args...)`
                if let ExprKind::Member { object, property } = &callee.kind {
                    let obj_ty = self.infer_expr(object);
                    if let Type::Named(ref iface_name) = obj_ty
                        && self.interfaces.contains_key(iface_name)
                    {
                        let obj_c = self.emit_expr(object)?;
                        let mut rendered = vec![format!("{obj_c}.data")];
                        for arg in args {
                            rendered.push(self.emit_expr(arg)?);
                        }
                        return Ok(format!(
                            "{obj_c}.vtable->{property}({})",
                            rendered.join(", ")
                        ));
                    }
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
                        let obj_c = self.emit_expr(object)?;
                        return match property.as_str() {
                            "trim" | "toUpper" | "toLower" => {
                                Ok(format!("nami_str_{property}({obj_c})"))
                            }
                            "includes" | "startsWith" | "endsWith" | "split" => {
                                let a0 = self.emit_expr(&args[0])?;
                                Ok(format!("nami_str_{property}({obj_c}, {a0})"))
                            }
                            "replace" => {
                                let a0 = self.emit_expr(&args[0])?;
                                let a1 = self.emit_expr(&args[1])?;
                                Ok(format!("nami_str_replace({obj_c}, {a0}, {a1})"))
                            }
                            _ => unreachable!(),
                        };
                    }
                    if matches!(obj_ty, Type::Map(_, _))
                        && matches!(
                            property.as_str(),
                            "set" | "get" | "has" | "delete" | "keys" | "values" | "clear"
                        )
                    {
                        let Type::Map(ref key_ty, ref val_ty) = obj_ty else {
                            unreachable!();
                        };
                        let map_c = c_type_name(&obj_ty)?;
                        let obj_c = self.emit_expr(object)?;
                        return match property.as_str() {
                            "set" => {
                                let k = self.emit_expr_as(&args[0], Some(key_ty))?;
                                let v = self.emit_expr_as(&args[1], Some(val_ty))?;
                                Ok(format!("{map_c}_set(&{obj_c}, {k}, {v})"))
                            }
                            "get" => {
                                let k = self.emit_expr_as(&args[0], Some(key_ty))?;
                                Ok(format!("{map_c}_get({obj_c}, {k})"))
                            }
                            "has" => {
                                let k = self.emit_expr_as(&args[0], Some(key_ty))?;
                                Ok(format!("{map_c}_has({obj_c}, {k})"))
                            }
                            "delete" => {
                                let k = self.emit_expr_as(&args[0], Some(key_ty))?;
                                Ok(format!("{map_c}_delete(&{obj_c}, {k})"))
                            }
                            "keys" => Ok(format!("{map_c}_keys({obj_c})")),
                            "values" => Ok(format!("{map_c}_values({obj_c})")),
                            "clear" => Ok(format!("{map_c}_clear(&{obj_c})")),
                            _ => unreachable!(),
                        };
                    }
                    if matches!(obj_ty, Type::Array(_))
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
                        )
                    {
                        let arr_c = c_type_name(&obj_ty)?;
                        let obj_c = self.emit_expr(object)?;
                        return match property.as_str() {
                            "push" | "unshift" => {
                                let val_c = self.emit_expr(&args[0])?;
                                Ok(format!("{arr_c}_{property}(&{obj_c}, {val_c})"))
                            }
                            "pop" | "shift" | "clear" | "reverse" => {
                                Ok(format!("{arr_c}_{property}(&{obj_c})"))
                            }
                            "isEmpty" | "first" | "last" => {
                                Ok(format!("{arr_c}_{property}({obj_c})"))
                            }
                            "contains" | "indexOf" | "join" => {
                                let val_c = self.emit_expr(&args[0])?;
                                Ok(format!("{arr_c}_{property}({obj_c}, {val_c})"))
                            }
                            _ => unreachable!(),
                        };
                    }
                    if let Type::Named(ref iface_name) = obj_ty
                        && self.interfaces.contains_key(iface_name)
                    {
                        let obj_c = self.emit_expr(object)?;
                        let mut rendered = vec![format!("{obj_c}.data")];
                        for arg in args {
                            rendered.push(self.emit_expr(arg)?);
                        }
                        return Ok(format!(
                            "{obj_c}.vtable->{property}({})",
                            rendered.join(", ")
                        ));
                    }
                    let recv_key = type_key(&obj_ty);
                    let is_mut = self
                        .mutating_methods
                        .contains(&(recv_key.clone(), property.clone()));
                    let obj_c = self.emit_expr(object)?;
                    let recv_arg = if is_mut {
                        if self.self_is_ptr && matches!(&object.kind, ExprKind::Ident(n) if n == "self")
                        {
                            obj_c
                        } else {
                            format!("&{obj_c}")
                        }
                    } else if self.self_is_ptr
                        && matches!(&object.kind, ExprKind::Ident(n) if n == "self")
                    {
                        format!("(*{obj_c})")
                    } else {
                        obj_c
                    };
                    let mut rendered = Vec::with_capacity(1 + args.len());
                    rendered.push(recv_arg);
                    for arg in args {
                        rendered.push(self.emit_expr(arg)?);
                    }
                    return Ok(format!("{recv_key}_{property}({})", rendered.join(", ")));
                }

                let ExprKind::Ident(name) = &callee.kind else {
                    return Err(CodegenError {
                        message: "only direct function calls are supported".to_string(),
                    });
                };
                if name == "exit" && args.len() == 1 {
                    let code_c = self.emit_expr(&args[0])?;
                    return Ok(format!("nami_exit({code_c})"));
                }
                if name == "Error" && args.len() == 1 {
                    let msg = self.emit_expr(&args[0])?;
                    return Ok(format!("(nami_error_t){{ .message = {msg} }}"));
                }
                if args.len() == 1 {
                    let arg_ty = self.infer_expr(&args[0]);
                    match name.as_str() {
                        "toInt" => {
                            let arg_c = self.emit_expr(&args[0])?;
                            return match arg_ty {
                                Type::String => Ok(format!("toInt({arg_c})")),
                                Type::Float => Ok(format!("((int64_t)({arg_c}))")),
                                Type::Int => Ok(format!("({arg_c})")),
                                Type::Bool => Ok(format!("(({arg_c}) ? INT64_C(1) : INT64_C(0))")),
                                other => Err(CodegenError {
                                    message: format!("toInt codegen does not support `{other}`"),
                                }),
                            };
                        }
                        "toFloat" => {
                            let arg_c = self.emit_expr(&args[0])?;
                            return match arg_ty {
                                Type::String => Ok(format!("toFloat({arg_c})")),
                                Type::Int => Ok(format!("((double)({arg_c}))")),
                                Type::Float => Ok(format!("({arg_c})")),
                                Type::Bool => Ok(format!("(({arg_c}) ? 1.0 : 0.0)")),
                                other => Err(CodegenError {
                                    message: format!("toFloat codegen does not support `{other}`"),
                                }),
                            };
                        }
                        "toString" => {
                            let arg_c = self.emit_expr(&args[0])?;
                            return match arg_ty {
                                Type::Int => Ok(format!("nami_i64_to_str({arg_c})")),
                                Type::Float => Ok(format!("nami_format(\"%g\", {arg_c})")),
                                Type::Bool => {
                                    Ok(format!("nami_str_lit(({arg_c}) ? \"true\" : \"false\")"))
                                }
                                Type::String => Ok(format!("({arg_c})")),
                                other => Err(CodegenError {
                                    message: format!("toString codegen does not support `{other}`"),
                                }),
                            };
                        }
                        "toBool" => {
                            let arg_c = self.emit_expr(&args[0])?;
                            return match arg_ty {
                                Type::Int => Ok(format!("(({arg_c}) != INT64_C(0))")),
                                Type::Float => {
                                    Ok(format!("(({arg_c}) != 0.0 && !isnan({arg_c}))"))
                                }
                                Type::String => Ok(format!("(({arg_c}).ptr[0] != '\\0')")),
                                Type::Bool => Ok(format!("({arg_c})")),
                                other => Err(CodegenError {
                                    message: format!("toBool codegen does not support `{other}`"),
                                }),
                            };
                        }
                        _ => {}
                    }
                }
                let mut rendered = Vec::with_capacity(args.len());
                let param_tys = self.fn_params.get(name).cloned().unwrap_or_default();
                for (i, arg) in args.iter().enumerate() {
                    rendered.push(self.emit_expr_as(arg, param_tys.get(i))?);
                }
                let call_name = c_fn_name(name);
                Ok(format!("{call_name}({})", rendered.join(", ")))
            }
            ExprKind::Member { object, property } => {
                let obj_ty = self.infer_expr(object);
                let obj_c = self.emit_expr(object)?;
                if obj_ty == Type::String && property == "length" {
                    return Ok(format!("((int64_t)strlen({obj_c}.ptr))"));
                }
                if let Type::Named(ref iface_name) = obj_ty
                    && self.interfaces.contains_key(iface_name)
                {
                    return Ok(format!("{obj_c}.vtable->get_{property}({obj_c}.data)"));
                }
                if let Type::Named(ref sname) = obj_ty
                    && self.ref_types.contains(sname)
                {
                    return Ok(format!("{obj_c}->{property}"));
                }
                if self.self_is_ptr && matches!(&object.kind, ExprKind::Ident(n) if n == "self") {
                    Ok(format!("{obj_c}->{property}"))
                } else {
                    Ok(format!("{obj_c}.{property}"))
                }
            }
            ExprKind::OptionalMember { object, property } => {
                let obj_ty = self.infer_expr(object);
                let (inner, is_weak) = match obj_ty {
                    Type::Nullable(inner) => (inner, false),
                    Type::Weak(inner) => (inner, true),
                    other => {
                        return Err(CodegenError {
                            message: format!(
                                "`?.` codegen requires nullable or weak type, got `{other}`"
                            ),
                        });
                    }
                };
                let (field_ty, already_nullable) = match (inner.as_ref(), property.as_str()) {
                    (Type::Error, "message") => (Type::String, false),
                    (Type::String, "length") => (Type::Int, false),
                    (Type::Array(_), "length") => (Type::Int, false),
                    (Type::Map(_, _), "length") => (Type::Int, false),
                    (Type::Named(struct_name), prop) => {
                        let ft = self
                            .structs
                            .get(struct_name)
                            .and_then(|fields| fields.iter().find(|(n, _)| n == prop))
                            .map(|(_, t)| t.clone())
                            .ok_or_else(|| CodegenError {
                                message: format!("type `{struct_name}` has no member `{prop}`"),
                            })?;
                        let is_opt = matches!(ft, Type::Nullable(_) | Type::Weak(_));
                        (ft, is_opt)
                    }
                    (other, prop) => {
                        return Err(CodegenError {
                            message: format!("type `{other}` has no member `{prop}`"),
                        });
                    }
                };
                let opt_ty = if already_nullable {
                    field_ty
                } else {
                    Type::Nullable(Box::new(field_ty))
                };
                let opt_c = c_type_name(&opt_ty)?;
                let obj_c = self.emit_expr(object)?;
                let inner_is_ref = matches!(inner.as_ref(), Type::Named(n) if self.ref_types.contains(n));
                let cond = if is_weak {
                    format!("{obj_c}.ptr != NULL && {obj_c}.ptr->strong_rc > 0")
                } else {
                    format!("{obj_c}.has_value")
                };
                let access = if is_weak {
                    format!("{obj_c}.ptr->{property}")
                } else if inner_is_ref {
                    format!("{obj_c}.value->{property}")
                } else {
                    format!("{obj_c}.value.{property}")
                };
                let none_val = if matches!(opt_ty, Type::Weak(_)) {
                    format!("({opt_c}){{ .ptr = NULL }}")
                } else {
                    format!("({opt_c}){{ .has_value = false }}")
                };
                if already_nullable {
                    Ok(format!("({cond} ? {access} : {none_val})"))
                } else {
                    Ok(format!(
                        "({cond} ? ({opt_c}){{ .has_value = true, .value = {access} }} : {none_val})"
                    ))
                }
            }
            ExprKind::Try { .. } | ExprKind::Arrow { .. } => Err(CodegenError {
                message: "standalone `?` / arrow expression is not supported in this position"
                    .to_string(),
            }),
            ExprKind::Index { object, index } => {
                let obj_ty = self.infer_expr(object);
                let arr_name = c_type_name(&obj_ty)?;
                let obj_c = self.emit_expr(object)?;
                let idx_c = self.emit_expr(index)?;
                Ok(format!("{arr_name}_get({obj_c}, {idx_c})"))
            }
            ExprKind::Tuple(_)
            | ExprKind::ObjectLit(_)
            | ExprKind::Switch { .. } => Err(CodegenError {
                message: "standalone tuple/object/switch codegen is not supported in this expression position"
                    .to_string(),
            }),
        }
    }

    pub(super) fn infer_expr(&self, expr: &Expr) -> Type {
        match &expr.kind {
            ExprKind::Int(_) => Type::Int,
            ExprKind::Float(_) => Type::Float,
            ExprKind::Bool(_) => Type::Bool,
            ExprKind::String(_) | ExprKind::Template(_) => Type::String,
            ExprKind::Null => Type::Null,
            ExprKind::Ident(name) => {
                let ty = self.lookup(name).unwrap_or(Type::Unknown);
                if self.narrowed_non_null.contains(name) {
                    ty.unwrap_nullable()
                } else {
                    ty
                }
            }
            ExprKind::Tuple(elems) => {
                Type::Tuple(elems.iter().map(|e| self.infer_expr(e)).collect())
            }
            ExprKind::Unary { op, expr: inner } => match op {
                UnaryOp::Neg => self.infer_expr(inner),
                UnaryOp::Not => Type::Bool,
            },
            ExprKind::Binary { left, op, .. } => match op {
                BinaryOp::Eq
                | BinaryOp::NotEq
                | BinaryOp::Lt
                | BinaryOp::LtEq
                | BinaryOp::Gt
                | BinaryOp::GtEq
                | BinaryOp::And
                | BinaryOp::Or => Type::Bool,
                BinaryOp::Coalesce => self.infer_expr(left).unwrap_nullable(),
                _ => self.infer_expr(left),
            },
            ExprKind::Call { callee, args } => {
                if let ExprKind::Member { object, property } = &callee.kind {
                    let obj_ty = self.infer_expr(object);
                    if let Type::Named(ref iface_name) = obj_ty
                        && let Some(iface) = self.interfaces.get(iface_name)
                    {
                        return iface
                            .methods
                            .iter()
                            .find(|m| m.name == *property)
                            .map(|m| m.return_type.clone())
                            .unwrap_or(Type::Unknown);
                    }
                    if obj_ty == Type::String {
                        match property.as_str() {
                            "trim" | "toUpper" | "toLower" | "replace" => return Type::String,
                            "includes" | "startsWith" | "endsWith" => return Type::Bool,
                            "split" => return Type::Array(Box::new(Type::String)),
                            _ => {}
                        }
                    }
                    if let Type::Map(ref key_ty, ref val_ty) = obj_ty {
                        match property.as_str() {
                            "set" | "clear" => return Type::Void,
                            "has" | "delete" => return Type::Bool,
                            "get" => {
                                return if matches!(val_ty.as_ref(), Type::Nullable(_)) {
                                    (**val_ty).clone()
                                } else {
                                    Type::Nullable(val_ty.clone())
                                };
                            }
                            "keys" => return Type::Array(key_ty.clone()),
                            "values" => return Type::Array(val_ty.clone()),
                            _ => {}
                        }
                    }
                    if let Type::Array(ref elem_ty) = obj_ty {
                        match property.as_str() {
                            "push" | "unshift" | "clear" | "reverse" => return Type::Void,
                            "pop" | "shift" | "first" | "last" => {
                                return Type::Nullable(elem_ty.clone());
                            }
                            "isEmpty" | "contains" => return Type::Bool,
                            "indexOf" => return Type::Nullable(Box::new(Type::Int)),
                            "join" => return Type::String,
                            _ => {}
                        }
                    }
                    if let Type::Named(ref iface_name) = obj_ty
                        && let Some(iface) = self.interfaces.get(iface_name)
                    {
                        return iface
                            .methods
                            .iter()
                            .find(|m| m.name == *property)
                            .map(|m| m.return_type.clone())
                            .unwrap_or(Type::Unknown);
                    }
                    let recv_key = type_key(&obj_ty);
                    return self
                        .method_returns
                        .get(&(recv_key, property.clone()))
                        .cloned()
                        .unwrap_or(Type::Unknown);
                }
                if let ExprKind::Ident(name) = &callee.kind {
                    if name == "Error" {
                        return Type::Error;
                    }
                    if args.len() == 1 {
                        let arg_ty = self.infer_expr(&args[0]);
                        match name.as_str() {
                            "toInt" => {
                                return if arg_ty == Type::String {
                                    Type::Nullable(Box::new(Type::Int))
                                } else {
                                    Type::Int
                                };
                            }
                            "toFloat" => {
                                return if arg_ty == Type::String {
                                    Type::Nullable(Box::new(Type::Float))
                                } else {
                                    Type::Float
                                };
                            }
                            "toString" => return Type::String,
                            "toBool" => return Type::Bool,
                            _ => {}
                        }
                    }
                    return self.fn_returns.get(name).cloned().unwrap_or(Type::Unknown);
                }
                Type::Unknown
            }
            ExprKind::Member { object, property } => {
                let obj = self.infer_expr(object);
                match (obj, property.as_str()) {
                    (Type::Error, "message") => Type::String,
                    (Type::String, "length") => Type::Int,
                    (Type::Array(_), "length") => Type::Int,
                    (Type::Map(_, _), "length") => Type::Int,
                    (Type::Named(type_name), prop) => {
                        if let Some(iface) = self.interfaces.get(&type_name) {
                            iface
                                .fields
                                .iter()
                                .find(|(n, _)| n == prop)
                                .map(|(_, t)| t.clone())
                                .unwrap_or(Type::Unknown)
                        } else {
                            self.structs
                                .get(&type_name)
                                .and_then(|fields| fields.iter().find(|(n, _)| n == prop))
                                .map(|(_, t)| t.clone())
                                .unwrap_or(Type::Unknown)
                        }
                    }
                    _ => Type::Unknown,
                }
            }
            ExprKind::OptionalMember { object, property } => {
                let inner = match self.infer_expr(object) {
                    Type::Nullable(inner) | Type::Weak(inner) => inner,
                    _ => return Type::Unknown,
                };
                let ft = match (inner.as_ref(), property.as_str()) {
                    (Type::Error, "message") => Type::String,
                    (Type::String, "length") => Type::Int,
                    (Type::Array(_), "length") => Type::Int,
                    (Type::Map(_, _), "length") => Type::Int,
                    (Type::Named(struct_name), prop) => self
                        .structs
                        .get(struct_name)
                        .and_then(|fields| fields.iter().find(|(n, _)| n == prop))
                        .map(|(_, t)| t.clone())
                        .unwrap_or(Type::Unknown),
                    _ => Type::Unknown,
                };
                if matches!(ft, Type::Nullable(_) | Type::Weak(_) | Type::Unknown) {
                    ft
                } else {
                    Type::Nullable(Box::new(ft))
                }
            }
            ExprKind::Try { expr: inner } => match self.infer_expr(inner) {
                Type::Tuple(elems) if elems.len() == 2 => elems[0].clone(),
                Type::Nullable(unwrapped) => *unwrapped,
                _ => Type::Unknown,
            },
            ExprKind::Index { object, .. } => match self.infer_expr(object) {
                Type::Array(inner) => *inner,
                _ => Type::Unknown,
            },
            ExprKind::Switch { subject, arms } => {
                let subj_ty = self.infer_expr(subject);
                let (Type::Named(union_name), Some(first_arm)) = (subj_ty, arms.first()) else {
                    return Type::Unknown;
                };
                let Some(union_info) = self.unions.get(&union_name) else {
                    return Type::Unknown;
                };
                let Some(variant) = union_info
                    .variants
                    .iter()
                    .find(|v| v.tag_value == first_arm.tag_value)
                else {
                    return Type::Unknown;
                };
                let mut temp = Vec::with_capacity(first_arm.bindings.len());
                for b_name in &first_arm.bindings {
                    if let Some((_, fty)) = variant.fields.iter().find(|(n, _)| n == b_name) {
                        temp.push((b_name.clone(), fty.clone()));
                    }
                }
                self.infer_expr_with_bindings(&first_arm.body, &temp)
            }
            _ => Type::Unknown,
        }
    }

    pub(super) fn infer_expr_with_bindings(&self, expr: &Expr, extra: &[(String, Type)]) -> Type {
        match &expr.kind {
            ExprKind::Ident(name) => extra
                .iter()
                .rev()
                .find(|(n, _)| n == name)
                .map(|(_, t)| t.clone())
                .unwrap_or_else(|| self.infer_expr(expr)),
            ExprKind::Binary { left, op, .. } => match op {
                BinaryOp::Eq
                | BinaryOp::NotEq
                | BinaryOp::Lt
                | BinaryOp::LtEq
                | BinaryOp::Gt
                | BinaryOp::GtEq
                | BinaryOp::And
                | BinaryOp::Or => Type::Bool,
                BinaryOp::Coalesce => self.infer_expr_with_bindings(left, extra).unwrap_nullable(),
                _ => self.infer_expr_with_bindings(left, extra),
            },
            ExprKind::Unary { op, expr: inner } => match op {
                UnaryOp::Neg => self.infer_expr_with_bindings(inner, extra),
                UnaryOp::Not => Type::Bool,
            },
            ExprKind::Template(_) | ExprKind::String(_) => Type::String,
            _ => self.infer_expr(expr),
        }
    }
}
