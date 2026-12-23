use std::fmt::Write;

use super::*;

fn json_c_key(ty: &Type) -> String {
    match ty {
        Type::Int => "int".to_string(),
        Type::I32 => "i32".to_string(),
        Type::U8 => "u8".to_string(),
        Type::Float => "float".to_string(),
        Type::F32 => "f32".to_string(),
        Type::Bool => "bool".to_string(),
        Type::String => "string".to_string(),
        Type::Nullable(inner) => format!("opt_{}", json_c_key(inner)),
        Type::Array(inner) => format!("arr_{}", json_c_key(inner)),
        Type::Map(k, v) => format!("map_{}_{}", json_c_key(k), json_c_key(v)),
        Type::Named(n) => n.clone(),
        _ => type_key(ty)
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect(),
    }
}

pub(super) fn collect_json_decode_types(program: &Program, out: &mut Vec<Type>) {
    fn walk_block(block: &Block, out: &mut Vec<Type>) {
        for stmt in &block.stmts {
            walk_stmt(stmt, out);
        }
    }
    fn walk_stmt(stmt: &Stmt, out: &mut Vec<Type>) {
        match stmt {
            Stmt::VarDecl { value, .. } => walk_expr(value, out),
            Stmt::Assign { target, value, .. } => {
                walk_expr(target, out);
                walk_expr(value, out);
            }
            Stmt::Return { value: Some(v), .. } => walk_expr(v, out),
            Stmt::Expr(e) => walk_expr(e, out),
            Stmt::If {
                condition,
                then_block,
                else_branch,
                ..
            } => {
                walk_expr(condition, out);
                walk_block(then_block, out);
                match else_branch {
                    Some(ElseBranch::Block(b)) => walk_block(b, out),
                    Some(ElseBranch::If(s)) => walk_stmt(s, out),
                    None => {}
                }
            }
            Stmt::While {
                condition, body, ..
            } => {
                walk_expr(condition, out);
                walk_block(body, out);
            }
            Stmt::ForOf { iterable, body, .. } => {
                walk_expr(iterable, out);
                walk_block(body, out);
            }
            Stmt::ForClassic {
                init,
                condition,
                update,
                body,
                ..
            } => {
                if let Some(i) = init {
                    walk_stmt(i, out);
                }
                if let Some(c) = condition {
                    walk_expr(c, out);
                }
                if let Some(u) = update {
                    walk_stmt(u, out);
                }
                walk_block(body, out);
            }
            _ => {}
        }
    }
    fn walk_expr(expr: &Expr, out: &mut Vec<Type>) {
        match &expr.kind {
            ExprKind::JsonDecode { target_type, arg } => {
                out.push(resolve_type(target_type));
                walk_expr(arg, out);
            }
            ExprKind::Call { callee, args } => {
                walk_expr(callee, out);
                for a in args {
                    walk_expr(a, out);
                }
            }
            ExprKind::Unary { expr: inner, .. }
            | ExprKind::Try { expr: inner }
            | ExprKind::Await { expr: inner } => walk_expr(inner, out),
            ExprKind::Binary { left, right, .. } => {
                walk_expr(left, out);
                walk_expr(right, out);
            }
            ExprKind::Member { object, .. } | ExprKind::OptionalMember { object, .. } => {
                walk_expr(object, out)
            }
            ExprKind::Index { object, index } => {
                walk_expr(object, out);
                walk_expr(index, out);
            }
            ExprKind::Tuple(elems) => {
                for e in elems {
                    walk_expr(e, out);
                }
            }
            ExprKind::ObjectLit(entries) => {
                for (_, v) in entries {
                    walk_expr(v, out);
                }
            }
            ExprKind::Switch { subject, arms } => {
                walk_expr(subject, out);
                for a in arms {
                    walk_expr(&a.body, out);
                }
            }
            ExprKind::Arrow { body, .. } => walk_expr(body, out),
            _ => {}
        }
    }
    for item in &program.items {
        match item {
            Item::Function(f) => walk_block(&f.body, out),
            Item::TestDecl(td) => walk_block(&td.body, out),
            _ => {}
        }
    }
}

