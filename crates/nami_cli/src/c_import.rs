//! Zero-dependency C header importer (`import c "header.h"`).
//!
//! Shells out to the active C preprocessor (`$CC -E -P` or MSVC `cl.exe /nologo /EP`),
//! parses a minimal subset of C11 function prototypes and typedefs, maps C types to
//! safe Nami `extern "C"` declarations (pointers → `string?` / `ptr?`), and caches
//! parsed results under `~/.cache/nami/c_import/`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use nami_lexer::Span;
use nami_parser::ast::{ExternBlockDecl, ExternFnDecl, Param, TypeExpr, TypeKind};

use crate::{is_msvc_compiler, nami_cache_dir, sha256, translate_flag_for_msvc};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCFn {
    pub name: String,
    pub params: Vec<(String, String)>, // (param_name, c_type_str)
    pub ret_c_type: String,
}

#[derive(Debug, Clone, Default)]
pub struct ParsedCHeader {
    pub functions: Vec<ParsedCFn>,
    pub typedefs: HashMap<String, String>,
}

/// Maps a C type string into a Nami `TypeExpr` following RFC 0001.
pub fn map_c_type(
    raw: &str,
    typedefs: &HashMap<String, String>,
    is_return: bool,
    span: Span,
) -> TypeExpr {
    let mut ty = normalize_c_type(raw);
    // Resolve up to 8 typedef hops (guards against cyclic aliases).
    for _ in 0..8 {
        if let Some(next) = typedefs.get(&ty) {
            ty = normalize_c_type(next);
        } else {
            break;
        }
    }

    let nullable = |k: TypeKind| TypeExpr {
        kind: TypeKind::Nullable(Box::new(TypeExpr { kind: k, span })),
        span,
    };
    let plain = |k: TypeKind| TypeExpr { kind: k, span };

    // Pointer types -> nullable string? or opaque ptr?
    if ty.contains('*') {
        let base = ty
            .trim_end_matches('*')
            .trim()
            .replace("const", "")
            .trim()
            .to_string();
        if base == "char" && ty.matches('*').count() == 1 {
            return nullable(TypeKind::String);
        }
        return nullable(TypeKind::Ptr);
    }

    let cleaned = ty
        .replace("const ", "")
        .replace("volatile ", "")
        .replace("restrict ", "")
        .trim()
        .to_string();
    match cleaned.as_str() {
        "void" if is_return => plain(TypeKind::Void),
        "void" => nullable(TypeKind::Ptr),
        "bool" | "_Bool" => plain(TypeKind::Bool),
        "float" => plain(TypeKind::F32),
        "double" | "long double" => plain(TypeKind::Float),
        "uint8_t" | "unsigned char" => plain(TypeKind::U8),
        "int32_t" => plain(TypeKind::I32),
        "int" | "signed" | "signed int" | "short" | "short int" | "long" | "long int"
        | "long long" | "long long int" | "int8_t" | "int16_t" | "int64_t" | "uint16_t"
        | "uint32_t" | "uint64_t" | "unsigned" | "unsigned int" | "unsigned short"
        | "unsigned long" | "unsigned long long" | "size_t" | "ssize_t" | "ptrdiff_t" | "char"
        | "signed char" => plain(TypeKind::Int),
        _ => nullable(TypeKind::Ptr),
    }
}

