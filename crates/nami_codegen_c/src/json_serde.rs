use std::fmt::Write;

use super::*;

fn json_c_key(ty: &Type) -> String {
    match ty {
        Type::Int => "int".to_string(),
        Type::I32 => "i32".to_string(),
        Type::U8 => "u8".to_string(),
        Type::U32 => "u32".to_string(),
        Type::U64 => "u64".to_string(),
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

pub(super) const JSON_SERDE_PRELUDE_C: &str = r#"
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
static void nami_js_sb_append(char** buf, size_t* len, size_t* cap, char* stack_buf, const char* data, size_t n) {
    if (*len + n + 1 > *cap) {
        size_t ncap = (*cap == 0) ? 256 : *cap;
        while (ncap < *len + n + 1) ncap *= 2;
        char* nb;
        if (*buf == stack_buf) {
            nb = (char*)malloc(ncap);
            if (!nb) { fprintf(stderr, "panic: out of memory\n"); exit(1); }
            if (*len > 0) memcpy(nb, stack_buf, *len);
        } else {
            nb = (char*)realloc(*buf, ncap);
            if (!nb) { fprintf(stderr, "panic: out of memory\n"); exit(1); }
        }
        *buf = nb;
        *cap = ncap;
    }
    if (n > 0) memcpy(*buf + *len, data, n);
    *len += n;
    (*buf)[*len] = '\0';
}

static void nami_js_append_i64(char** buf, size_t* len, size_t* cap, char* stack_buf, int64_t val) {
    char tmp[32];
    char* p = tmp + sizeof(tmp);
    uint64_t u = (val < 0) ? (uint64_t)0 - (uint64_t)val : (uint64_t)val;
    do { *--p = (char)('0' + (u % 10)); u /= 10; } while (u);
    if (val < 0) *--p = '-';
    nami_js_sb_append(buf, len, cap, stack_buf, p, (size_t)((tmp + sizeof(tmp)) - p));
}

static void nami_js_append_cstr(char** buf, size_t* len, size_t* cap, char* stack_buf, const char* s) {
    nami_js_sb_append(buf, len, cap, stack_buf, s, strlen(s));
}

static void nami_js_append_escaped(char** buf, size_t* len, size_t* cap, char* stack_buf, nami_str_t s) {
    const unsigned char* p = (const unsigned char*)(s.ptr ? s.ptr : "");
    nami_js_sb_append(buf, len, cap, stack_buf, "\"", 1);
    const unsigned char* run = p;
    for (; *p; p++) {
        if (*p >= 0x20 && *p != '"' && *p != '\\') continue;
        if (p > run) nami_js_sb_append(buf, len, cap, stack_buf, (const char*)run, (size_t)(p - run));
        switch (*p) {
            case '"':  nami_js_sb_append(buf, len, cap, stack_buf, "\\\"", 2); break;
            case '\\': nami_js_sb_append(buf, len, cap, stack_buf, "\\\\", 2); break;
            case '\b': nami_js_sb_append(buf, len, cap, stack_buf, "\\b", 2); break;
            case '\f': nami_js_sb_append(buf, len, cap, stack_buf, "\\f", 2); break;
            case '\n': nami_js_sb_append(buf, len, cap, stack_buf, "\\n", 2); break;
            case '\r': nami_js_sb_append(buf, len, cap, stack_buf, "\\r", 2); break;
            case '\t': nami_js_sb_append(buf, len, cap, stack_buf, "\\t", 2); break;
            default: {
                char esc[8];
                snprintf(esc, sizeof(esc), "\\u%04x", (unsigned)*p);
                nami_js_sb_append(buf, len, cap, stack_buf, esc, 6);
                break;
            }
        }
        run = p + 1;
    }
    if (p > run) nami_js_sb_append(buf, len, cap, stack_buf, (const char*)run, (size_t)(p - run));
    nami_js_sb_append(buf, len, cap, stack_buf, "\"", 1);
}

static nami_str_t nami_js_finish_sb(char* buf, char* stack_buf, size_t len) {
    char* out = NULL;
    nami_str_t res = nami_str_alloc(len + 1, &out);
    if (out) {
        if (buf && len > 0) memcpy(out, buf, len);
        out[len] = '\0';
    }
    if (buf != stack_buf) free(buf);
    return res;
}

/* ---- Direct zero-DOM streaming JSON cursor parser ---- */
static inline void nami_jd_skip_ws(const char** pp) {
    const char* p = *pp;
    while (*p == ' ' || *p == '\t' || *p == '\n' || *p == '\r') p++;
    *pp = p;
}

static int nami_jd_hex(char c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    return -1;
}

static int nami_jd_utf8(uint32_t cp, char* out) {
    if (cp <= 0x7Fu) { out[0] = (char)cp; return 1; }
    if (cp <= 0x7FFu) {
        out[0] = (char)(0xC0u | (cp >> 6));
        out[1] = (char)(0x80u | (cp & 0x3Fu));
        return 2;
    }
    if (cp <= 0xFFFFu) {
        out[0] = (char)(0xE0u | (cp >> 12));
        out[1] = (char)(0x80u | ((cp >> 6) & 0x3Fu));
        out[2] = (char)(0x80u | (cp & 0x3Fu));
        return 3;
    }
    if (cp <= 0x10FFFFu) {
        out[0] = (char)(0xF0u | (cp >> 18));
        out[1] = (char)(0x80u | ((cp >> 12) & 0x3Fu));
        out[2] = (char)(0x80u | ((cp >> 6) & 0x3Fu));
        out[3] = (char)(0x80u | (cp & 0x3Fu));
        return 4;
    }
    return 0;
}

static bool nami_jd_parse_str_raw(const char** pp, char* kbuf, size_t kcap, const char** out_ptr, size_t* out_len, char** out_heap, const char** err) {
    const char* p = *pp;
    *out_heap = NULL;
    if (*p != '"') { *err = "expected JSON string"; return false; }
    p++;
    const char* start = p;
    while (*p && *p != '"' && *p != '\\' && (unsigned char)*p >= 0x20) p++;
    if (*p == '"') {
        *out_ptr = start;
        *out_len = (size_t)(p - start);
        *pp = p + 1;
        return true;
    }
    if (*p != '\\') { *err = "invalid or unterminated JSON string"; return false; }
    char* buf = kbuf;
    size_t cap = kcap;
    size_t len = (size_t)(p - start);
    if (len + 1 > cap) {
        cap = (len + 64) * 2;
        buf = (char*)malloc(cap);
        if (!buf) { *err = "out of memory"; return false; }
        *out_heap = buf;
    }
    if (len > 0) memcpy(buf, start, len);
    while (*p && *p != '"') {
        if ((unsigned char)*p < 0x20) { if (*out_heap) free(*out_heap); *err = "control char in JSON string"; return false; }
        char ch;
        if (*p == '\\') {
            p++;
            switch (*p) {
                case '"': ch = '"'; p++; break;
                case '\\': ch = '\\'; p++; break;
                case '/': ch = '/'; p++; break;
                case 'b': ch = '\b'; p++; break;
                case 'f': ch = '\f'; p++; break;
                case 'n': ch = '\n'; p++; break;
                case 'r': ch = '\r'; p++; break;
                case 't': ch = '\t'; p++; break;
                case 'u': {
                    int h0 = nami_jd_hex(p[1]), h1 = p[1] ? nami_jd_hex(p[2]) : -1,
                        h2 = (p[1] && p[2]) ? nami_jd_hex(p[3]) : -1,
                        h3 = (p[1] && p[2] && p[3]) ? nami_jd_hex(p[4]) : -1;
                    if (h0 < 0 || h1 < 0 || h2 < 0 || h3 < 0) {
                        if (*out_heap) free(*out_heap);
                        *err = "invalid unicode escape";
                        return false;
                    }
                    uint32_t cp = (uint32_t)((h0 << 12) | (h1 << 8) | (h2 << 4) | h3);
                    p += 5;
                    if (cp >= 0xD800u && cp <= 0xDBFFu && p[0] == '\\' && p[1] == 'u') {
                        int l0 = nami_jd_hex(p[2]), l1 = p[2] ? nami_jd_hex(p[3]) : -1,
                            l2 = (p[2] && p[3]) ? nami_jd_hex(p[4]) : -1,
                            l3 = (p[2] && p[3] && p[4]) ? nami_jd_hex(p[5]) : -1;
                        if (l0 >= 0 && l1 >= 0 && l2 >= 0 && l3 >= 0) {
                            uint32_t lo = (uint32_t)((l0 << 12) | (l1 << 8) | (l2 << 4) | l3);
                            if (lo >= 0xDC00u && lo <= 0xDFFFu) {
                                cp = 0x10000u + (((cp - 0xD800u) << 10) | (lo - 0xDC00u));
                                p += 6;
                            }
                        }
                    }
                    char u8[4];
                    int un = nami_jd_utf8(cp, u8);
                    if (len + (size_t)un + 1 > cap) {
                        size_t ncap = (cap == 0 ? 64 : cap) * 2;
                        while (ncap < len + (size_t)un + 1) ncap *= 2;
                        char* nb = (*out_heap) ? (char*)realloc(*out_heap, ncap) : (char*)malloc(ncap);
                        if (!nb) { if (*out_heap) free(*out_heap); *err = "out of memory"; return false; }
                        if (!*out_heap && len > 0) memcpy(nb, buf, len);
                        *out_heap = buf = nb;
                        cap = ncap;
                    }
                    memcpy(buf + len, u8, (size_t)un);
                    len += (size_t)un;
                    continue;
                }
                default:
                    if (*out_heap) free(*out_heap);
                    *err = "invalid escape sequence";
                    return false;
            }
        } else {
            ch = *p++;
        }
        if (len + 2 > cap) {
            size_t ncap = (cap == 0 ? 64 : cap) * 2;
            char* nb = (*out_heap) ? (char*)realloc(*out_heap, ncap) : (char*)malloc(ncap);
            if (!nb) { if (*out_heap) free(*out_heap); *err = "out of memory"; return false; }
            if (!*out_heap && len > 0) memcpy(nb, buf, len);
            *out_heap = buf = nb;
            cap = ncap;
        }
        buf[len++] = ch;
    }
    if (*p != '"') { if (*out_heap) free(*out_heap); *err = "unterminated JSON string"; return false; }
    *out_ptr = buf;
    *out_len = len;
    *pp = p + 1;
    return true;
}

static bool nami_jd_parse_str(const char** pp, nami_str_t* out, const char** err) {
    char sbuf[128];
    const char* ptr = NULL;
    size_t len = 0;
    char* heap = NULL;
    if (!nami_jd_parse_str_raw(pp, sbuf, sizeof(sbuf), &ptr, &len, &heap, err)) return false;
    char* dst = NULL;
    nami_str_t s = nami_str_alloc(len + 1, &dst);
    if (dst) {
        if (len > 0) memcpy(dst, ptr, len);
        dst[len] = '\0';
    }
    if (heap) free(heap);
    *out = s;
    return true;
}

static bool nami_jd_parse_i64(const char** pp, int64_t* out, const char** err) {
    const char* p = *pp;
    const char* start = p;
    bool neg = false;
    if (*p == '-') { neg = true; p++; }
    if (*p < '0' || *p > '9') { *err = "expected JSON integer"; return false; }
    if (*p == '0' && p[1] >= '0' && p[1] <= '9') { *err = "invalid JSON integer"; return false; }
    uint64_t acc = 0;
    int digits = 0;
    while (*p >= '0' && *p <= '9') {
        acc = acc * 10u + (uint64_t)(*p - '0');
        p++;
        digits++;
    }
    if (*p == '.' || *p == 'e' || *p == 'E') { *err = "expected JSON integer"; return false; }
    if (digits > 18) {
        char* end = NULL;
        errno = 0;
        long long v = strtoll(start, &end, 10);
        if (errno != 0 || end != p) { *err = "JSON integer out of range"; return false; }
        *out = (int64_t)v;
    } else {
        *out = neg ? -(int64_t)acc : (int64_t)acc;
    }
    *pp = p;
    return true;
}

static bool nami_jd_parse_f64(const char** pp, double* out, const char** err) {
    const char* p = *pp;
    char* end = NULL;
    double v = strtod(p, &end);
    if (end == p) { *err = "expected JSON number"; return false; }
    *out = v;
    *pp = end;
    return true;
}

static bool nami_jd_parse_bool(const char** pp, bool* out, const char** err) {
    const char* p = *pp;
    if (strncmp(p, "true", 4) == 0) { *out = true; *pp = p + 4; return true; }
    if (strncmp(p, "false", 5) == 0) { *out = false; *pp = p + 5; return true; }
    *err = "expected JSON boolean";
    return false;
}

static bool nami_jd_skip_value(const char** pp, const char** err, int depth) {
    if (depth > 256) { *err = "JSON nesting too deep"; return false; }
    nami_jd_skip_ws(pp);
    const char* p = *pp;
    if (*p == '"') {
        p++;
        while (*p && *p != '"') {
            if (*p == '\\') {
                p++;
                if (!*p) { *err = "unterminated JSON string"; return false; }
            }
            p++;
        }
        if (*p != '"') { *err = "unterminated JSON string"; return false; }
        *pp = p + 1;
        return true;
    }
    if (*p == '{') {
        p++; *pp = p;
        nami_jd_skip_ws(pp);
        if (**pp == '}') { (*pp)++; return true; }
        while (**pp) {
            nami_jd_skip_ws(pp);
            if (**pp != '"') { *err = "expected JSON object key"; return false; }
            if (!nami_jd_skip_value(pp, err, depth + 1)) return false;
            nami_jd_skip_ws(pp);
            if (**pp != ':') { *err = "expected ':' in JSON object"; return false; }
            (*pp)++;
            if (!nami_jd_skip_value(pp, err, depth + 1)) return false;
            nami_jd_skip_ws(pp);
            if (**pp == ',') { (*pp)++; continue; }
            if (**pp == '}') { (*pp)++; return true; }
            *err = "expected ',' or '}' in JSON object"; return false;
        }
        *err = "unterminated JSON object"; return false;
    }
    if (*p == '[') {
        p++; *pp = p;
        nami_jd_skip_ws(pp);
        if (**pp == ']') { (*pp)++; return true; }
        while (**pp) {
            if (!nami_jd_skip_value(pp, err, depth + 1)) return false;
            nami_jd_skip_ws(pp);
            if (**pp == ',') { (*pp)++; continue; }
            if (**pp == ']') { (*pp)++; return true; }
            *err = "expected ',' or ']' in JSON array"; return false;
        }
        *err = "unterminated JSON array"; return false;
    }
    if (strncmp(p, "true", 4) == 0) { *pp = p + 4; return true; }
    if (strncmp(p, "false", 5) == 0) { *pp = p + 5; return true; }
    if (strncmp(p, "null", 4) == 0) { *pp = p + 4; return true; }
    if (*p == '-' || (*p >= '0' && *p <= '9')) {
        char* end = NULL;
        (void)strtod(p, &end);
        if (end == p) { *err = "invalid JSON number"; return false; }
        *pp = end;
        return true;
    }
    *err = "invalid JSON value";
    return false;
}
"#;

pub(super) const JSON_SERDE_PRELUDE_DECLS: &str = r#"
/* ===== std/json direct serde helpers (external libnami_rt.a declarations) ===== */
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
void nami_js_sb_append(char** buf, size_t* len, size_t* cap, char* stack_buf, const char* data, size_t n);
void nami_js_append_i64(char** buf, size_t* len, size_t* cap, char* stack_buf, int64_t val);
void nami_js_append_cstr(char** buf, size_t* len, size_t* cap, char* stack_buf, const char* s);
void nami_js_append_escaped(char** buf, size_t* len, size_t* cap, char* stack_buf, nami_str_t s);
nami_str_t nami_js_finish_sb(char* buf, char* stack_buf, size_t len);
static inline void nami_jd_skip_ws(const char** pp) {
    const char* p = *pp;
    while (*p == ' ' || *p == '\t' || *p == '\n' || *p == '\r') p++;
    *pp = p;
}
bool nami_jd_parse_str_raw(const char** pp, char* kbuf, size_t kcap, const char** out_ptr, size_t* out_len, char** out_heap, const char** err);
bool nami_jd_parse_str(const char** pp, nami_str_t* out, const char** err);
bool nami_jd_parse_i64(const char** pp, int64_t* out, const char** err);
bool nami_jd_parse_f64(const char** pp, double* out, const char** err);
bool nami_jd_parse_bool(const char** pp, bool* out, const char** err);
bool nami_jd_skip_value(const char** pp, const char** err, int depth);
"#;

pub fn standalone_json_serde_runtime_c() -> String {
    let prelude = r#"#include <errno.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { const char* ptr; int64_t* rc; } nami_str_t;
static inline nami_str_t nami_str_lit(const char* s) { return (nami_str_t){ .ptr = s, .rc = NULL }; }
static inline nami_str_t nami_str_alloc(size_t size, char** out_buf) {
    unsigned char* raw = (unsigned char*)malloc(sizeof(int64_t) + size);
    if (!raw) { *out_buf = NULL; return nami_str_lit(""); }
    int64_t* rc = (int64_t*)raw;
    *rc = 1;
    *out_buf = (char*)(raw + sizeof(int64_t));
    return (nami_str_t){ .ptr = *out_buf, .rc = rc };
}
"#;
    let body = JSON_SERDE_PRELUDE_C
        .replace("static void nami_js_sb_append(", "void nami_js_sb_append(")
        .replace(
            "static void nami_js_append_i64(",
            "void nami_js_append_i64(",
        )
        .replace(
            "static void nami_js_append_cstr(",
            "void nami_js_append_cstr(",
        )
        .replace(
            "static void nami_js_append_escaped(",
            "void nami_js_append_escaped(",
        )
        .replace(
            "static nami_str_t nami_js_finish_sb(",
            "nami_str_t nami_js_finish_sb(",
        )
        .replace(
            "static bool nami_jd_parse_str_raw(",
            "bool nami_jd_parse_str_raw(",
        )
        .replace("static bool nami_jd_parse_str(", "bool nami_jd_parse_str(")
        .replace("static bool nami_jd_parse_i64(", "bool nami_jd_parse_i64(")
        .replace("static bool nami_jd_parse_f64(", "bool nami_jd_parse_f64(")
        .replace(
            "static bool nami_jd_parse_bool(",
            "bool nami_jd_parse_bool(",
        )
        .replace(
            "static bool nami_jd_skip_value(",
            "bool nami_jd_skip_value(",
        );
    format!("{prelude}\n{body}\n")
}

impl CGenerator {
    pub(super) fn ensure_json_serde_prelude(&mut self) {
        if self.json_serde_prelude_emitted {
            return;
        }
        self.json_serde_prelude_emitted = true;
        if self.external_runtime {
            self.emitted_external_json_serde = true;
            self.json_serde_buf.push_str(JSON_SERDE_PRELUDE_DECLS);
            self.json_serde_buf.push('\n');
            return;
        }
        self.json_serde_buf.push_str(JSON_SERDE_PRELUDE_C);
        self.json_serde_buf.push('\n');
    }

    fn emit_json_cursor_decode_helper(&mut self, ty: &Type) -> Result<String, CodegenError> {
        self.ensure_json_serde_prelude();
        let key = json_c_key(ty);
        let marker = format!("jd_read:{key}");
        if self.json_decode_emitted.contains(&marker) {
            return Ok(format!("nami_jd_read_{key}"));
        }
        self.json_decode_emitted.insert(marker);
        match ty {
            Type::Nullable(inner) | Type::Array(inner) => {
                let _ = self.emit_json_cursor_decode_helper(inner)?;
            }
            Type::Map(k, v) if **k == Type::String => {
                let _ = self.emit_json_cursor_decode_helper(v)?;
            }
            Type::Named(sname) => {
                if let Some(fields) = self.structs.get(sname).cloned() {
                    for (_, fty) in fields {
                        let _ = self.emit_json_cursor_decode_helper(&fty)?;
                    }
                }
            }
            _ => {}
        }

        let c_ty = c_type_name(ty)?;
        let fn_name = format!("nami_jd_read_{key}");
        let mut buf = String::new();
        writeln!(
            buf,
            "static bool {fn_name}(const char** pp, {c_ty}* out, const char** err, int depth) {{"
        )
        .unwrap();
        writeln!(
            buf,
            "    if (depth > 256) {{ *err = \"JSON nesting too deep\"; return false; }}"
        )
        .unwrap();
        writeln!(buf, "    nami_jd_skip_ws(pp);").unwrap();
        match ty {
            Type::Int | Type::I32 | Type::U8 | Type::U32 | Type::U64 => {
                let cast = match ty {
                    Type::I32 => "(int32_t)",
                    Type::U8 => "(uint8_t)",
                    Type::U32 => "(uint32_t)",
                    Type::U64 => "(uint64_t)",
                    _ => "",
                };
                writeln!(
                    buf,
                    "    int64_t val = 0; if (!nami_jd_parse_i64(pp, &val, err)) return false; *out = {cast}val; return true;"
                )
                .unwrap();
            }
            Type::Float | Type::F32 => {
                let cast = if *ty == Type::F32 { "(float)" } else { "" };
                writeln!(
                    buf,
                    "    double val = 0.0; if (!nami_jd_parse_f64(pp, &val, err)) return false; *out = {cast}val; return true;"
                )
                .unwrap();
            }
            Type::Bool => {
                writeln!(
                    buf,
                    "    bool val = false; if (!nami_jd_parse_bool(pp, &val, err)) return false; *out = val; return true;"
                )
                .unwrap();
            }
            Type::String => {
                writeln!(buf, "    return nami_jd_parse_str(pp, out, err);").unwrap();
            }
            Type::Nullable(inner) => {
                let inner_key = json_c_key(inner);
                let inner_c = c_type_name(inner)?;
                writeln!(
                    buf,
                    "    if (strncmp(*pp, \"null\", 4) == 0) {{ *pp += 4; *out = ({c_ty}){{ .has_value = false }}; return true; }}"
                )
                .unwrap();
                writeln!(
                    buf,
                    "    {inner_c} inner = ({inner_c}){{0}}; if (!nami_jd_read_{inner_key}(pp, &inner, err, depth + 1)) return false; *out = ({c_ty}){{ .has_value = true, .value = inner }}; return true;"
                )
                .unwrap();
            }
            Type::Array(inner) => {
                let inner_key = json_c_key(inner);
                let inner_c = c_type_name(inner)?;
                let rel_arr = self.release_stmt_for_type(ty, "arr")?.unwrap_or_default();
                writeln!(
                    buf,
                    "    if (**pp != '[') {{ *err = \"expected JSON array\"; return false; }}"
                )
                .unwrap();
                writeln!(buf, "    (*pp)++;").unwrap();
                writeln!(
                    buf,
                    "    {c_ty} arr = ({c_ty}){{ .data = NULL, .length = 0, .cap = 0, .heap = false }};"
                )
                .unwrap();
                writeln!(buf, "    nami_jd_skip_ws(pp);").unwrap();
                writeln!(
                    buf,
                    "    if (**pp == ']') {{ (*pp)++; *out = arr; return true; }}"
                )
                .unwrap();
                writeln!(buf, "    while (**pp) {{").unwrap();
                writeln!(
                    buf,
                    "        {inner_c} item = ({inner_c}){{0}}; if (!nami_jd_read_{inner_key}(pp, &item, err, depth + 1)) {{ {rel_arr} return false; }}"
                )
                .unwrap();
                writeln!(buf, "        {c_ty}_push(&arr, item);").unwrap();
                if matches!(inner.as_ref(), Type::String) {
                    writeln!(buf, "        nami_str_release(item);").unwrap();
                }
                writeln!(buf, "        nami_jd_skip_ws(pp);").unwrap();
                writeln!(buf, "        if (**pp == ',') {{ (*pp)++; continue; }}").unwrap();
                writeln!(
                    buf,
                    "        if (**pp == ']') {{ (*pp)++; *out = arr; return true; }}"
                )
                .unwrap();
                writeln!(
                    buf,
                    "        {rel_arr} *err = \"expected ',' or ']' in JSON array\"; return false;"
                )
                .unwrap();
                writeln!(buf, "    }}").unwrap();
                writeln!(
                    buf,
                    "    {rel_arr} *err = \"unterminated JSON array\"; return false;"
                )
                .unwrap();
            }
            Type::Map(k, v) if **k == Type::String => {
                let v_key = json_c_key(v);
                let v_c = c_type_name(v)?;
                let rel_map = self.release_stmt_for_type(ty, "m")?.unwrap_or_default();
                writeln!(
                    buf,
                    "    if (**pp != '{{') {{ *err = \"expected JSON object\"; return false; }}"
                )
                .unwrap();
                writeln!(buf, "    (*pp)++;").unwrap();
                writeln!(
                    buf,
                    "    {c_ty} m = ({c_ty}){{ .entries = NULL, .length = 0, .cap = 0 }};"
                )
                .unwrap();
                writeln!(buf, "    nami_jd_skip_ws(pp);").unwrap();
                writeln!(
                    buf,
                    "    if (**pp == '}}') {{ (*pp)++; *out = m; return true; }}"
                )
                .unwrap();
                writeln!(buf, "    while (**pp) {{").unwrap();
                writeln!(buf, "        nami_jd_skip_ws(pp);").unwrap();
                writeln!(
                    buf,
                    "        nami_str_t mk = nami_str_lit(\"\"); if (!nami_jd_parse_str(pp, &mk, err)) {{ {rel_map} return false; }}"
                )
                .unwrap();
                writeln!(buf, "        nami_jd_skip_ws(pp);").unwrap();
                writeln!(
                    buf,
                    "        if (**pp != ':') {{ nami_str_release(mk); {rel_map} *err = \"expected ':' in JSON object\"; return false; }}"
                )
                .unwrap();
                writeln!(buf, "        (*pp)++;").unwrap();
                writeln!(
                    buf,
                    "        {v_c} mv = ({v_c}){{0}}; if (!nami_jd_read_{v_key}(pp, &mv, err, depth + 1)) {{ nami_str_release(mk); {rel_map} return false; }}"
                )
                .unwrap();
                writeln!(buf, "        {c_ty}_set(&m, mk, mv);").unwrap();
                writeln!(buf, "        nami_str_release(mk);").unwrap();
                if matches!(v.as_ref(), Type::String) {
                    writeln!(buf, "        nami_str_release(mv);").unwrap();
                }
                writeln!(buf, "        nami_jd_skip_ws(pp);").unwrap();
                writeln!(buf, "        if (**pp == ',') {{ (*pp)++; continue; }}").unwrap();
                writeln!(
                    buf,
                    "        if (**pp == '}}') {{ (*pp)++; *out = m; return true; }}"
                )
                .unwrap();
                writeln!(
                    buf,
                    "        {rel_map} *err = \"expected ',' or '}}' in JSON object\"; return false;"
                )
                .unwrap();
                writeln!(buf, "    }}").unwrap();
                writeln!(
                    buf,
                    "    {rel_map} *err = \"unterminated JSON object\"; return false;"
                )
                .unwrap();
            }
            Type::Named(sname) => {
                if let Some(fields) = self.structs.get(sname).cloned() {
                    let rel_obj = self.release_stmt_for_type(ty, "obj")?.unwrap_or_default();
                    writeln!(
                        buf,
                        "    if (**pp != '{{') {{ *err = \"expected JSON object for {sname}\"; return false; }}"
                    )
                    .unwrap();
                    writeln!(buf, "    (*pp)++;").unwrap();
                    writeln!(buf, "    {c_ty} obj = ({c_ty}){{0}};").unwrap();
                    for (idx, _) in fields.iter().enumerate() {
                        writeln!(buf, "    bool seen_{idx} = false;").unwrap();
                    }
                    writeln!(buf, "    nami_jd_skip_ws(pp);").unwrap();
                    writeln!(buf, "    if (**pp == '}}') {{ (*pp)++; }}").unwrap();
                    writeln!(buf, "    else {{").unwrap();
                    writeln!(buf, "      while (1) {{").unwrap();
                    writeln!(buf, "        nami_jd_skip_ws(pp);").unwrap();
                    writeln!(
                        buf,
                        "        char kbuf[128]; const char* kptr = NULL; size_t klen = 0; char* kheap = NULL;"
                    )
                    .unwrap();
                    writeln!(
                        buf,
                        "        if (!nami_jd_parse_str_raw(pp, kbuf, sizeof(kbuf), &kptr, &klen, &kheap, err)) {{ {rel_obj} return false; }}"
                    )
                    .unwrap();
                    writeln!(buf, "        nami_jd_skip_ws(pp);").unwrap();
                    writeln!(
                        buf,
                        "        if (**pp != ':') {{ if (kheap) free(kheap); {rel_obj} *err = \"expected ':' in JSON object\"; return false; }}"
                    )
                    .unwrap();
                    writeln!(buf, "        (*pp)++;").unwrap();
                    writeln!(buf, "        nami_jd_skip_ws(pp);").unwrap();
                    writeln!(buf, "        bool ok = true;").unwrap();
                    for (idx, (fname, fty)) in fields.iter().enumerate() {
                        let fkey = json_c_key(fty);
                        let flen = fname.len();
                        let cond_kw = if idx == 0 { "if" } else { "else if" };
                        let rel_field = self
                            .release_stmt_for_type(fty, &format!("obj.{fname}"))?
                            .unwrap_or_default();
                        writeln!(
                            buf,
                            "        {cond_kw} (klen == {flen} && memcmp(kptr, \"{fname}\", {flen}) == 0) {{"
                        )
                        .unwrap();
                        if !rel_field.is_empty() {
                            writeln!(buf, "            if (seen_{idx}) {{ {rel_field} }}").unwrap();
                        }
                        writeln!(
                            buf,
                            "            ok = nami_jd_read_{fkey}(pp, &obj.{fname}, err, depth + 1); seen_{idx} = true;"
                        )
                        .unwrap();
                        writeln!(buf, "        }}").unwrap();
                    }
                    let else_kw = if fields.is_empty() { "" } else { "else " };
                    writeln!(
                        buf,
                        "        {else_kw}{{ ok = nami_jd_skip_value(pp, err, depth + 1); }}"
                    )
                    .unwrap();
                    writeln!(buf, "        if (kheap) free(kheap);").unwrap();
                    writeln!(buf, "        if (!ok) {{ {rel_obj} return false; }}").unwrap();
                    writeln!(buf, "        nami_jd_skip_ws(pp);").unwrap();
                    writeln!(buf, "        if (**pp == ',') {{ (*pp)++; continue; }}").unwrap();
                    writeln!(buf, "        if (**pp == '}}') {{ (*pp)++; break; }}").unwrap();
                    writeln!(
                        buf,
                        "        {rel_obj} *err = \"expected ',' or '}}' in JSON object\"; return false;"
                    )
                    .unwrap();
                    writeln!(buf, "      }}").unwrap();
                    writeln!(buf, "    }}").unwrap();
                    for (idx, (fname, fty)) in fields.iter().enumerate() {
                        if !matches!(fty, Type::Nullable(_)) {
                            writeln!(
                                buf,
                                "    if (!seen_{idx}) {{ {rel_obj} *err = \"missing required field '{fname}'\"; return false; }}"
                            )
                            .unwrap();
                        }
                    }
                    writeln!(buf, "    *out = obj; return true;").unwrap();
                } else {
                    writeln!(
                        buf,
                        "    (void)pp; (void)out; *err = \"unsupported type for decodeJSON\"; return false;"
                    )
                    .unwrap();
                }
            }
            _ => {
                writeln!(
                    buf,
                    "    (void)pp; (void)out; *err = \"unsupported type for decodeJSON\"; return false;"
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
        let reader = self.emit_json_cursor_decode_helper(ty)?;
        self.json_decode_emitted.insert(wrapper_marker);

        let c_ty = c_type_name(ty)?;
        let tup_ty = Type::Tuple(vec![ty.clone(), Type::Nullable(Box::new(Type::Error))]);
        let tup_c = c_type_name(&tup_ty)?;
        let rel_out = self.release_stmt_for_type(ty, "out")?.unwrap_or_default();
        let mut buf = String::new();
        writeln!(
            buf,
            "static inline {tup_c} nami_json_decode_{key}(nami_str_t raw) {{"
        )
        .unwrap();
        writeln!(buf, "    const char* p = raw.ptr ? raw.ptr : \"\";").unwrap();
        writeln!(buf, "    {c_ty} out = ({c_ty}){{0}};").unwrap();
        writeln!(buf, "    const char* em = NULL;").unwrap();
        writeln!(buf, "    bool ok = {reader}(&p, &out, &em, 0);").unwrap();
        writeln!(buf, "    if (ok) {{").unwrap();
        writeln!(buf, "        nami_jd_skip_ws(&p);").unwrap();
        writeln!(
            buf,
            "        if (*p != '\\0') {{ {rel_out} ok = false; em = \"unexpected trailing characters in JSON\"; }}"
        )
        .unwrap();
        writeln!(buf, "    }}").unwrap();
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
            "static void {fn_name}(char** buf, size_t* len, size_t* cap, char* stack_buf, {c_ty} v) {{"
        )
        .unwrap();
        match ty {
            Type::U32 => {
                writeln!(
                    buf,
                    "    char tmp[32]; snprintf(tmp, sizeof(tmp), \"%\" PRIu32, v); nami_js_append_cstr(buf, len, cap, stack_buf, tmp);"
                )
                .unwrap();
            }
            Type::U64 => {
                writeln!(
                    buf,
                    "    char tmp[32]; snprintf(tmp, sizeof(tmp), \"%\" PRIu64, v); nami_js_append_cstr(buf, len, cap, stack_buf, tmp);"
                )
                .unwrap();
            }
            Type::Int | Type::I32 | Type::U8 => {
                writeln!(
                    buf,
                    "    nami_js_append_i64(buf, len, cap, stack_buf, (int64_t)v);"
                )
                .unwrap();
            }
            Type::Float | Type::F32 => {
                writeln!(
                    buf,
                    "    char tmp[64]; snprintf(tmp, sizeof(tmp), \"%.15g\", (double)v); nami_js_append_cstr(buf, len, cap, stack_buf, tmp);"
                )
                .unwrap();
            }
            Type::Bool => {
                writeln!(
                    buf,
                    "    nami_js_append_cstr(buf, len, cap, stack_buf, v ? \"true\" : \"false\");"
                )
                .unwrap();
            }
            Type::String => {
                writeln!(
                    buf,
                    "    nami_js_append_escaped(buf, len, cap, stack_buf, v);"
                )
                .unwrap();
            }
            Type::Nullable(inner) => {
                let inner_key = json_c_key(inner);
                writeln!(
                    buf,
                    "    if (!v.has_value) {{ nami_js_append_cstr(buf, len, cap, stack_buf, \"null\"); }} else {{ nami_json_append_{inner_key}(buf, len, cap, stack_buf, v.value); }}"
                )
                .unwrap();
            }
            Type::Array(inner) => {
                let inner_key = json_c_key(inner);
                writeln!(
                    buf,
                    "    nami_js_sb_append(buf, len, cap, stack_buf, \"[\", 1);"
                )
                .unwrap();
                writeln!(
                    buf,
                    "    for (int64_t i = 0; i < v.length; i++) {{ if (i > 0) nami_js_sb_append(buf, len, cap, stack_buf, \",\", 1); nami_json_append_{inner_key}(buf, len, cap, stack_buf, v.data[i]); }}"
                )
                .unwrap();
                writeln!(
                    buf,
                    "    nami_js_sb_append(buf, len, cap, stack_buf, \"]\", 1);"
                )
                .unwrap();
            }
            Type::Map(k, v) if **k == Type::String => {
                let v_key = json_c_key(v);
                writeln!(
                    buf,
                    "    nami_js_sb_append(buf, len, cap, stack_buf, \"{{\", 1);"
                )
                .unwrap();
                writeln!(
                    buf,
                    "    bool first = true; for (int64_t i = 0; i < v.cap; i++) {{ if (v.entries[i].state != 1) continue; if (!first) nami_js_sb_append(buf, len, cap, stack_buf, \",\", 1); first = false; nami_js_append_escaped(buf, len, cap, stack_buf, v.entries[i].key); nami_js_sb_append(buf, len, cap, stack_buf, \":\", 1); nami_json_append_{v_key}(buf, len, cap, stack_buf, v.entries[i].value); }}"
                )
                .unwrap();
                writeln!(
                    buf,
                    "    nami_js_sb_append(buf, len, cap, stack_buf, \"}}\", 1);"
                )
                .unwrap();
            }
            Type::Named(sname) => {
                if let Some(fields) = self.structs.get(sname).cloned() {
                    writeln!(
                        buf,
                        "    nami_js_sb_append(buf, len, cap, stack_buf, \"{{\", 1);"
                    )
                    .unwrap();
                    for (idx, (fname, fty)) in fields.iter().enumerate() {
                        if idx > 0 {
                            writeln!(
                                buf,
                                "    nami_js_sb_append(buf, len, cap, stack_buf, \",\", 1);"
                            )
                            .unwrap();
                        }
                        let fkey = json_c_key(fty);
                        let key_lit = format!("\"{fname}\":");
                        let key_len = fname.len() + 3;
                        writeln!(
                            buf,
                            "    nami_js_sb_append(buf, len, cap, stack_buf, \"{key_lit_esc}\", {key_len}); nami_json_append_{fkey}(buf, len, cap, stack_buf, v.{fname});",
                            key_lit_esc = key_lit.replace('"', "\\\"")
                        )
                        .unwrap();
                    }
                    writeln!(
                        buf,
                        "    nami_js_sb_append(buf, len, cap, stack_buf, \"}}\", 1);"
                    )
                    .unwrap();
                } else {
                    writeln!(
                        buf,
                        "    (void)v; nami_js_append_cstr(buf, len, cap, stack_buf, \"null\");"
                    )
                    .unwrap();
                }
            }
            _ => {
                writeln!(
                    buf,
                    "    (void)v; nami_js_append_cstr(buf, len, cap, stack_buf, \"null\");"
                )
                .unwrap();
            }
        }
        writeln!(buf, "}}\n").unwrap();

        writeln!(
            buf,
            "static inline nami_str_t nami_json_encode_{key}({c_ty} v) {{ char stack_buf[512]; char* buf = stack_buf; size_t len = 0, cap = sizeof(stack_buf); buf[0] = '\\0'; nami_json_append_{key}(&buf, &len, &cap, stack_buf, v); return nami_js_finish_sb(buf, stack_buf, len); }}\n"
        )
        .unwrap();
        self.json_serde_buf.push_str(&buf);
        Ok(format!("nami_json_encode_{key}"))
    }
}