impl CGenerator {
    pub(super) fn ensure_json_serde_prelude(&mut self) {
        if self.json_serde_prelude_emitted {
            return;
        }
        self.json_serde_prelude_emitted = true;
        let code = r#"
/* ===== std/json direct serde helpers (decodeJSON<T> / encodeJSON) ===== */
#ifndef NAMI_JSON_TAGS_DEFINED
#define NAMI_JSON_TAGS_DEFINED
enum {
    NAMI_JSON_NULL = 0,
    NAMI_JSON_BOOL = 1,
    NAMI_JSON_INT = 2,
    NAMI_JSON_FLOAT = 3,
    NAMI_JSON_STRING = 4,
    NAMI_JSON_ARRAY = 5,
    NAMI_JSON_OBJECT = 6
};
#endif
static void nami_js_sb_append(char** buf, size_t* len, size_t* cap, const char* data, size_t n) {
    if (*len + n + 1 > *cap) {
        size_t ncap = (*cap == 0) ? 128 : *cap;
        while (ncap < *len + n + 1) ncap *= 2;
        char* nb = (char*)realloc(*buf, ncap);
        if (!nb) { fprintf(stderr, "panic: out of memory\n"); exit(1); }
        *buf = nb;
        *cap = ncap;
    }
    if (n > 0) memcpy(*buf + *len, data, n);
    *len += n;
    (*buf)[*len] = '\0';
}

static void nami_js_append_i64(char** buf, size_t* len, size_t* cap, int64_t val) {
    char tmp[32];
    char* p = tmp + sizeof(tmp);
    uint64_t u = (val < 0) ? (uint64_t)0 - (uint64_t)val : (uint64_t)val;
    do { *--p = (char)('0' + (u % 10)); u /= 10; } while (u);
    if (val < 0) *--p = '-';
    nami_js_sb_append(buf, len, cap, p, (size_t)((tmp + sizeof(tmp)) - p));
}

static void nami_js_append_cstr(char** buf, size_t* len, size_t* cap, const char* s) {
    nami_js_sb_append(buf, len, cap, s, strlen(s));
}

static void nami_js_append_escaped(char** buf, size_t* len, size_t* cap, nami_str_t s) {
    const unsigned char* p = (const unsigned char*)(s.ptr ? s.ptr : "");
    nami_js_sb_append(buf, len, cap, "\"", 1);
    for (; *p; p++) {
        switch (*p) {
            case '"':  nami_js_sb_append(buf, len, cap, "\\\"", 2); break;
            case '\\': nami_js_sb_append(buf, len, cap, "\\\\", 2); break;
            case '\b': nami_js_sb_append(buf, len, cap, "\\b", 2); break;
            case '\f': nami_js_sb_append(buf, len, cap, "\\f", 2); break;
            case '\n': nami_js_sb_append(buf, len, cap, "\\n", 2); break;
            case '\r': nami_js_sb_append(buf, len, cap, "\\r", 2); break;
            case '\t': nami_js_sb_append(buf, len, cap, "\\t", 2); break;
            default:
                if (*p < 0x20) {
                    char esc[8];
                    snprintf(esc, sizeof(esc), "\\u%04x", (unsigned)*p);
                    nami_js_sb_append(buf, len, cap, esc, 6);
                } else {
                    char ch = (char)*p;
                    nami_js_sb_append(buf, len, cap, &ch, 1);
                }
                break;
        }
    }
    nami_js_sb_append(buf, len, cap, "\"", 1);
}

static nami_str_t nami_js_finish_sb(char* buf, size_t len) {
    char* out = NULL;
    nami_str_t res = nami_str_alloc(len + 1, &out);
    if (out) {
        if (buf && len > 0) memcpy(out, buf, len);
        out[len] = '\0';
    }
    free(buf);
    return res;
}
"#;
        self.json_serde_buf.push_str(code);
        self.json_serde_buf.push('\n');
    }