fn normalize_c_type(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = false;
    for ch in raw.trim().chars() {
        if ch.is_whitespace() {
            if !prev_space && !out.is_empty() {
                out.push(' ');
                prev_space = true;
            }
        } else if ch == '*' {
            out.push('*');
            prev_space = false;
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

/// Parses preprocessed C11 text for simple `typedef` aliases and function prototypes.
/// Gracefully ignores inline function bodies, GNU attributes, and unsupported constructs.
pub fn parse_preprocessed_c(src: &str) -> ParsedCHeader {
    let mut header = ParsedCHeader::default();
    let mut depth: i32 = 0;
    let mut stmt = String::new();

    for ch in src.chars() {
        match ch {
            '{' => {
                depth += 1;
                if depth == 1 {
                    stmt.clear();
                }
            }
            '}' => {
                depth = (depth - 1).max(0);
                if depth == 0 {
                    stmt.clear();
                }
            }
            ';' if depth == 0 => {
                let s = stmt.trim();
                if !s.is_empty() {
                    if let Some((alias, target)) = parse_simple_typedef(s) {
                        header.typedefs.insert(alias, target);
                    } else if let Some(func) = parse_fn_prototype(s) {
                        header.functions.push(func);
                    }
                }
                stmt.clear();
            }
            _ if depth == 0 => {
                stmt.push(ch);
            }
            _ => {}
        }
    }
    header
}

fn parse_simple_typedef(stmt: &str) -> Option<(String, String)> {
    let rest = stmt.strip_prefix("typedef")?.trim();
    if rest.contains('(') || rest.contains('[') || rest.starts_with("struct ") && rest.contains('{')
    {
        return None;
    }
    let split = rest.rfind(|c: char| c.is_whitespace() || c == '*')?;
    let name = rest[split + 1..].trim();
    if !is_c_ident(name) {
        return None;
    }
    let target = rest[..=split].trim();
    if target.is_empty() {
        return None;
    }
    Some((name.to_string(), target.to_string()))
}

fn parse_fn_prototype(stmt: &str) -> Option<ParsedCFn> {
    if stmt.starts_with("typedef") || stmt.starts_with("struct ") && !stmt.contains('(') {
        return None;
    }
    let cleaned = stmt
        .strip_prefix("extern \"C\"")
        .or_else(|| stmt.strip_prefix("extern"))
        .unwrap_or(stmt)
        .trim();
    if cleaned.contains("__attribute__") || cleaned.contains("(*") {
        return None;
    }
    let open = cleaned.find('(')?;
    let close = cleaned.rfind(')')?;
    if close <= open {
        return None;
    }
    let before = cleaned[..open].trim();
    let params_str = cleaned[open + 1..close].trim();

    let name_start = before
        .rfind(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .map(|i| i + 1)
        .unwrap_or(0);
    let name = before[name_start..].trim();
    if !is_c_ident(name) {
        return None;
    }
    let ret_c_type = before[..name_start].trim();
    if ret_c_type.is_empty() || ret_c_type.contains('=') {
        return None;
    }

    let mut params = Vec::new();
    if !params_str.is_empty() && params_str != "void" {
        for (idx, part) in params_str.split(',').enumerate() {
            let p = part.trim();
            if p.is_empty() || p == "..." {
                // Skip variadic prototypes cleanly in v1.1.0.
                return None;
            }
            if let Some((pname, pty)) = split_param_name_and_type(p, idx) {
                params.push((pname, pty));
            } else {
                return None;
            }
        }
    }

    Some(ParsedCFn {
        name: name.to_string(),
        params,
        ret_c_type: ret_c_type.to_string(),
    })
}

fn split_param_name_and_type(param: &str, idx: usize) -> Option<(String, String)> {
    let p = param.trim();
    if p.contains('(') || p.contains('[') {
        return None;
    }
    // Check if trailing token looks like an identifier name rather than a type keyword.
    if let Some(pos) = p.rfind(|c: char| c.is_whitespace() || c == '*') {
        let last = p[pos + 1..].trim();
        let prefix = p[..=pos].trim();
        if !prefix.is_empty() && is_c_ident(last) && !is_c_type_keyword(last) {
            return Some((last.to_string(), prefix.to_string()));
        }
    }
    Some((format!("arg{idx}"), p.to_string()))
}

fn is_c_ident(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_c_type_keyword(s: &str) -> bool {
    matches!(
        s,
        "void"
            | "char"
            | "short"
            | "int"
            | "long"
            | "float"
            | "double"
            | "signed"
            | "unsigned"
            | "const"
            | "volatile"
            | "restrict"
            | "bool"
            | "_Bool"
            | "size_t"
            | "ssize_t"
            | "int8_t"
            | "int16_t"
            | "int32_t"
            | "int64_t"
            | "uint8_t"
            | "uint16_t"
            | "uint32_t"
            | "uint64_t"
    )
}

/// Converts a parsed C header into a Nami `ExternBlockDecl` AST node.
pub fn header_to_extern_block(
    header_name: &str,
    link: Option<String>,
    parsed: &ParsedCHeader,
    span: Span,
) -> ExternBlockDecl {
    let mut functions = Vec::with_capacity(parsed.functions.len());
    for f in &parsed.functions {
        let params = f
            .params
            .iter()
            .map(|(pname, pty)| Param {
                name: pname.clone(),
                ty: map_c_type(pty, &parsed.typedefs, false, span),
                is_view: false,
                span,
            })
            .collect();
        functions.push(ExternFnDecl {
            exported: false,
            name: f.name.clone(),
            params,
            return_type: Some(map_c_type(&f.ret_c_type, &parsed.typedefs, true, span)),
            span,
        });
    }
    ExternBlockDecl {
        abi: "C".to_string(),
        header: Some(header_name.to_string()),
        link,
        functions,
        span,
    }
}

/// Runs the active C preprocessor (`$CC -E -P` / `cl.exe /nologo /EP`) on `#include "<header>"`
/// and caches the parsed summary under `~/.cache/nami/c_import/`.
pub fn import_c_header(
    header_name: &str,
    include_dirs: &[PathBuf],
    cc: &str,
    cc_ver: &str,
) -> Result<ParsedCHeader, String> {
    let _ = Path::new(header_name);
    let inc_flags: Vec<String> = include_dirs
        .iter()
        .map(|d| format!("-I{}", d.display()))
        .collect();
    let stub = format!("#include \"{header_name}\"\n");
    let flag_refs: Vec<&str> = inc_flags.iter().map(String::as_str).collect();
    let cache_path = nami_cache_dir().and_then(|dir| {
        let cdir = dir.join("c_import");
        fs::create_dir_all(&cdir).ok()?;
        let key = sha256::runtime_cache_key(
            &[(header_name, stub.as_bytes())],
            env!("CARGO_PKG_VERSION"),
            cc,
            cc_ver,
            std::env::consts::OS,
            std::env::consts::ARCH,
            &flag_refs,
        );
        Some(cdir.join(format!("{}.cache", &key[..16])))
    });

    if let Some(ref cp) = cache_path
        && let Ok(cached) = fs::read_to_string(cp)
    {
        return Ok(parse_preprocessed_c(&cached));
    }

    let tmp_c = crate::reserve_temp_path("nami_c_import", ".c");
    fs::write(&tmp_c, stub.as_bytes())
        .map_err(|e| format!("failed to write temp file for `import c \"{header_name}\"`: {e}"))?;

    let mut cmd = Command::new(cc);
    if is_msvc_compiler(cc) {
        cmd.args(["/nologo", "/EP"]);
        for f in &inc_flags {
            cmd.arg(translate_flag_for_msvc(f));
        }
        cmd.arg(&tmp_c);
    } else {
        cmd.args(["-E", "-P"]);
        for f in &inc_flags {
            cmd.arg(f);
        }
        cmd.arg(&tmp_c);
    }
    let output = cmd.output();
    let _ = fs::remove_file(&tmp_c);

    let output = output
        .map_err(|e| format!("failed to invoke C preprocessor `{cc}` for `{header_name}`: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "failed to preprocess C header `{header_name}` via `{cc}`:\n{}",
            stderr.trim()
        ));
    }
    let preprocessed = String::from_utf8_lossy(&output.stdout).into_owned();
    if let Some(ref cp) = cache_path {
        let _ = fs::write(cp, preprocessed.as_bytes());
    }
    Ok(parse_preprocessed_c(&preprocessed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_c_prototypes_and_maps_types() {
        let src = r#"
            typedef int64_t my_i64;
            typedef struct sqlite3 sqlite3;
            int sqlite3_open(const char* filename, sqlite3** ppDb);
            int sqlite3_close(sqlite3*);
            const char* sqlite3_errmsg(sqlite3* db);
            my_i64 add_vals(my_i64 a, double b);
            static inline int helper_inline(int x) { return x + 1; }
            int printf(const char* fmt, ...);
        "#;
        let parsed = parse_preprocessed_c(src);
        assert_eq!(
            parsed.typedefs.get("my_i64").map(String::as_str),
            Some("int64_t")
        );
        let names: Vec<&str> = parsed.functions.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "sqlite3_open",
                "sqlite3_close",
                "sqlite3_errmsg",
                "add_vals"
            ]
        );
        let span = Span {
            line: 1,
            col: 1,
            start: 0,
            end: 0,
        };
        // `const char*` -> `string?`
        assert!(matches!(
            map_c_type("const char*", &parsed.typedefs, false, span).kind,
            TypeKind::Nullable(ref inner) if matches!(inner.kind, TypeKind::String)
        ));
        // `sqlite3**` -> `ptr?`
        assert!(matches!(
            map_c_type("sqlite3**", &parsed.typedefs, false, span).kind,
            TypeKind::Nullable(ref inner) if matches!(inner.kind, TypeKind::Ptr)
        ));
        // `my_i64` -> `int`
        assert_eq!(
            map_c_type("my_i64", &parsed.typedefs, false, span).kind,
            TypeKind::Int
        );
    }
}
