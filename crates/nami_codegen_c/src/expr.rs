use super::*;

impl CGenerator {
    pub(super) fn emit_template_with_temps(
        &mut self,
        parts: &[TemplatePart],
    ) -> Result<(String, Vec<String>), CodegenError> {
        let mut temps = Vec::new();
        let has_expr = parts.iter().any(|p| matches!(p, TemplatePart::Expr { .. }));
        let all_fast = has_expr
            && parts.iter().all(|p| match p {
                TemplatePart::Literal(_) => true,
                TemplatePart::Expr { expr: e, format } => {
                    format.is_none()
                        && matches!(self.infer_expr(e), Type::String | Type::Int | Type::Bool)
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
                    TemplatePart::Expr { expr: inner, .. } => {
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
                TemplatePart::Expr {
                    expr: inner,
                    format,
                } => {
                    let ty = self.infer_expr(inner);
                    let expr_c = self.emit_expr(inner)?;
                    if let Some(spec_str) = format {
                        let spec =
                            parse_format_spec(spec_str).map_err(|e| CodegenError { message: e })?;
                        let tmp = self.next_tmp("tfmt");
                        match spec {
                            FormatKind::FixedFloat {
                                width,
                                precision,
                                zero_pad,
                            } => {
                                let w = width.unwrap_or(0);
                                let zp = if zero_pad { 1 } else { 0 };
                                self.write_indent();
                                writeln!(
                                    self.out,
                                    "const nami_str_t {tmp} = nami_fmt_float((double)({expr_c}), {w}, {precision}, {zp});"
                                )
                                .unwrap();
                            }
                            FormatKind::IntDec { width, zero_pad }
                            | FormatKind::IntHex {
                                width, zero_pad, ..
                            }
                            | FormatKind::IntOct { width, zero_pad }
                            | FormatKind::IntBin { width, zero_pad } => {
                                let (base, upper) = match spec {
                                    FormatKind::IntDec { .. } => (10, 0),
                                    FormatKind::IntHex { upper, .. } => {
                                        (16, if upper { 1 } else { 0 })
                                    }
                                    FormatKind::IntOct { .. } => (8, 0),
                                    FormatKind::IntBin { .. } => (2, 0),
                                    _ => unreachable!(),
                                };
                                let w = width.unwrap_or(0);
                                let zp = if zero_pad { 1 } else { 0 };
                                let bit_width = match ty {
                                    Type::U8 => 8,
                                    Type::I32 | Type::U32 => 32,
                                    _ => 64,
                                };
                                let is_unsigned =
                                    matches!(ty, Type::U8 | Type::U32 | Type::U64) as i32;
                                self.write_indent();
                                writeln!(
                                    self.out,
                                    "const nami_str_t {tmp} = nami_fmt_int_ex((int64_t)({expr_c}), {base}, {upper}, {w}, {zp}, {bit_width}, {is_unsigned});"
                                )
                                .unwrap();
                            }
                        }
                        fmt_buf.push_str("%s");
                        args.push(format!("{tmp}.ptr"));
                        temps.push(tmp);
                    } else {
                        match ty {
                            Type::Int => {
                                fmt_buf.push_str("%\" PRId64 \"");
                                args.push(expr_c);
                            }
                            Type::I32 | Type::U8 => {
                                fmt_buf.push_str("%\" PRId64 \"");
                                args.push(format!("(int64_t)({expr_c})"));
                            }
                            Type::U32 => {
                                fmt_buf.push_str("%\" PRIu32 \"");
                                args.push(expr_c);
                            }
                            Type::U64 => {
                                fmt_buf.push_str("%\" PRIu64 \"");
                                args.push(expr_c);
                            }
                            Type::Float | Type::F32 => {
                                fmt_buf.push_str("%g");
                                args.push(format!("(double)({expr_c})"));
                            }
                            Type::Bool => {
                                fmt_buf.push_str("%s");
                                args.push(format!("({expr_c}) ? \"true\" : \"false\""));
                            }
                            Type::String => {
                                fmt_buf.push_str("%s");
                                if is_borrowed_expr(inner)
                                    || matches!(inner.kind, ExprKind::String(_))
                                {
                                    args.push(format!("({expr_c}).ptr"));
                                } else {
                                    let tmp = self.next_tmp("tstr");
                                    self.write_indent();
                                    writeln!(self.out, "const nami_str_t {tmp} = {expr_c};")
                                        .unwrap();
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
        }
        let expr_c = if args.is_empty() {
            format!("nami_str_lit(\"{fmt_buf}\")")
        } else {
            format!("nami_format(\"{fmt_buf}\", {})", args.join(", "))
        };
        Ok((expr_c, temps))
    }

    pub(super) fn emit_println(&mut self, arg: &Expr) -> Result<(), CodegenError> {
        self.emit_print_stream(arg, "stdout", true)
    }

    pub(super) fn emit_print_stream(
        &mut self,
        arg: &Expr,
        stream: &str,
        newline: bool,
    ) -> Result<(), CodegenError> {
        let nl = if newline { "\\n" } else { "" };
        let ty = self.infer_expr(arg);
        if let ExprKind::Template(parts) = &arg.kind {
            let (fmt_c, temps) = self.emit_template_with_temps(parts)?;
            let tmp = self.next_tmp("pstr");
            self.write_indent();
            writeln!(self.out, "const nami_str_t {tmp} = {fmt_c};").unwrap();
            self.write_indent();
            if stream == "stdout" {
                writeln!(self.out, "printf(\"%s{nl}\", {tmp}.ptr);").unwrap();
            } else {
                writeln!(self.out, "fprintf({stream}, \"%s{nl}\", {tmp}.ptr);").unwrap();
            }
            if !newline {
                self.write_indent();
                writeln!(self.out, "fflush({stream});").unwrap();
            }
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
        let pf = if stream == "stdout" {
            "printf(".to_string()
        } else {
            format!("fprintf({stream}, ")
        };
        match ty {
            Type::Int => writeln!(self.out, "{pf}\"%\" PRId64 \"{nl}\", {arg_c});").unwrap(),
            Type::I32 => writeln!(self.out, "{pf}\"%\" PRId32 \"{nl}\", {arg_c});").unwrap(),
            Type::U8 => writeln!(self.out, "{pf}\"%\" PRIu8 \"{nl}\", {arg_c});").unwrap(),
            Type::U32 => writeln!(self.out, "{pf}\"%\" PRIu32 \"{nl}\", {arg_c});").unwrap(),
            Type::U64 => writeln!(self.out, "{pf}\"%\" PRIu64 \"{nl}\", {arg_c});").unwrap(),
            Type::Float | Type::F32 => {
                writeln!(self.out, "{pf}\"%g{nl}\", (double)({arg_c}));").unwrap()
            }
            Type::Bool => writeln!(
                self.out,
                "{pf}\"%s{nl}\", ({arg_c}) ? \"true\" : \"false\");"
            )
            .unwrap(),
            Type::String => {
                if is_borrowed_expr(arg) || matches!(arg.kind, ExprKind::String(_)) {
                    writeln!(self.out, "{pf}\"%s{nl}\", ({arg_c}).ptr);").unwrap();
                } else {
                    let tmp = self.next_tmp("pstr");
                    writeln!(self.out, "const nami_str_t {tmp} = {arg_c};").unwrap();
                    self.write_indent();
                    writeln!(self.out, "{pf}\"%s{nl}\", {tmp}.ptr);").unwrap();
                    self.write_indent();
                    writeln!(self.out, "nami_str_release({tmp});").unwrap();
                }
            }
            other => {
                return Err(CodegenError {
                    message: format!("print codegen does not support type `{other}` yet"),
                });
            }
        }
        if !newline {
            self.write_indent();
            writeln!(self.out, "fflush({stream});").unwrap();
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
                            if self.is_niche_opt(&actual) {
                                Ok(format!("{weak_ty}_from_strong({raw_c})"))
                            } else {
                                let tmp = self.next_tmp("wopt");
                                let opt_c = c_type_name(&actual)?;
                                self.write_indent();
                                writeln!(self.out, "const {opt_c} {tmp} = {raw_c};").unwrap();
                                Ok(format!(
                                    "({tmp}.has_value ? {weak_ty}_from_strong({tmp}.value) : ({weak_ty}){{ .ptr = NULL }})"
                                ))
                            }
                        }
                        _ => Ok(format!("{weak_ty}_from_strong({raw_c})")),
                    };
                }
                Type::Nullable(inner) => {
                    let is_niche = self.is_niche_opt(exp);
                    let opt_ty = c_type_name(exp)?;
                    if matches!(expr.kind, ExprKind::Null) {
                        return Ok(if is_niche {
                            "NULL".to_string()
                        } else {
                            format!("({opt_ty}){{ .has_value = false }}")
                        });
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
                        return Ok(if is_niche {
                            inner_c
                        } else {
                            format!("({opt_ty}){{ .has_value = true, .value = {inner_c} }}")
                        });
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
                            let mut ec = self.emit_expr_as(e, Some(elem_ty))?;
                            if self.type_has_heap(elem_ty) && is_borrowed_expr(e) {
                                ec = self.retain_expr_for_type(elem_ty, &ec)?;
                            }
                            rendered.push(ec);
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
                                if self.is_niche_opt(fty) {
                                    parts.push(format!(".{fname} = NULL"));
                                } else {
                                    let opt_ty = c_type_name(fty)?;
                                    parts.push(format!(
                                        ".{fname} = ({opt_ty}){{ .has_value = false }}"
                                    ));
                                }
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
            ExprKind::UInt(v) => Ok(format!("UINT64_C({v})")),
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
                // Fast zero-vsnprintf path for formatted templates with <= 6 bounded parts.
                let can_fast_fmt = parts.len() <= 6
                    && parts.iter().any(|p| matches!(p, TemplatePart::Expr { format: Some(_), .. }))
                    && parts.iter().all(|p| match p {
                        TemplatePart::Literal(l) => l.len() <= 32,
                        TemplatePart::Expr { expr: e, format: Some(spec_str) } => {
                            let ty = self.infer_expr(e);
                            if let Ok(spec) = parse_format_spec(spec_str) {
                                match spec {
                                    FormatKind::IntDec { width, .. }
                                    | FormatKind::IntHex { width, .. }
                                    | FormatKind::IntOct { width, .. } => {
                                        matches!(ty, Type::Int | Type::I32 | Type::U8)
                                            && width.unwrap_or(0) <= 32
                                    }
                                    FormatKind::FixedFloat {
                                        width, precision, ..
                                    } => {
                                        matches!(ty, Type::Float | Type::F32)
                                            && width.unwrap_or(0) <= 32
                                            && precision <= 12
                                            && e.kind != ExprKind::Null
                                    }
                                    FormatKind::IntBin { .. } => false,
                                }
                            } else {
                                false
                            }
                        }
                        _ => false,
                    });
                if can_fast_fmt {
                    let fb = self.next_tmp("fbuf");
                    let fp = self.next_tmp("fpos");
                    let fout = self.next_tmp("fout");
                    let fstr = self.next_tmp("fstr");
                    self.write_indent();
                    writeln!(self.out, "char {fb}[384]; size_t {fp} = 0;").unwrap();
                    for part in parts {
                        match part {
                            TemplatePart::Literal(lit) if !lit.is_empty() => {
                                let esc = escape_c_string(lit);
                                let n = lit.len();
                                self.write_indent();
                                writeln!(
                                    self.out,
                                    "memcpy({fb} + {fp}, {esc}, {n}); {fp} += {n};"
                                )
                                .unwrap();
                            }
                            TemplatePart::Literal(_) => {}
                            TemplatePart::Expr {
                                expr: inner,
                                format: Some(spec_str),
                            } => {
                                let ty = self.infer_expr(inner);
                                let expr_c = self.emit_expr(inner)?;
                                let spec = parse_format_spec(spec_str)
                                    .map_err(|e| CodegenError { message: e })?;
                                let bit_width = match ty {
                                    Type::U8 => 8,
                                    Type::I32 => 32,
                                    _ => 64,
                                };
                                self.write_indent();
                                match spec {
                                    FormatKind::IntDec { width, zero_pad } => {
                                        let w = width.unwrap_or(0);
                                        let zp = if zero_pad { 1 } else { 0 };
                                        writeln!(
                                            self.out,
                                            "{fp} += nami_buf_int({fb} + {fp}, (int64_t)({expr_c}), 10, 0, {w}, {zp}, {bit_width});"
                                        )
                                        .unwrap();
                                    }
                                    FormatKind::IntHex {
                                        width,
                                        zero_pad,
                                        upper,
                                    } => {
                                        let w = width.unwrap_or(0);
                                        let zp = if zero_pad { 1 } else { 0 };
                                        let up = if upper { 1 } else { 0 };
                                        writeln!(
                                            self.out,
                                            "{fp} += nami_buf_int({fb} + {fp}, (int64_t)({expr_c}), 16, {up}, {w}, {zp}, {bit_width});"
                                        )
                                        .unwrap();
                                    }
                                    FormatKind::IntOct { width, zero_pad } => {
                                        let w = width.unwrap_or(0);
                                        let zp = if zero_pad { 1 } else { 0 };
                                        writeln!(
                                            self.out,
                                            "{fp} += nami_buf_int({fb} + {fp}, (int64_t)({expr_c}), 8, 0, {w}, {zp}, {bit_width});"
                                        )
                                        .unwrap();
                                    }
                                    FormatKind::FixedFloat {
                                        width,
                                        precision,
                                        zero_pad,
                                    } => {
                                        let mut fmt = String::from("%");
                                        if zero_pad {
                                            fmt.push('0');
                                        }
                                        if let Some(w) = width {
                                            write!(fmt, "{w}").unwrap();
                                        }
                                        write!(fmt, ".{precision}f").unwrap();
                                        writeln!(
                                            self.out,
                                            "{{ int _fn = snprintf({fb} + {fp}, sizeof({fb}) - {fp}, \"{fmt}\", (double)({expr_c})); if (_fn > 0 && (size_t)_fn < sizeof({fb}) - {fp}) {fp} += (size_t)_fn; }}"
                                        )
                                        .unwrap();
                                    }
                                    FormatKind::IntBin { .. } => unreachable!(),
                                }
                            }
                            TemplatePart::Expr { format: None, .. } => unreachable!(),
                        }
                    }
                    self.write_indent();
                    writeln!(
                        self.out,
                        "{fb}[{fp}] = '\\0'; char* {fout} = NULL; nami_str_t {fstr} = nami_str_alloc({fp} + 1, &{fout}); if ({fout}) memcpy({fout}, {fb}, {fp} + 1);"
                    )
                    .unwrap();
                    return Ok(fstr);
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
                        TemplatePart::Expr {
                            expr: inner,
                            format,
                        } => {
                            let ty = self.infer_expr(inner);
                            let expr_c = self.emit_expr(inner)?;
                            if let Some(spec_str) = format {
                                let spec = parse_format_spec(spec_str)
                                    .map_err(|e| CodegenError { message: e })?;
                                match spec {
                                    FormatKind::FixedFloat {
                                        width,
                                        precision,
                                        zero_pad,
                                    } => {
                                        fmt_buf.push('%');
                                        if zero_pad {
                                            fmt_buf.push('0');
                                        }
                                        if let Some(w) = width {
                                            write!(fmt_buf, "{w}").unwrap();
                                        }
                                        write!(fmt_buf, ".{precision}f").unwrap();
                                        args.push(format!("(double)({expr_c})"));
                                    }
                                    FormatKind::IntDec { width, zero_pad } => {
                                        fmt_buf.push('%');
                                        if zero_pad {
                                            fmt_buf.push('0');
                                        }
                                        if let Some(w) = width {
                                            write!(fmt_buf, "{w}").unwrap();
                                        }
                                        fmt_buf.push_str("\" PRId64 \"");
                                        args.push(format!("(int64_t)({expr_c})"));
                                    }
                                    FormatKind::IntHex {
                                        width,
                                        zero_pad,
                                        upper,
                                    } => {
                                        fmt_buf.push('%');
                                        if zero_pad {
                                            fmt_buf.push('0');
                                        }
                                        if let Some(w) = width {
                                            write!(fmt_buf, "{w}").unwrap();
                                        }
                                        fmt_buf.push_str(if upper {
                                            "\" PRIX64 \""
                                        } else {
                                            "\" PRIx64 \""
                                        });
                                        let masked = match ty {
                                            Type::U8 => format!("(uint64_t)(uint8_t)({expr_c})"),
                                            Type::U32 => format!("(uint64_t)(uint32_t)({expr_c})"),
                                            Type::U64 => format!("(uint64_t)({expr_c})"),
                                            Type::I32 => format!("(uint64_t)(uint32_t)({expr_c})"),
                                            _ => format!("(uint64_t)({expr_c})"),
                                        };
                                        args.push(masked);
                                    }
                                    FormatKind::IntOct { width, zero_pad } => {
                                        fmt_buf.push('%');
                                        if zero_pad {
                                            fmt_buf.push('0');
                                        }
                                        if let Some(w) = width {
                                            write!(fmt_buf, "{w}").unwrap();
                                        }
                                        fmt_buf.push_str("\" PRIo64 \"");
                                        let masked = match ty {
                                            Type::U8 => format!("(uint64_t)(uint8_t)({expr_c})"),
                                            Type::U32 => format!("(uint64_t)(uint32_t)({expr_c})"),
                                            Type::U64 => format!("(uint64_t)({expr_c})"),
                                            Type::I32 => format!("(uint64_t)(uint32_t)({expr_c})"),
                                            _ => format!("(uint64_t)({expr_c})"),
                                        };
                                        args.push(masked);
                                    }
                                    FormatKind::IntBin { width, zero_pad } => {
                                        let tmp = self.next_tmp("tfmt");
                                        let w = width.unwrap_or(0);
                                        let zp = if zero_pad { 1 } else { 0 };
                                        let bit_width = match ty {
                                            Type::U8 => 8,
                                            Type::I32 | Type::U32 => 32,
                                            _ => 64,
                                        };
                                        let is_unsigned =
                                            matches!(ty, Type::U8 | Type::U32 | Type::U64) as i32;
                                        self.write_indent();
                                        writeln!(
                                            self.out,
                                            "const nami_str_t {tmp} = nami_fmt_int_ex((int64_t)({expr_c}), 2, 0, {w}, {zp}, {bit_width}, {is_unsigned});"
                                        )
                                        .unwrap();
                                        fmt_buf.push_str("%s");
                                        args.push(format!("{tmp}.ptr"));
                                        self.track_owned_var(tmp, Type::String);
                                    }
                                }
                            } else {
                                match ty {
                                    Type::Int => {
                                        fmt_buf.push_str("%\" PRId64 \"");
                                        args.push(expr_c);
                                    }
                                    Type::I32 | Type::U8 => {
                                        fmt_buf.push_str("%\" PRId64 \"");
                                        args.push(format!("(int64_t)({expr_c})"));
                                    }
                                    Type::U32 => {
                                        fmt_buf.push_str("%\" PRIu32 \"");
                                        args.push(expr_c);
                                    }
                                    Type::U64 => {
                                        fmt_buf.push_str("%\" PRIu64 \"");
                                        args.push(expr_c);
                                    }
                                    Type::Float | Type::F32 => {
                                        fmt_buf.push_str("%g");
                                        args.push(format!("(double)({expr_c})"));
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
                }
                if args.is_empty() {
                    Ok(format!("nami_str_lit(\"{fmt_buf}\")"))
                } else {
                    Ok(format!("nami_format(\"{fmt_buf}\", {})", args.join(", ")))
                }
            }
            ExprKind::Null => Ok("NULL".to_string()),
            ExprKind::Ident(name) => {
                if self.in_coro_params.contains(name) {
                    Ok(format!("_f->{name}"))
                } else if self.narrowed_non_null.contains(name) {
                    let ty = self.lookup(name);
                    if matches!(ty, Some(Type::Weak(_))) {
                        Ok(format!("{name}.ptr"))
                    } else if ty.as_ref().is_some_and(|t| self.is_niche_opt(t)) {
                        Ok(name.clone())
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
                    UnaryOp::BitNot => "~",
                };
                if *op == UnaryOp::BitNot && self.infer_expr(inner) == Type::U8 {
                    Ok(format!("((uint8_t)(~((uint32_t)({}))))", self.emit_expr(inner)?))
                } else if *op == UnaryOp::Neg && self.infer_expr(inner) == Type::Int {
                    Ok(format!("((int64_t)(0ULL - (uint64_t)({})))", self.emit_expr(inner)?))
                } else if *op == UnaryOp::Neg && self.infer_expr(inner) == Type::I32 {
                    Ok(format!("((int32_t)(0U - (uint32_t)({})))", self.emit_expr(inner)?))
                } else {
                    Ok(format!("({op_str}{})", self.emit_expr(inner)?))
                }
            }
            ExprKind::Binary { left, op, right } => {
                // Handle nullable checks: `x == null` / `x != null`
                if matches!(op, BinaryOp::Eq | BinaryOp::NotEq) {
                    match (&left.kind, &right.kind) {
                        (ExprKind::Ident(name), ExprKind::Null)
                        | (ExprKind::Null, ExprKind::Ident(name)) => {
                            let is_eq = matches!(op, BinaryOp::Eq);
                            let var_ty = self.lookup(name);
                            let is_weak = matches!(var_ty, Some(Type::Weak(_)));
                            let is_niche = var_ty.as_ref().is_some_and(|t| self.is_niche_opt(t));
                            return Ok(if is_weak {
                                if is_eq {
                                    format!("({name}.ptr == NULL || {name}.ptr->strong_rc == 0)")
                                } else {
                                    format!("({name}.ptr != NULL && {name}.ptr->strong_rc > 0)")
                                }
                            } else if is_niche {
                                if is_eq {
                                    format!("({name} == NULL)")
                                } else {
                                    format!("({name} != NULL)")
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
                            if self.is_niche_opt(&ety) {
                                return Ok(if is_eq {
                                    format!("({ec} == NULL)")
                                } else {
                                    format!("({ec} != NULL)")
                                });
                            }
                            return Ok(if is_eq {
                                format!("(!{ec}.has_value)")
                            } else {
                                format!("({ec}.has_value)")
                            });
                        }
                    }
                    let lt = self.infer_expr(left);
                    let rt = self.infer_expr(right);
                    if lt == Type::String && rt == Type::String {
                        let lc = self.emit_expr(left)?;
                        let rc = self.emit_expr(right)?;
                        let drop_a = !is_borrowed_expr(left) && !matches!(left.kind, ExprKind::String(_));
                        let drop_b = !is_borrowed_expr(right) && !matches!(right.kind, ExprKind::String(_));
                        let call = format!("nami_str_eq({lc}, {rc}, {drop_a}, {drop_b})");
                        return Ok(if matches!(op, BinaryOp::Eq) {
                            call
                        } else {
                            format!("(!{call})")
                        });
                    }
                }

                // Handle null-coalescing `lhs ?? rhs` (branch-aware, short-circuiting)
                if *op == BinaryOp::Coalesce {
                    let lt = self.infer_expr(left);
                    let lhs_c = self.emit_expr(left)?;
                    match &lt {
                        Type::Nullable(inner) if **inner == Type::String => {
                            if self.allow_temp_hoist {
                                let opt_c = c_type_name(&lt)?;
                                let lhs_tmp = self.next_tmp("coal");
                                self.write_indent();
                                writeln!(self.out, "{opt_c} {lhs_tmp} = {lhs_c};").unwrap();
                                if !is_borrowed_expr(left) {
                                    self.pending_temp_releases
                                        .push((lhs_tmp.clone(), lt.clone()));
                                }
                                let prev_hoist = self.allow_temp_hoist;
                                self.allow_temp_hoist = false;
                                let rhs_c = self.emit_expr(right)?;
                                self.allow_temp_hoist = prev_hoist;
                                let rhs_owned = if is_borrowed_expr(right) {
                                    format!("nami_str_retain({rhs_c})")
                                } else {
                                    rhs_c
                                };
                                return Ok(format!(
                                    "({lhs_tmp}.has_value ? nami_str_retain({lhs_tmp}.value) : {rhs_owned})"
                                ));
                            } else {
                                let prev_hoist = self.allow_temp_hoist;
                                self.allow_temp_hoist = false;
                                let rhs_c = self.emit_expr(right)?;
                                self.allow_temp_hoist = prev_hoist;
                                return Ok(format!("nami_opt_string_or({lhs_c}, {rhs_c})"));
                            }
                        }
                        Type::Nullable(inner) => {
                            let helper = match inner.as_ref() {
                                Type::Int => "nami_opt_int_or",
                                Type::Float => "nami_opt_float_or",
                                Type::Bool => "nami_opt_bool_or",
                                other => {
                                    return Err(CodegenError {
                                        message: format!(
                                            "`??` codegen does not support `{other}?` yet"
                                        ),
                                    });
                                }
                            };
                            let prev_hoist = self.allow_temp_hoist;
                            self.allow_temp_hoist = false;
                            let rhs_c = self.emit_expr(right)?;
                            self.allow_temp_hoist = prev_hoist;
                            return Ok(format!("{helper}({lhs_c}, {rhs_c})"));
                        }
                        other => {
                            return Err(CodegenError {
                                message: format!(
                                    "left side of `??` must be nullable, got `{other}`"
                                ),
                            });
                        }
                    }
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
                if matches!(op, BinaryOp::Div | BinaryOp::Mod) {
                    let is_div = *op == BinaryOp::Div;
                    let sym = if is_div { "/" } else { "%" };
                    let const_rhs: Option<i128> = match &right.kind {
                        ExprKind::Int(k) => Some(*k as i128),
                        ExprKind::UInt(k) => Some(*k as i128),
                        ExprKind::Unary {
                            op: UnaryOp::Neg,
                            expr: operand,
                        } => match &operand.kind {
                            ExprKind::Int(k) => k.checked_neg().map(|v| v as i128),
                            _ => None,
                        },
                        _ => None,
                    };
                    let safe_signed = matches!(const_rhs, Some(k) if k != 0 && k != -1);
                    let safe_unsigned = matches!(const_rhs, Some(k) if k != 0);
                    let helper_prefix = if is_div { "nami_div" } else { "nami_mod" };
                    match lt {
                        Type::Int if rt == Type::Int => {
                            let l = self.emit_expr(left)?;
                            if safe_signed {
                                let k = const_rhs.unwrap();
                                return Ok(format!("({l} {sym} INT64_C({k}))"));
                            }
                            return Ok(format!(
                                "{helper_prefix}_i64({l}, {})",
                                self.emit_expr(right)?
                            ));
                        }
                        Type::I32 => {
                            let l = self.emit_expr(left)?;
                            if safe_signed
                                && let Some(k) = const_rhs
                                && k >= i32::MIN as i128
                                && k <= i32::MAX as i128
                            {
                                return Ok(format!("((int32_t)({l} {sym} ((int32_t){k})))"));
                            }
                            return Ok(format!(
                                "{helper_prefix}_i32({l}, {})",
                                self.emit_expr(right)?
                            ));
                        }
                        Type::U64 => {
                            let l = self.emit_expr(left)?;
                            if safe_unsigned
                                && let Some(k) = const_rhs
                                && k >= 0
                                && k <= u64::MAX as i128
                            {
                                return Ok(format!("({l} {sym} UINT64_C({k}))"));
                            }
                            return Ok(format!(
                                "{helper_prefix}_u64({l}, {})",
                                self.emit_expr(right)?
                            ));
                        }
                        Type::U32 => {
                            let l = self.emit_expr(left)?;
                            if safe_unsigned
                                && let Some(k) = const_rhs
                                && k >= 0
                                && k <= u32::MAX as i128
                            {
                                return Ok(format!("({l} {sym} UINT32_C({k}))"));
                            }
                            return Ok(format!(
                                "{helper_prefix}_u32({l}, {})",
                                self.emit_expr(right)?
                            ));
                        }
                        Type::U8 => {
                            let l = self.emit_expr(left)?;
                            if safe_unsigned
                                && let Some(k) = const_rhs
                                && k >= 0
                                && k <= u8::MAX as i128
                            {
                                return Ok(format!("((uint8_t)({l} {sym} ((uint8_t){k}u)))"));
                            }
                            return Ok(format!(
                                "{helper_prefix}_u8({l}, {})",
                                self.emit_expr(right)?
                            ));
                        }
                        _ => {}
                    }
                }
                if matches!(op, BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul) {
                    let sym = match op {
                        BinaryOp::Add => "+",
                        BinaryOp::Sub => "-",
                        BinaryOp::Mul => "*",
                        _ => unreachable!(),
                    };
                    let l = self.emit_expr(left)?;
                    let r = self.emit_expr(right)?;
                    match lt {
                        Type::Int => {
                            return Ok(format!(
                                "((int64_t)((uint64_t)({l}) {sym} (uint64_t)({r})))"
                            ));
                        }
                        Type::I32 => {
                            return Ok(format!(
                                "((int32_t)((uint32_t)({l}) {sym} (uint32_t)({r})))"
                            ));
                        }
                        Type::U8 => {
                            return Ok(format!(
                                "((uint8_t)((uint32_t)({l}) {sym} (uint32_t)({r})))"
                            ));
                        }
                        _ => {}
                    }
                }
                if matches!(op, BinaryOp::Shl | BinaryOp::Shr) {
                    let l = self.emit_expr(left)?;
                    let r = self.emit_expr(right)?;
                    let is_left = *op == BinaryOp::Shl;
                    let fn_name = match (&lt, is_left) {
                        (Type::Int, true) => "nami_shl_i64",
                        (Type::Int, false) => "nami_shr_i64",
                        (Type::I32, true) => "nami_shl_i32",
                        (Type::I32, false) => "nami_shr_i32",
                        (Type::U64, true) => "nami_shl_u64",
                        (Type::U64, false) => "nami_shr_u64",
                        (Type::U32, true) => "nami_shl_u32",
                        (Type::U32, false) => "nami_shr_u32",
                        (Type::U8, true) => "nami_shl_u8",
                        (Type::U8, false) => "nami_shr_u8",
                        _ => "nami_shl_i64",
                    };
                    return Ok(format!("{fn_name}({l}, (int64_t)({r}))"));
                }

                let op_str = match op {
                    BinaryOp::Or => "||",
                    BinaryOp::And => "&&",
                    BinaryOp::BitOr => "|",
                    BinaryOp::BitXor => "^",
                    BinaryOp::BitAnd => "&",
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
                    BinaryOp::Shl | BinaryOp::Shr | BinaryOp::Coalesce => unreachable!(),
                };
                let is_short_circuit = matches!(op, BinaryOp::And | BinaryOp::Or);
                let prev_hoist = self.allow_temp_hoist;
                if is_short_circuit {
                    self.allow_temp_hoist = false;
                }
                let lhs_c = self.emit_expr(left)?;
                let rhs_c = self.emit_expr(right)?;
                self.allow_temp_hoist = prev_hoist;
                Ok(format!("({lhs_c} {op_str} {rhs_c})"))
            }
            ExprKind::JsonDecode { target_type, arg } => {
                let target_ty = resolve_type(target_type);
                let fn_name = self.emit_json_decode_helper(&target_ty)?;
                let arg_c = self.emit_expr(arg)?;
                Ok(format!("{fn_name}({arg_c})"))
            }
            ExprKind::Call { callee, args } => {
                // Direct JSON encoding: `encode(value)`
                if let ExprKind::Ident(name) = &callee.kind
                    && name == "encode"
                    && self.imported_std.get("encode").map(String::as_str) == Some("std/json")
                    && args.len() == 1
                {
                    let arg_ty = self.infer_expr(&args[0]);
                    let fn_name = self.emit_json_encode_helper(&arg_ty)?;
                    let arg_c = self.emit_expr(&args[0])?;
                    return Ok(format!("{fn_name}({arg_c})"));
                }
                // Namespace stdlib call: `ns.fn(args...)`
                if let ExprKind::Member { object, property } = &callee.kind
                    && let ExprKind::Ident(ns) = &object.kind
                    && let Some(mod_path) = self.std_namespaces.get(ns).cloned()
                {
                    if mod_path == "std/json" && property == "encode" && args.len() == 1 {
                        let arg_ty = self.infer_expr(&args[0]);
                        let fn_name = self.emit_json_encode_helper(&arg_ty)?;
                        let arg_c = self.emit_expr(&args[0])?;
                        return Ok(format!("{fn_name}({arg_c})"));
                    }
                    if mod_path == "std/math"
                        && matches!(property.as_str(), "abs" | "min" | "max" | "clamp")
                    {
                        let t0 = self.infer_expr(&args[0]);
                        let mut rendered = Vec::with_capacity(args.len());
                        for arg in args {
                            rendered.push(self.emit_expr(arg)?);
                        }
                        let expr_c = match (property.as_str(), &t0) {
                            ("abs", Type::Int) => {
                                format!("nami_std_absInt({})", rendered[0])
                            }
                            ("abs", Type::I32) => {
                                format!("({0} < 0 ? -({0}) : ({0}))", rendered[0])
                            }
                            ("abs", Type::U8 | Type::U32 | Type::U64) => rendered[0].clone(),
                            ("abs", Type::Float | Type::F32) => {
                                format!("nami_std_abs((double)({}))", rendered[0])
                            }
                            ("min", Type::Int | Type::I32 | Type::U8 | Type::U32 | Type::U64) => {
                                format!("({0} < {1} ? {0} : {1})", rendered[0], rendered[1])
                            }
                            ("min", Type::Float | Type::F32) => {
                                format!(
                                    "nami_std_min((double)({}), (double)({}))",
                                    rendered[0], rendered[1]
                                )
                            }
                            ("max", Type::Int | Type::I32 | Type::U8 | Type::U32 | Type::U64) => {
                                format!("({0} > {1} ? {0} : {1})", rendered[0], rendered[1])
                            }
                            ("max", Type::Float | Type::F32) => {
                                format!(
                                    "nami_std_max((double)({}), (double)({}))",
                                    rendered[0], rendered[1]
                                )
                            }
                            ("clamp", Type::Int | Type::I32 | Type::U8 | Type::U32 | Type::U64) => format!(
                                "({0} < {1} ? {1} : ({0} > {2} ? {2} : {0}))",
                                rendered[0], rendered[1], rendered[2]
                            ),
                            ("clamp", Type::Float | Type::F32) => format!(
                                "nami_std_clamp((double)({}), (double)({}), (double)({}))",
                                rendered[0], rendered[1], rendered[2]
                            ),
                            _ => format!("nami_std_{property}({})", rendered.join(", ")),
                        };
                        return Ok(expr_c);
                    }
                    let mut rendered = Vec::with_capacity(args.len());
                    for arg in args {
                        let arg_ty = self.infer_expr(arg);
                        let arg_c = self.emit_expr_as(arg, Some(&arg_ty))?;
                        if self.allow_temp_hoist
                            && !is_borrowed_expr(arg)
                            && matches!(arg.kind, ExprKind::Call { .. } | ExprKind::Template(_))
                            && self.type_has_heap(&arg_ty)
                        {
                            rendered.push(self.hoist_owned_temp(&arg_ty, arg_c)?);
                        } else {
                            rendered.push(arg_c);
                        }
                    }
                    let mut tmp_map = HashMap::new();
                    tmp_map.insert(property.clone(), mod_path);
                    let call_name = c_fn_name_with_std(property, &tmp_map);
                    return Ok(format!("{call_name}({})", rendered.join(", ")));
                }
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
                        && matches!(property.as_str(), "includes" | "startsWith" | "endsWith")
                        && args.len() == 1
                        && let ExprKind::Ident(ref id) = object.kind
                        && let Some((sv_ptr, sv_len)) = self.sv_views.get(id).cloned()
                    {
                        let a0 = self.emit_expr(&args[0])?;
                        return Ok(format!("nami_sv_{property}({sv_ptr}, {sv_len}, {a0})"));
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
                                | "charCount"
                                | "chars"
                                | "codePointAt"
                                | "slice"
                                | "indexOf"
                        )
                    {
                        let obj_c = self.emit_expr(object)?;
                        return match property.as_str() {
                            "trim" | "toUpper" | "toLower" | "charCount" | "chars" => {
                                Ok(format!("nami_str_{property}({obj_c})"))
                            }
                            "includes" | "startsWith" | "endsWith" | "split" | "codePointAt"
                            | "indexOf" => {
                                let a0 = self.emit_expr(&args[0])?;
                                Ok(format!("nami_str_{property}({obj_c}, {a0})"))
                            }
                            "replace" | "slice" => {
                                let a0 = self.emit_expr(&args[0])?;
                                let a1 = self.emit_expr(&args[1])?;
                                Ok(format!("nami_str_{property}({obj_c}, {a0}, {a1})"))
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
                if let Some(Type::Fn(param_tys, _)) = self.lookup(name) {
                    let mut rendered = Vec::with_capacity(1 + args.len());
                    rendered.push(format!("{name}.env"));
                    for (i, arg) in args.iter().enumerate() {
                        rendered.push(self.emit_expr_as(arg, param_tys.get(i))?);
                    }
                    return Ok(format!("{name}.call({})", rendered.join(", ")));
                }
                if name == "exit" && args.len() == 1 {
                    let code_c = self.emit_expr(&args[0])?;
                    return Ok(format!("nami_exit({code_c})"));
                }
                if name == "Error" && args.len() == 1 {
                    let msg = self.emit_expr(&args[0])?;
                    let msg_owned = if is_borrowed_expr(&args[0]) {
                        format!("nami_str_retain({msg})")
                    } else {
                        msg
                    };
                    return Ok(format!("(nami_error_t){{ .message = {msg_owned} }}"));
                }
                if args.len() == 1 {
                    let arg_ty = self.infer_expr(&args[0]);
                    match name.as_str() {
                        "toInt" => {
                            let arg_c = self.emit_expr(&args[0])?;
                            return match arg_ty {
                                Type::String => Ok(format!("toInt({arg_c})")),
                                Type::Float | Type::F32 => {
                                    Ok(format!("nami_float_to_i64((double)({arg_c}))"))
                                }
                                Type::I32 | Type::U8 | Type::U32 | Type::U64 => {
                                    Ok(format!("((int64_t)({arg_c}))"))
                                }
                                Type::Int => Ok(format!("({arg_c})")),
                                Type::Bool => Ok(format!("(({arg_c}) ? INT64_C(1) : INT64_C(0))")),
                                other => Err(CodegenError {
                                    message: format!("toInt codegen does not support `{other}`"),
                                }),
                            };
                        }
                        "toI32" => {
                            let arg_c = self.emit_expr(&args[0])?;
                            return match arg_ty {
                                Type::Float | Type::F32 => {
                                    Ok(format!("nami_float_to_i32((double)({arg_c}))"))
                                }
                                _ => Ok(format!("((int32_t)((uint32_t)({arg_c})))")),
                            };
                        }
                        "toU8" => {
                            let arg_c = self.emit_expr(&args[0])?;
                            return match arg_ty {
                                Type::Float | Type::F32 => {
                                    Ok(format!("nami_float_to_u8((double)({arg_c}))"))
                                }
                                _ => Ok(format!("((uint8_t)({arg_c}))")),
                            };
                        }
                        "toU32" => {
                            let arg_c = self.emit_expr(&args[0])?;
                            return match arg_ty {
                                Type::Float | Type::F32 => {
                                    Ok(format!("nami_float_to_u32((double)({arg_c}))"))
                                }
                                _ => Ok(format!("((uint32_t)({arg_c}))")),
                            };
                        }
                        "toU64" => {
                            let arg_c = self.emit_expr(&args[0])?;
                            return match arg_ty {
                                Type::Float | Type::F32 => {
                                    Ok(format!("nami_float_to_u64((double)({arg_c}))"))
                                }
                                _ => Ok(format!("((uint64_t)({arg_c}))")),
                            };
                        }
                        "toFloat" => {
                            let arg_c = self.emit_expr(&args[0])?;
                            return match arg_ty {
                                Type::String => Ok(format!("toFloat({arg_c})")),
                                Type::Int
                                | Type::I32
                                | Type::U8
                                | Type::U32
                                | Type::U64
                                | Type::F32 => Ok(format!("((double)({arg_c}))")),
                                Type::Float => Ok(format!("({arg_c})")),
                                Type::Bool => Ok(format!("(({arg_c}) ? 1.0 : 0.0)")),
                                other => Err(CodegenError {
                                    message: format!("toFloat codegen does not support `{other}`"),
                                }),
                            };
                        }
                        "toF32" => {
                            let arg_c = self.emit_expr(&args[0])?;
                            return Ok(format!("((float)({arg_c}))"));
                        }
                        "toString" => {
                            let arg_c = self.emit_expr(&args[0])?;
                            return match arg_ty {
                                Type::Int | Type::I32 | Type::U8 => {
                                    Ok(format!("nami_i64_to_str((int64_t)({arg_c}))"))
                                }
                                Type::U32 => {
                                    Ok(format!("nami_format(\"%\" PRIu32, (uint32_t)({arg_c}))"))
                                }
                                Type::U64 => {
                                    Ok(format!("nami_format(\"%\" PRIu64, (uint64_t)({arg_c}))"))
                                }
                                Type::Float | Type::F32 => {
                                    Ok(format!("nami_format(\"%g\", (double)({arg_c}))"))
                                }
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
                let is_extern = self.extern_fns.contains_key(name);
                for (i, arg) in args.iter().enumerate() {
                    let expected = param_tys.get(i);
                    let arg_ty = expected.cloned().unwrap_or_else(|| self.infer_expr(arg));
                    let arg_c = self.emit_expr_as(arg, expected)?;
                    if self.allow_temp_hoist
                        && !is_extern
                        && !is_borrowed_expr(arg)
                        && matches!(arg.kind, ExprKind::Call { .. } | ExprKind::Template(_))
                        && self.type_has_heap(&arg_ty)
                    {
                        rendered.push(self.hoist_owned_temp(&arg_ty, arg_c)?);
                    } else {
                        rendered.push(arg_c);
                    }
                }
                // Exact-match same-type lowering for named `std/math` imports (`abs`, `min`, `max`, `clamp`)
                if matches!(name.as_str(), "abs" | "min" | "max" | "clamp")
                    && self.imported_std.get(name).map(String::as_str) == Some("std/math")
                {
                    let t0 = self.infer_expr(&args[0]);
                    let mut rendered = Vec::with_capacity(args.len());
                    for arg in args {
                        rendered.push(self.emit_expr(arg)?);
                    }
                    let expr_c = match (name.as_str(), &t0) {
                        ("abs", Type::Int) => {
                            format!("nami_std_absInt({})", rendered[0])
                        }
                        ("abs", Type::I32) => {
                            format!("({0} < 0 ? -({0}) : ({0}))", rendered[0])
                        }
                        ("abs", Type::U8 | Type::U32 | Type::U64) => rendered[0].clone(),
                        ("abs", Type::Float | Type::F32) => {
                            format!("nami_std_abs((double)({}))", rendered[0])
                        }
                        ("min", Type::Int | Type::I32 | Type::U8 | Type::U32 | Type::U64) => {
                            format!("({0} < {1} ? {0} : {1})", rendered[0], rendered[1])
                        }
                        ("min", Type::Float | Type::F32) => {
                            format!(
                                "nami_std_min((double)({}), (double)({}))",
                                rendered[0], rendered[1]
                            )
                        }
                        ("max", Type::Int | Type::I32 | Type::U8 | Type::U32 | Type::U64) => {
                            format!("({0} > {1} ? {0} : {1})", rendered[0], rendered[1])
                        }
                        ("max", Type::Float | Type::F32) => {
                            format!(
                                "nami_std_max((double)({}), (double)({}))",
                                rendered[0], rendered[1]
                            )
                        }
                        ("clamp", Type::Int | Type::I32 | Type::U8 | Type::U32 | Type::U64) => format!(
                            "({0} < {1} ? {1} : ({0} > {2} ? {2} : {0}))",
                            rendered[0], rendered[1], rendered[2]
                        ),
                        ("clamp", Type::Float | Type::F32) => format!(
                            "nami_std_clamp((double)({}), (double)({}), (double)({}))",
                            rendered[0], rendered[1], rendered[2]
                        ),
                        _ => format!("nami_std_{name}({})", rendered.join(", ")),
                    };
                    return Ok(expr_c);
                }
                let call_name = if self.extern_fns.contains_key(name) {
                    format!("nami_ext_{name}")
                } else {
                    c_fn_name_with_std(name, &self.imported_std)
                };
                Ok(format!("{call_name}({})", rendered.join(", ")))
            }
            ExprKind::Member { object, property } => {
                let obj_ty = self.infer_expr(object);
                if obj_ty == Type::String
                    && property == "length"
                    && let ExprKind::Ident(ref id) = object.kind
                    && let Some((_, sv_len)) = self.sv_views.get(id)
                {
                    return Ok(sv_len.clone());
                }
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
                let (inner, is_weak) = match obj_ty.clone() {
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
                let obj_c = if self.allow_temp_hoist
                    && !matches!(object.kind, ExprKind::Ident(_))
                    && !is_borrowed_expr(object)
                {
                    let raw_obj_c = self.emit_expr(object)?;
                    let obj_ty_c = c_type_name(&obj_ty)?;
                    let tmp = self.next_tmp("optm");
                    self.write_indent();
                    writeln!(self.out, "{obj_ty_c} {tmp} = {raw_obj_c};").unwrap();
                    if self.type_has_heap(&obj_ty) {
                        self.pending_temp_releases.push((tmp.clone(), obj_ty.clone()));
                    }
                    tmp
                } else {
                    self.emit_expr(object)?
                };
                let inner_is_ref = matches!(inner.as_ref(), Type::Named(n) if self.ref_types.contains(n));
                let obj_is_niche = !is_weak
                    && matches!(
                        inner.as_ref(),
                        Type::Named(n) if self.ref_types.contains(n) && n != "JsonValue"
                    );
                let opt_is_niche = self.is_niche_opt(&opt_ty);
                let cond = if is_weak {
                    format!("{obj_c}.ptr != NULL && {obj_c}.ptr->strong_rc > 0")
                } else if obj_is_niche {
                    format!("{obj_c} != NULL")
                } else {
                    format!("{obj_c}.has_value")
                };
                let access = if is_weak {
                    format!("{obj_c}.ptr->{property}")
                } else if obj_is_niche {
                    format!("{obj_c}->{property}")
                } else if inner_is_ref {
                    format!("{obj_c}.value->{property}")
                } else {
                    format!("{obj_c}.value.{property}")
                };
                let none_val = if matches!(opt_ty, Type::Weak(_)) {
                    format!("({opt_c}){{ .ptr = NULL }}")
                } else if opt_is_niche {
                    "NULL".to_string()
                } else {
                    format!("({opt_c}){{ .has_value = false }}")
                };
                if already_nullable || opt_is_niche {
                    Ok(format!("({cond} ? {access} : {none_val})"))
                } else {
                    Ok(format!(
                        "({cond} ? ({opt_c}){{ .has_value = true, .value = {access} }} : {none_val})"
                    ))
                }
            }
            ExprKind::Closure {
                params,
                return_type,
                body,
            } => self.emit_closure(params, return_type.as_ref(), body),
            ExprKind::Await { expr: inner } => {
                let inner_ty = self.infer_expr(inner);
                let is_lvalue = matches!(inner.kind, ExprKind::Ident(_));
                let inner_c = self.emit_expr(inner)?;
                match inner_ty {
                    Type::Promise(val_ty) => match *val_ty {
                        Type::Void => {
                            if is_lvalue {
                                Ok(format!("nami_await_void(&{inner_c})"))
                            } else {
                                Ok(format!("nami_await_void_once({inner_c})"))
                            }
                        }
                        Type::Tuple(ref elems)
                            if elems.len() == 2
                                && elems[0] == Type::String
                                && matches!(&elems[1], Type::Nullable(e) if **e == Type::Error) =>
                        {
                            if is_lvalue {
                                Ok(format!("nami_await_read_file(&{inner_c})"))
                            } else {
                                Ok(format!("nami_await_read_file_once({inner_c})"))
                            }
                        }
                        _ => Ok(format!("({inner_c}).value")),
                    },
                    other => Err(CodegenError {
                        message: format!("await codegen expected Promise<T>, got `{other}`"),
                    }),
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
            ExprKind::UInt(_) => Type::U64,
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
                UnaryOp::Neg | UnaryOp::BitNot => self.infer_expr(inner),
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
            ExprKind::JsonDecode { target_type, .. } => Type::Tuple(vec![
                resolve_type(target_type),
                Type::Nullable(Box::new(Type::Error)),
            ]),
            ExprKind::Call { callee, args } => {
                if let ExprKind::Member { object, property } = &callee.kind
                    && let ExprKind::Ident(ns) = &object.kind
                    && let Some(mod_path) = self.std_namespaces.get(ns)
                {
                    if mod_path == "std/math"
                        && matches!(property.as_str(), "abs" | "min" | "max" | "clamp")
                        && !args.is_empty()
                    {
                        return self.infer_expr(&args[0]);
                    }
                    if let Some(module) = nami_types::stdlib::resolve_std_module(mod_path)
                        && let Some((_, sig)) = module
                            .functions
                            .iter()
                            .find(|(n, _)| *n == property.as_str())
                    {
                        return sig.return_type.clone();
                    }
                }
                if let ExprKind::Ident(ref name) = callee.kind
                    && matches!(name.as_str(), "abs" | "min" | "max" | "clamp")
                    && self.imported_std.get(name).map(String::as_str) == Some("std/math")
                    && !args.is_empty()
                {
                    return self.infer_expr(&args[0]);
                }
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
                            "trim" | "toUpper" | "toLower" | "replace" | "slice" => {
                                return Type::String;
                            }
                            "includes" | "startsWith" | "endsWith" => return Type::Bool,
                            "split" | "chars" => return Type::Array(Box::new(Type::String)),
                            "charCount" | "indexOf" => return Type::Int,
                            "codePointAt" => return Type::Nullable(Box::new(Type::Int)),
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
                            "toI32" => return Type::I32,
                            "toU8" => return Type::U8,
                            "toU32" => return Type::U32,
                            "toU64" => return Type::U64,
                            "toF32" => return Type::F32,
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
                    if let Some(Type::Fn(_, ret_ty)) = self.lookup(name) {
                        return *ret_ty;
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
            ExprKind::Await { expr: inner } => match self.infer_expr(inner) {
                Type::Promise(val_ty) => *val_ty,
                _ => Type::Unknown,
            },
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
                let Some(first_arm) = arms.first() else {
                    return Type::Unknown;
                };
                match (&subj_ty, &first_arm.pattern) {
                    (
                        Type::Named(union_name),
                        SwitchPattern::Variant {
                            tag_value,
                            bindings,
                            ..
                        },
                    ) => {
                        let Some(union_info) = self.unions.get(union_name) else {
                            return Type::Unknown;
                        };
                        let Some(variant) = union_info
                            .variants
                            .iter()
                            .find(|v| &v.tag_value == tag_value)
                        else {
                            return Type::Unknown;
                        };
                        let mut temp = Vec::with_capacity(bindings.len());
                        for b_name in bindings {
                            if let Some((_, fty)) = variant.fields.iter().find(|(n, _)| n == b_name)
                            {
                                temp.push((b_name.clone(), fty.clone()));
                            }
                        }
                        self.infer_expr_with_bindings(&first_arm.body, &temp)
                    }
                    _ => self.infer_expr(&first_arm.body),
                }
            }
            ExprKind::Closure {
                params,
                return_type,
                body,
            } => {
                let p_tys: Vec<Type> = params.iter().map(|p| resolve_type(&p.ty)).collect();
                let ret = return_type
                    .as_ref()
                    .map(resolve_type)
                    .unwrap_or_else(|| self.infer_closure_return(params, body));
                Type::Fn(p_tys, Box::new(ret))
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
                UnaryOp::Neg | UnaryOp::BitNot => self.infer_expr_with_bindings(inner, extra),
                UnaryOp::Not => Type::Bool,
            },
            ExprKind::Template(_) | ExprKind::String(_) => Type::String,
            _ => self.infer_expr(expr),
        }
    }

    pub(super) fn infer_closure_return(
        &self,
        params: &[nami_parser::ast::Param],
        body: &Block,
    ) -> Type {
        let bindings: Vec<(String, Type)> = params
            .iter()
            .map(|p| (p.name.clone(), resolve_type(&p.ty)))
            .collect();
        self.find_return_type_in_block(body, &bindings)
            .unwrap_or(Type::Void)
    }

    fn find_return_type_in_block(
        &self,
        block: &Block,
        bindings: &[(String, Type)],
    ) -> Option<Type> {
        let mut local_bindings = bindings.to_vec();
        for stmt in &block.stmts {
            match stmt {
                Stmt::Return { value: Some(e), .. } => {
                    return Some(self.infer_expr_with_bindings(e, &local_bindings));
                }
                Stmt::Return { value: None, .. } => return Some(Type::Void),
                Stmt::VarDecl {
                    pattern: BindingPattern::Ident(n),
                    ty,
                    value,
                    ..
                } => {
                    let vty = ty
                        .as_ref()
                        .map(resolve_type)
                        .unwrap_or_else(|| self.infer_expr_with_bindings(value, &local_bindings));
                    local_bindings.push((n.clone(), vty));
                }
                Stmt::If {
                    then_block,
                    else_branch,
                    ..
                } => {
                    if let Some(t) = self.find_return_type_in_block(then_block, &local_bindings) {
                        return Some(t);
                    }
                    match else_branch {
                        Some(ElseBranch::Block(b)) => {
                            if let Some(t) = self.find_return_type_in_block(b, &local_bindings) {
                                return Some(t);
                            }
                        }
                        Some(ElseBranch::If(s)) => {
                            if let Stmt::If { then_block: tb, .. } = s.as_ref()
                                && let Some(t) = self.find_return_type_in_block(tb, &local_bindings)
                            {
                                return Some(t);
                            }
                        }
                        None => {}
                    }
                }
                _ => {}
            }
        }
        None
    }

    fn emit_closure(
        &mut self,
        params: &[nami_parser::ast::Param],
        return_type: Option<&nami_parser::ast::TypeExpr>,
        body: &Block,
    ) -> Result<String, CodegenError> {
        let param_tys: Vec<Type> = params.iter().map(|p| resolve_type(&p.ty)).collect();
        let ret_ty = return_type
            .map(resolve_type)
            .unwrap_or_else(|| self.infer_closure_return(params, body));
        for pt in &param_tys {
            self.register_fn_types_in_type(pt)?;
        }
        self.register_fn_types_in_type(&ret_ty)?;
        let fn_c_name = self.ensure_fn_type(&param_tys, &ret_ty)?;

        let id = self.closure_counter;
        self.closure_counter += 1;
        let fn_ident = format!("_nami_clos_fn_{id}");
        let env_ident = format!("_nami_clos_env_{id}");
        let drop_ident = format!("_nami_clos_drop_{id}");

        let mut locals: HashSet<String> = params.iter().map(|p| p.name.clone()).collect();
        let mut captures: Vec<(String, Type)> = Vec::new();
        let mut cap_seen: HashSet<String> = HashSet::new();
        self.collect_free_vars_block(body, &mut locals, &mut cap_seen, &mut captures);

        // Emit env struct + drop helper if capturing anything
        if !captures.is_empty() {
            let mut fields = vec!["int64_t rc;".to_string()];
            for (cname, cty) in &captures {
                fields.push(format!("{} {cname};", c_type_name(cty)?));
            }
            writeln!(
                self.closure_buf,
                "typedef struct {{ {} }} {env_ident};",
                fields.join(" ")
            )
            .unwrap();
            let mut drops = Vec::new();
            for (cname, cty) in &captures {
                if let Some(rel) = self.release_stmt_for_type(cty, &format!("_e->{cname}"))? {
                    drops.push(rel);
                }
            }
            if !drops.is_empty() {
                writeln!(
                    self.closure_buf,
                    "static void {drop_ident}(void* _env) {{ {env_ident}* _e = ({env_ident}*)_env; {} }}",
                    drops.join(" ")
                )
                .unwrap();
            }
        }

        // Save generator state and emit closure function body into `closure_buf`
        let saved_out = std::mem::take(&mut self.out);
        let saved_indent = self.indent;
        let saved_scopes = std::mem::take(&mut self.scopes);
        let saved_owned = std::mem::take(&mut self.owned_scopes);
        let saved_narrow = std::mem::take(&mut self.narrowed_non_null);
        let saved_in_main = self.in_main;
        let saved_in_test = self.in_test_fn;
        let saved_self_ptr = self.self_is_ptr;
        let saved_ret = std::mem::replace(&mut self.current_return_ty, ret_ty.clone());
        let saved_loop_arc = std::mem::take(&mut self.loop_arc_markers);
        let saved_loop_cont = std::mem::take(&mut self.loop_continue_labels);

        self.in_main = false;
        self.in_test_fn = false;
        self.self_is_ptr = false;
        self.indent = 1;
        self.push_scope();

        let c_ret = c_type_name(&ret_ty)?;
        let mut c_params = vec!["void* _env".to_string()];
        for (p, pty) in params.iter().zip(param_tys.iter()) {
            c_params.push(format!("{} {}", c_type_name(pty)?, p.name));
            self.define(p.name.clone(), pty.clone());
        }
        writeln!(
            self.out,
            "static {c_ret} {fn_ident}({}) {{",
            c_params.join(", ")
        )
        .unwrap();
        if !captures.is_empty() {
            writeln!(
                self.out,
                "    const {env_ident}* _e = (const {env_ident}*)_env;"
            )
            .unwrap();
            for (cname, cty) in &captures {
                writeln!(
                    self.out,
                    "    const {} {cname} = _e->{cname};",
                    c_type_name(cty)?
                )
                .unwrap();
                self.define(cname.clone(), cty.clone());
            }
        } else {
            writeln!(self.out, "    (void)_env;").unwrap();
        }
        let always_returns = self.emit_block_stmts(body)?;
        if !always_returns {
            self.emit_top_scope_releases();
        }
        writeln!(self.out, "}}").unwrap();

        let emitted_fn = std::mem::take(&mut self.out);
        self.closure_buf.push_str(&emitted_fn);

        // Restore generator state
        self.out = saved_out;
        self.indent = saved_indent;
        self.scopes = saved_scopes;
        self.owned_scopes = saved_owned;
        self.narrowed_non_null = saved_narrow;
        self.in_main = saved_in_main;
        self.in_test_fn = saved_in_test;
        self.self_is_ptr = saved_self_ptr;
        self.current_return_ty = saved_ret;
        self.loop_arc_markers = saved_loop_arc;
        self.loop_continue_labels = saved_loop_cont;

        if captures.is_empty() {
            return Ok(format!(
                "({fn_c_name}){{ .call = {fn_ident}, .env = NULL, .drop = NULL }}"
            ));
        }
        let env_ptr = self.next_tmp("cenv");
        self.write_indent();
        writeln!(
            self.out,
            "{env_ident}* {env_ptr} = ({env_ident}*)malloc(sizeof({env_ident}));"
        )
        .unwrap();
        self.write_indent();
        writeln!(
            self.out,
            "if (!{env_ptr}) {{ fprintf(stderr, \"panic: out of memory\\n\"); exit(1); }}"
        )
        .unwrap();
        self.write_indent();
        writeln!(self.out, "{env_ptr}->rc = 1;").unwrap();
        writeln!(self.out, "#ifdef NAMI_ARC_DEBUG").unwrap();
        self.write_indent();
        writeln!(self.out, "nami_arc_live++;").unwrap();
        writeln!(self.out, "#endif").unwrap();
        let mut has_drop = false;
        for (cname, cty) in &captures {
            let init_expr = if self.type_has_heap(cty) {
                has_drop = true;
                self.retain_expr_for_type(cty, cname)?
            } else {
                cname.clone()
            };
            self.write_indent();
            writeln!(self.out, "{env_ptr}->{cname} = {init_expr};").unwrap();
        }
        let drop_ref = if has_drop {
            drop_ident.as_str()
        } else {
            "NULL"
        };
        Ok(format!(
            "({fn_c_name}){{ .call = {fn_ident}, .env = {env_ptr}, .drop = {drop_ref} }}"
        ))
    }

    fn collect_free_vars_block(
        &self,
        block: &Block,
        locals: &mut HashSet<String>,
        seen: &mut HashSet<String>,
        out: &mut Vec<(String, Type)>,
    ) {
        for stmt in &block.stmts {
            self.collect_free_vars_stmt(stmt, locals, seen, out);
        }
    }

    fn collect_free_vars_stmt(
        &self,
        stmt: &Stmt,
        locals: &mut HashSet<String>,
        seen: &mut HashSet<String>,
        out: &mut Vec<(String, Type)>,
    ) {
        match stmt {
            Stmt::VarDecl { pattern, value, .. } => {
                self.collect_free_vars_expr(value, locals, seen, out);
                match pattern {
                    BindingPattern::Ident(n) => {
                        locals.insert(n.clone());
                    }
                    BindingPattern::Tuple(ns) => {
                        for n in ns {
                            locals.insert(n.clone());
                        }
                    }
                }
            }
            Stmt::Assign { target, value, .. } => {
                self.collect_free_vars_expr(target, locals, seen, out);
                self.collect_free_vars_expr(value, locals, seen, out);
            }
            Stmt::Return { value: Some(e), .. } | Stmt::Expr(e) => {
                self.collect_free_vars_expr(e, locals, seen, out);
            }
            Stmt::If {
                condition,
                then_block,
                else_branch,
                ..
            } => {
                self.collect_free_vars_expr(condition, locals, seen, out);
                let mut then_locals = locals.clone();
                self.collect_free_vars_block(then_block, &mut then_locals, seen, out);
                match else_branch {
                    Some(ElseBranch::Block(b)) => {
                        let mut else_locals = locals.clone();
                        self.collect_free_vars_block(b, &mut else_locals, seen, out);
                    }
                    Some(ElseBranch::If(s)) => {
                        let mut else_locals = locals.clone();
                        self.collect_free_vars_stmt(s, &mut else_locals, seen, out);
                    }
                    None => {}
                }
            }
            Stmt::While {
                condition, body, ..
            } => {
                self.collect_free_vars_expr(condition, locals, seen, out);
                let mut inner = locals.clone();
                self.collect_free_vars_block(body, &mut inner, seen, out);
            }
            Stmt::ForOf {
                binding,
                iterable,
                body,
                ..
            } => {
                self.collect_free_vars_expr(iterable, locals, seen, out);
                let mut inner = locals.clone();
                inner.insert(binding.clone());
                self.collect_free_vars_block(body, &mut inner, seen, out);
            }
            Stmt::ForClassic {
                init,
                condition,
                update,
                body,
                ..
            } => {
                let mut inner = locals.clone();
                if let Some(i) = init {
                    self.collect_free_vars_stmt(i, &mut inner, seen, out);
                }
                if let Some(c) = condition {
                    self.collect_free_vars_expr(c, &inner, seen, out);
                }
                self.collect_free_vars_block(body, &mut inner, seen, out);
                if let Some(u) = update {
                    self.collect_free_vars_stmt(u, &mut inner, seen, out);
                }
            }
            Stmt::Return { value: None, .. } | Stmt::Break { .. } | Stmt::Continue { .. } => {}
            Stmt::Arena { body, .. } => {
                let mut inner = locals.clone();
                self.collect_free_vars_block(body, &mut inner, seen, out);
            }
        }
    }

    fn collect_free_vars_expr(
        &self,
        expr: &Expr,
        locals: &HashSet<String>,
        seen: &mut HashSet<String>,
        out: &mut Vec<(String, Type)>,
    ) {
        match &expr.kind {
            ExprKind::Ident(name) => {
                if !locals.contains(name)
                    && !self.fn_returns.contains_key(name)
                    && let Some(ty) = self.lookup(name)
                    && seen.insert(name.clone())
                {
                    out.push((name.clone(), ty.clone()));
                }
            }
            ExprKind::Template(parts) => {
                for p in parts {
                    if let TemplatePart::Expr { expr: e, .. } = p {
                        self.collect_free_vars_expr(e, locals, seen, out);
                    }
                }
            }
            ExprKind::Tuple(elems) => {
                for e in elems {
                    self.collect_free_vars_expr(e, locals, seen, out);
                }
            }
            ExprKind::ObjectLit(entries) => {
                for (_, e) in entries {
                    self.collect_free_vars_expr(e, locals, seen, out);
                }
            }
            ExprKind::Unary { expr: inner, .. }
            | ExprKind::Try { expr: inner }
            | ExprKind::Await { expr: inner } => {
                self.collect_free_vars_expr(inner, locals, seen, out);
            }
            ExprKind::Binary { left, right, .. } => {
                self.collect_free_vars_expr(left, locals, seen, out);
                self.collect_free_vars_expr(right, locals, seen, out);
            }
            ExprKind::JsonDecode { arg, .. } => {
                self.collect_free_vars_expr(arg, locals, seen, out);
            }
            ExprKind::Call { callee, args } => {
                self.collect_free_vars_expr(callee, locals, seen, out);
                for a in args {
                    self.collect_free_vars_expr(a, locals, seen, out);
                }
            }
            ExprKind::Member { object, .. } | ExprKind::OptionalMember { object, .. } => {
                self.collect_free_vars_expr(object, locals, seen, out);
            }
            ExprKind::Index { object, index } => {
                self.collect_free_vars_expr(object, locals, seen, out);
                self.collect_free_vars_expr(index, locals, seen, out);
            }
            ExprKind::Arrow { param, body } => {
                let mut inner = locals.clone();
                inner.insert(param.clone());
                self.collect_free_vars_expr(body, &inner, seen, out);
            }
            ExprKind::Closure { params, body, .. } => {
                let mut inner = locals.clone();
                for p in params {
                    inner.insert(p.name.clone());
                }
                self.collect_free_vars_block(body, &mut inner, seen, out);
            }
            ExprKind::Switch { subject, arms } => {
                self.collect_free_vars_expr(subject, locals, seen, out);
                for arm in arms {
                    let mut inner = locals.clone();
                    if let SwitchPattern::Variant { bindings, .. } = &arm.pattern {
                        for b in bindings {
                            inner.insert(b.clone());
                        }
                    }
                    self.collect_free_vars_expr(&arm.body, &inner, seen, out);
                }
            }
            ExprKind::Int(_)
            | ExprKind::UInt(_)
            | ExprKind::Float(_)
            | ExprKind::Bool(_)
            | ExprKind::String(_)
            | ExprKind::Null => {}
        }
    }
}