    fn emit_json_from_val_helper(&mut self, ty: &Type) -> Result<String, CodegenError> {
        self.ensure_json_serde_prelude();
        let key = json_c_key(ty);
        let marker = format!("from_val:{key}");
        if self.json_decode_emitted.contains(&marker) {
            return Ok(format!("nami_json_from_val_{key}"));
        }
        self.json_decode_emitted.insert(marker);
        match ty {
            Type::Nullable(inner) | Type::Array(inner) => {
                let _ = self.emit_json_from_val_helper(inner)?;
            }
            Type::Map(k, v) if **k == Type::String => {
                let _ = self.emit_json_from_val_helper(v)?;
            }
            Type::Named(sname) => {
                if let Some(fields) = self.structs.get(sname).cloned() {
                    for (_, fty) in fields {
                        let _ = self.emit_json_from_val_helper(&fty)?;
                    }
                }
            }
            _ => {}
        }

        let c_ty = c_type_name(ty)?;
        let fn_name = format!("nami_json_from_val_{key}");
        let mut buf = String::new();
        writeln!(
            buf,
            "static bool {fn_name}(JsonValue v, {c_ty}* out, const char** err) {{"
        )
        .unwrap();
        match ty {
            Type::Int | Type::I32 | Type::U8 => {
                let cast = match ty {
                    Type::I32 => "(int32_t)",
                    Type::U8 => "(uint8_t)",
                    _ => "",
                };
                writeln!(
                    buf,
                    "    nami_opt_int_t oi = JsonValue_asInt(v); if (!oi.has_value) {{ *err = \"expected JSON integer\"; return false; }} *out = {cast}oi.value; return true;"
                )
                .unwrap();
            }
            Type::Float | Type::F32 => {
                let cast = if *ty == Type::F32 { "(float)" } else { "" };
                writeln!(
                    buf,
                    "    nami_opt_float_t of = JsonValue_asFloat(v); if (!of.has_value) {{ *err = \"expected JSON number\"; return false; }} *out = {cast}of.value; return true;"
                )
                .unwrap();
            }
            Type::Bool => {
                writeln!(
                    buf,
                    "    nami_opt_bool_t ob = JsonValue_asBool(v); if (!ob.has_value) {{ *err = \"expected JSON boolean\"; return false; }} *out = ob.value; return true;"
                )
                .unwrap();
            }
            Type::String => {
                writeln!(
                    buf,
                    "    nami_opt_string_t os = JsonValue_asString(v); if (!os.has_value) {{ *err = \"expected JSON string\"; return false; }} *out = nami_str_retain(os.value); return true;"
                )
                .unwrap();
            }
            Type::Nullable(inner) => {
                let inner_key = json_c_key(inner);
                let inner_c = c_type_name(inner)?;
                writeln!(
                    buf,
                    "    if (JsonValue_isNull(v)) {{ *out = ({c_ty}){{ .has_value = false }}; return true; }}"
                )
                .unwrap();
                writeln!(
                    buf,
                    "    {inner_c} inner = ({inner_c}){{0}}; if (!nami_json_from_val_{inner_key}(v, &inner, err)) return false; *out = ({c_ty}){{ .has_value = true, .value = inner }}; return true;"
                )
                .unwrap();
            }
            Type::Array(inner) => {
                let inner_key = json_c_key(inner);
                let inner_c = c_type_name(inner)?;
                writeln!(
                    buf,
                    "    if (!v || v->tag != NAMI_JSON_ARRAY) {{ *err = \"expected JSON array\"; return false; }}"
                )
                .unwrap();
                writeln!(
                    buf,
                    "    {c_ty} arr = ({c_ty}){{ .data = NULL, .length = 0, .cap = 0, .heap = false }};"
                )
                .unwrap();
                writeln!(buf, "    for (int64_t i = 0; i < v->length; i++) {{").unwrap();
                writeln!(
                    buf,
                    "        {inner_c} item = ({inner_c}){{0}}; if (!nami_json_from_val_{inner_key}(v->data.arr.items[i], &item, err)) {{ return false; }} {c_ty}_push(&arr, item);"
                )
                .unwrap();
                if matches!(inner.as_ref(), Type::String) {
                    writeln!(buf, "        nami_str_release(item);").unwrap();
                }
                writeln!(buf, "    }} *out = arr; return true;").unwrap();
            }
            Type::Map(k, v) if **k == Type::String => {
                let v_key = json_c_key(v);
                let v_c = c_type_name(v)?;
                writeln!(
                    buf,
                    "    if (!v || v->tag != NAMI_JSON_OBJECT) {{ *err = \"expected JSON object\"; return false; }}"
                )
                .unwrap();
                writeln!(
                    buf,
                    "    {c_ty} m = ({c_ty}){{ .entries = NULL, .length = 0, .cap = 0 }};"
                )
                .unwrap();
                writeln!(buf, "    for (int64_t i = 0; i < v->length; i++) {{").unwrap();
                writeln!(
                    buf,
                    "        {v_c} mv = ({v_c}){{0}}; if (!nami_json_from_val_{v_key}(v->data.obj.vals[i], &mv, err)) {{ return false; }} {c_ty}_set(&m, v->data.obj.keys[i], mv);"
                )
                .unwrap();
                if matches!(v.as_ref(), Type::String) {
                    writeln!(buf, "        nami_str_release(mv);").unwrap();
                }
                writeln!(buf, "    }} *out = m; return true;").unwrap();
            }
            Type::Named(sname) => {
                if let Some(fields) = self.structs.get(sname).cloned() {
                    writeln!(
                        buf,
                        "    if (!v || v->tag != NAMI_JSON_OBJECT) {{ *err = \"expected JSON object for {sname}\"; return false; }}"
                    )
                    .unwrap();
                    writeln!(buf, "    {c_ty} obj = ({c_ty}){{0}};").unwrap();
                    for (fname, fty) in &fields {
                        let fkey = json_c_key(fty);
                        let is_opt = matches!(fty, Type::Nullable(_));
                        writeln!(
                            buf,
                            "    {{ nami_opt_JsonValue_t fv = JsonValue_get(v, nami_str_lit(\"{fname}\"));"
                        )
                        .unwrap();
                        if is_opt {
                            writeln!(
                                buf,
                                "      if (!fv.has_value || JsonValue_isNull(fv.value)) {{ obj.{fname}.has_value = false; }} else if (!nami_json_from_val_{fkey}(fv.value, &obj.{fname}, err)) {{ return false; }} }}"
                            )
                            .unwrap();
                        } else {
                            writeln!(
                                buf,
                                "      if (!fv.has_value) {{ *err = \"missing required field '{fname}'\"; return false; }} if (!nami_json_from_val_{fkey}(fv.value, &obj.{fname}, err)) {{ return false; }} }}"
                            )
                            .unwrap();
                        }
                    }
                    writeln!(buf, "    *out = obj; return true;").unwrap();
                } else {
                    writeln!(
                        buf,
                        "    (void)v; (void)out; *err = \"unsupported type for decodeJSON\"; return false;"
                    )
                    .unwrap();
                }
            }
            _ => {
                writeln!(
                    buf,
                    "    (void)v; (void)out; *err = \"unsupported type for decodeJSON\"; return false;"
                )
                .unwrap();
            }
        }
        writeln!(buf, "}}\n").unwrap();
        self.json_serde_buf.push_str(&buf);
        Ok(fn_name)
    }

    pub(super) fn emit_json_decode_helper(&mut self, ty: &Type) -> Result<String, CodegenError> {
        let key = json_c_key(ty);
        let wrapper_marker = format!("decode:{key}");
        if self.json_decode_emitted.contains(&wrapper_marker) {
            return Ok(format!("nami_json_decode_{key}"));
        }
        let from_val = self.emit_json_from_val_helper(ty)?;
        self.json_decode_emitted.insert(wrapper_marker);

        let c_ty = c_type_name(ty)?;
        let tup_ty = Type::Tuple(vec![ty.clone(), Type::Nullable(Box::new(Type::Error))]);
        let tup_c = c_type_name(&tup_ty)?;
        let mut buf = String::new();
        writeln!(
            buf,
            "static inline {tup_c} nami_json_decode_{key}(nami_str_t raw) {{"
        )
        .unwrap();
        writeln!(
            buf,
            "    nami_tuple_JsonValue_opt_error_t p = parseJSON(raw);"
        )
        .unwrap();
        writeln!(buf, "    {c_ty} out = ({c_ty}){{0}};").unwrap();
        writeln!(
            buf,
            "    if (p.v1.has_value) {{ return ({tup_c}){{ .v0 = out, .v1 = p.v1 }}; }}"
        )
        .unwrap();
        writeln!(buf, "    const char* em = NULL;").unwrap();
        writeln!(buf, "    bool ok = {from_val}(p.v0, &out, &em);").unwrap();
        writeln!(buf, "    JsonValue_release(&p.v0);").unwrap();
        writeln!(
            buf,
            "    if (!ok) {{ const char* m = em ? em : \"JSON decode failed\"; return ({tup_c}){{ .v0 = ({c_ty}){{0}}, .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = nami_str_lit(m) }} }} }}; }}"
        )
        .unwrap();
        writeln!(
            buf,
            "    return ({tup_c}){{ .v0 = out, .v1 = (nami_opt_error_t){{ .has_value = false }} }};"
        )
        .unwrap();
        writeln!(buf, "}}\n").unwrap();
        self.json_serde_buf.push_str(&buf);
        Ok(format!("nami_json_decode_{key}"))
    }

    pub(super) fn emit_json_encode_helper(&mut self, ty: &Type) -> Result<String, CodegenError> {
        self.ensure_json_serde_prelude();
        let key = json_c_key(ty);
        if self.json_encode_emitted.contains(&key) {
            return Ok(format!("nami_json_encode_{key}"));
        }
        self.json_encode_emitted.insert(key.clone());
        match ty {
            Type::Nullable(inner) | Type::Array(inner) => {
                let _ = self.emit_json_encode_helper(inner)?;
            }
            Type::Map(k, v) if **k == Type::String => {
                let _ = self.emit_json_encode_helper(v)?;
            }
            Type::Named(sname) => {
                if let Some(fields) = self.structs.get(sname).cloned() {
                    for (_, fty) in fields {
                        let _ = self.emit_json_encode_helper(&fty)?;
                    }
                }
            }
            _ => {}
        }

        let c_ty = c_type_name(ty)?;
        let fn_name = format!("nami_json_append_{key}");
        let mut buf = String::new();
        writeln!(
            buf,
            "static void {fn_name}(char** buf, size_t* len, size_t* cap, {c_ty} v) {{"
        )
        .unwrap();
        match ty {
            Type::Int | Type::I32 | Type::U8 => {
                writeln!(
                    buf,
                    "    nami_js_append_i64(buf, len, cap, (int64_t)v);"
                )
                .unwrap();
            }
            Type::Float | Type::F32 => {
                writeln!(
                    buf,
                    "    char tmp[64]; snprintf(tmp, sizeof(tmp), \"%.15g\", (double)v); nami_js_append_cstr(buf, len, cap, tmp);"
                )
                .unwrap();
            }
            Type::Bool => {
                writeln!(
                    buf,
                    "    nami_js_append_cstr(buf, len, cap, v ? \"true\" : \"false\");"
                )
                .unwrap();
            }
            Type::String => {
                writeln!(buf, "    nami_js_append_escaped(buf, len, cap, v);").unwrap();
            }
            Type::Nullable(inner) => {
                let inner_key = json_c_key(inner);
                writeln!(
                    buf,
                    "    if (!v.has_value) {{ nami_js_append_cstr(buf, len, cap, \"null\"); }} else {{ nami_json_append_{inner_key}(buf, len, cap, v.value); }}"
                )
                .unwrap();
            }
            Type::Array(inner) => {
                let inner_key = json_c_key(inner);
                writeln!(buf, "    nami_js_sb_append(buf, len, cap, \"[\", 1);").unwrap();
                writeln!(
                    buf,
                    "    for (int64_t i = 0; i < v.length; i++) {{ if (i > 0) nami_js_sb_append(buf, len, cap, \",\", 1); nami_json_append_{inner_key}(buf, len, cap, v.data[i]); }}"
                )
                .unwrap();
                writeln!(buf, "    nami_js_sb_append(buf, len, cap, \"]\", 1);").unwrap();
            }
            Type::Map(k, v) if **k == Type::String => {
                let v_key = json_c_key(v);
                writeln!(buf, "    nami_js_sb_append(buf, len, cap, \"{{\", 1);").unwrap();
                writeln!(
                    buf,
                    "    bool first = true; for (int64_t i = 0; i < v.cap; i++) {{ if (v.entries[i].state != 1) continue; if (!first) nami_js_sb_append(buf, len, cap, \",\", 1); first = false; nami_js_append_escaped(buf, len, cap, v.entries[i].key); nami_js_sb_append(buf, len, cap, \":\", 1); nami_json_append_{v_key}(buf, len, cap, v.entries[i].value); }}"
                )
                .unwrap();
                writeln!(buf, "    nami_js_sb_append(buf, len, cap, \"}}\", 1);").unwrap();
            }
            Type::Named(sname) => {
                if let Some(fields) = self.structs.get(sname).cloned() {
                    writeln!(buf, "    nami_js_sb_append(buf, len, cap, \"{{\", 1);").unwrap();
                    for (idx, (fname, fty)) in fields.iter().enumerate() {
                        if idx > 0 {
                            writeln!(buf, "    nami_js_sb_append(buf, len, cap, \",\", 1);")
                                .unwrap();
                        }
                        let fkey = json_c_key(fty);
                        writeln!(
                            buf,
                            "    nami_js_append_cstr(buf, len, cap, \"\\\"{fname}\\\":\"); nami_json_append_{fkey}(buf, len, cap, v.{fname});"
                        )
                        .unwrap();
                    }
                    writeln!(buf, "    nami_js_sb_append(buf, len, cap, \"}}\", 1);").unwrap();
                } else {
                    writeln!(
                        buf,
                        "    (void)v; nami_js_append_cstr(buf, len, cap, \"null\");"
                    )
                    .unwrap();
                }
            }
            _ => {
                writeln!(
                    buf,
                    "    (void)v; nami_js_append_cstr(buf, len, cap, \"null\");"
                )
                .unwrap();
            }
        }
        writeln!(buf, "}}\n").unwrap();

        writeln!(
            buf,
            "static inline nami_str_t nami_json_encode_{key}({c_ty} v) {{ char* buf = (char*)malloc(256); size_t len = 0, cap = buf ? 256 : 0; if (buf) buf[0] = '\\0'; nami_json_append_{key}(&buf, &len, &cap, v); return nami_js_finish_sb(buf, len); }}\n"
        )
        .unwrap();
        self.json_serde_buf.push_str(&buf);
        Ok(format!("nami_json_encode_{key}"))
    }
}
