use super::*;

pub(crate) fn register_composite_type(
    ty: &Type,
    arr_seen: &mut BTreeSet<String>,
    arr_defs: &mut Vec<(String, Type)>,
    map_seen: &mut BTreeSet<String>,
    map_defs: &mut Vec<(String, Type, Type)>,
    opt_structs: &mut BTreeSet<String>,
) -> Result<(), CodegenError> {
    match ty {
        Type::Array(elem) => {
            register_composite_type(elem, arr_seen, arr_defs, map_seen, map_defs, opt_structs)?;
            let name = c_type_name(ty)?;
            if arr_seen.insert(name.clone()) {
                arr_defs.push((name, (**elem).clone()));
            }
        }
        Type::Map(k, v) => {
            register_composite_type(k, arr_seen, arr_defs, map_seen, map_defs, opt_structs)?;
            register_composite_type(v, arr_seen, arr_defs, map_seen, map_defs, opt_structs)?;
            let k_arr_ty = Type::Array(k.clone());
            let k_arr_name = c_type_name(&k_arr_ty)?;
            if arr_seen.insert(k_arr_name.clone()) {
                arr_defs.push((k_arr_name, (**k).clone()));
            }
            let v_arr_ty = Type::Array(v.clone());
            let v_arr_name = c_type_name(&v_arr_ty)?;
            if arr_seen.insert(v_arr_name.clone()) {
                arr_defs.push((v_arr_name, (**v).clone()));
            }
            let name = c_type_name(ty)?;
            if map_seen.insert(name.clone()) {
                map_defs.push((name, (**k).clone(), (**v).clone()));
            }
        }
        Type::Nullable(inner) => {
            register_composite_type(inner, arr_seen, arr_defs, map_seen, map_defs, opt_structs)?;
            if let Type::Named(s_name) = inner.as_ref() {
                opt_structs.insert(s_name.clone());
            }
        }
        Type::Tuple(elems) => {
            for e in elems {
                register_composite_type(e, arr_seen, arr_defs, map_seen, map_defs, opt_structs)?;
            }
        }
        _ => {}
    }
    Ok(())
}

pub(crate) fn collect_block_composite_types(
    block: &Block,
    arr_seen: &mut BTreeSet<String>,
    arr_defs: &mut Vec<(String, Type)>,
    map_seen: &mut BTreeSet<String>,
    map_defs: &mut Vec<(String, Type, Type)>,
    opt_structs: &mut BTreeSet<String>,
) -> Result<(), CodegenError> {
    for stmt in &block.stmts {
        collect_stmt_composite_types(stmt, arr_seen, arr_defs, map_seen, map_defs, opt_structs)?;
    }
    Ok(())
}

pub(crate) fn collect_stmt_composite_types(
    stmt: &Stmt,
    arr_seen: &mut BTreeSet<String>,
    arr_defs: &mut Vec<(String, Type)>,
    map_seen: &mut BTreeSet<String>,
    map_defs: &mut Vec<(String, Type, Type)>,
    opt_structs: &mut BTreeSet<String>,
) -> Result<(), CodegenError> {
    match stmt {
        Stmt::VarDecl {
            ty: Some(annot), ..
        } => {
            let resolved = resolve_type(annot);
            register_composite_type(
                &resolved,
                arr_seen,
                arr_defs,
                map_seen,
                map_defs,
                opt_structs,
            )?;
        }
        Stmt::If {
            then_block,
            else_branch,
            ..
        } => {
            collect_block_composite_types(
                then_block,
                arr_seen,
                arr_defs,
                map_seen,
                map_defs,
                opt_structs,
            )?;
            match else_branch {
                Some(ElseBranch::Block(b)) => collect_block_composite_types(
                    b,
                    arr_seen,
                    arr_defs,
                    map_seen,
                    map_defs,
                    opt_structs,
                )?,
                Some(ElseBranch::If(s)) => collect_stmt_composite_types(
                    s,
                    arr_seen,
                    arr_defs,
                    map_seen,
                    map_defs,
                    opt_structs,
                )?,
                None => {}
            }
        }
        Stmt::While { body, .. } | Stmt::ForOf { body, .. } => {
            collect_block_composite_types(
                body,
                arr_seen,
                arr_defs,
                map_seen,
                map_defs,
                opt_structs,
            )?;
        }
        Stmt::ForClassic { init, body, .. } => {
            if let Some(i) = init {
                collect_stmt_composite_types(
                    i,
                    arr_seen,
                    arr_defs,
                    map_seen,
                    map_defs,
                    opt_structs,
                )?;
            }
            collect_block_composite_types(
                body,
                arr_seen,
                arr_defs,
                map_seen,
                map_defs,
                opt_structs,
            )?;
        }
        _ => {}
    }
    Ok(())
}

pub(crate) fn c_type_name(ty: &Type) -> Result<String, CodegenError> {
    match ty {
        Type::Int => Ok("int64_t".to_string()),
        Type::I32 => Ok("int32_t".to_string()),
        Type::U8 => Ok("uint8_t".to_string()),
        Type::U32 => Ok("uint32_t".to_string()),
        Type::U64 => Ok("uint64_t".to_string()),
        Type::Float => Ok("double".to_string()),
        Type::F32 => Ok("float".to_string()),
        Type::Bool => Ok("bool".to_string()),
        Type::String => Ok("nami_str_t".to_string()),
        Type::Void => Ok("void".to_string()),
        Type::Ptr => Ok("void*".to_string()),
        Type::Error => Ok("nami_error_t".to_string()),
        Type::Named(name) => Ok(name.clone()),
        Type::Array(inner) => Ok(format!("nami_arr_{}_t", c_mangle_part(inner)?)),
        Type::Map(k, v) => Ok(format!(
            "nami_map_{}_{}_t",
            c_mangle_part(k)?,
            c_mangle_part(v)?
        )),
        Type::Promise(inner) => Ok(format!("nami_promise_{}_t", c_mangle_part(inner)?)),
        Type::Weak(inner) => match inner.as_ref() {
            Type::Named(name) => Ok(format!("nami_weak_{name}_t")),
            other => Err(CodegenError {
                message: format!("C codegen does not support weak type `weak {other}?`"),
            }),
        },
        Type::Nullable(inner) => match inner.as_ref() {
            Type::Int => Ok("nami_opt_int_t".to_string()),
            Type::I32 => Ok("nami_opt_i32_t".to_string()),
            Type::U8 => Ok("nami_opt_u8_t".to_string()),
            Type::U32 => Ok("nami_opt_u32_t".to_string()),
            Type::U64 => Ok("nami_opt_u64_t".to_string()),
            Type::Float => Ok("nami_opt_float_t".to_string()),
            Type::F32 => Ok("nami_opt_f32_t".to_string()),
            Type::Bool => Ok("nami_opt_bool_t".to_string()),
            Type::String => Ok("nami_opt_string_t".to_string()),
            Type::Ptr => Ok("nami_opt_ptr_t".to_string()),
            Type::Error => Ok("nami_opt_error_t".to_string()),
            Type::Named(name) => Ok(format!("nami_opt_{name}_t")),
            Type::Array(_) | Type::Map(_, _) => Ok(format!("nami_opt_{}_t", c_mangle_part(inner)?)),
            other => Err(CodegenError {
                message: format!("C codegen does not support nullable type `{other}?` yet"),
            }),
        },
        Type::Tuple(elems) => {
            let mut parts = Vec::with_capacity(elems.len());
            for e in elems {
                parts.push(c_mangle_part(e)?);
            }
            Ok(format!("nami_tuple_{}_t", parts.join("_")))
        }
        Type::Fn(_, _) => Ok(format!("nami_{}_t", c_mangle_part(ty)?)),
        other => Err(CodegenError {
            message: format!("C codegen does not support type `{other}` yet"),
        }),
    }
}

pub(crate) fn c_zero_value(ty: &Type) -> Result<String, CodegenError> {
    match ty {
        Type::Int => Ok("INT64_C(0)".to_string()),
        Type::I32 => Ok("INT32_C(0)".to_string()),
        Type::U8 => Ok("UINT8_C(0)".to_string()),
        Type::U32 => Ok("UINT32_C(0)".to_string()),
        Type::U64 => Ok("UINT64_C(0)".to_string()),
        Type::Float => Ok("0.0".to_string()),
        Type::F32 => Ok("0.0f".to_string()),
        Type::Bool => Ok("false".to_string()),
        Type::String => Ok("nami_str_lit(\"\")".to_string()),
        Type::Weak(_) => Ok(format!("({}){{ .ptr = NULL }}", c_type_name(ty)?)),
        Type::Nullable(_) => Ok(format!("({}){{ .has_value = false }}", c_type_name(ty)?)),
        Type::Array(_) => Ok(format!(
            "({}){{ .data = NULL, .length = 0, .cap = 0, .heap = false }}",
            c_type_name(ty)?
        )),
        Type::Map(_, _) => Ok(format!(
            "({}){{ .entries = NULL, .length = 0, .cap = 0 }}",
            c_type_name(ty)?
        )),
        Type::Named(name) => Ok(format!("({name}){{ 0 }}")),
        Type::Fn(_, _) => Ok(format!(
            "({}){{ .call = NULL, .env = NULL, .drop = NULL }}",
            c_type_name(ty)?
        )),
        other => Err(CodegenError {
            message: format!("cannot synthesize zero value for `{other}`"),
        }),
    }
}

pub(crate) fn c_mangle_part(ty: &Type) -> Result<String, CodegenError> {
    match ty {
        Type::Int => Ok("int".to_string()),
        Type::I32 => Ok("i32".to_string()),
        Type::U8 => Ok("u8".to_string()),
        Type::U32 => Ok("u32".to_string()),
        Type::U64 => Ok("u64".to_string()),
        Type::Float => Ok("float".to_string()),
        Type::F32 => Ok("f32".to_string()),
        Type::Bool => Ok("bool".to_string()),
        Type::String => Ok("string".to_string()),
        Type::Void => Ok("void".to_string()),
        Type::Ptr => Ok("ptr".to_string()),
        Type::Error => Ok("error".to_string()),
        Type::Named(name) => Ok(name.clone()),
        Type::Weak(inner) => Ok(format!("weak_{}", c_mangle_part(inner)?)),
        Type::Nullable(inner) => Ok(format!("opt_{}", c_mangle_part(inner)?)),
        Type::Array(inner) => Ok(format!("arr_{}", c_mangle_part(inner)?)),
        Type::Map(k, v) => Ok(format!("map_{}_{}", c_mangle_part(k)?, c_mangle_part(v)?)),
        Type::Promise(inner) => Ok(format!("promise_{}", c_mangle_part(inner)?)),
        Type::Tuple(elems) => {
            let mut parts = Vec::with_capacity(elems.len());
            for e in elems {
                parts.push(c_mangle_part(e)?);
            }
            Ok(format!("tuple_{}", parts.join("_")))
        }
        Type::Fn(params, ret) => {
            let mut parts = Vec::with_capacity(params.len());
            for p in params {
                parts.push(c_mangle_part(p)?);
            }
            let p_str = if parts.is_empty() {
                "void".to_string()
            } else {
                parts.join("_")
            };
            Ok(format!("fn_{p_str}_to_{}", c_mangle_part(ret)?))
        }
        other => Err(CodegenError {
            message: format!("unsupported tuple element type `{other}`"),
        }),
    }
}

pub(crate) fn c_fn_name(name: &str) -> String {
    if matches!(
        name,
        "main"
            | "exit"
            | "toInt"
            | "toI32"
            | "toU8"
            | "toU32"
            | "toU64"
            | "toFloat"
            | "toF32"
            | "toString"
            | "toBool"
            | "Error"
            | "println"
    ) {
        name.to_string()
    } else {
        format!("nami_fn_{name}")
    }
}

pub(crate) fn c_fn_name_with_std(
    name: &str,
    imported_std: &std::collections::HashMap<String, String>,
) -> String {
    if let Some(origin) = imported_std.get(name) {
        match (origin.as_str(), name) {
            // std/fs (collision-free C11 runtime symbols)
            ("std/fs", "read") => "readFile".to_string(),
            ("std/fs", "write") => "writeFile".to_string(),
            ("std/fs", "append") => "appendFile".to_string(),
            ("std/fs", "exists") => "fileExists".to_string(),
            ("std/fs", "remove") => "removeFile".to_string(),
            ("std/fs", "mkdir") => "nami_std_mkdir".to_string(),
            ("std/fs", "list") => "readDir".to_string(),
            ("std/fs", "rename") => "nami_std_rename".to_string(),
            ("std/fs", "readAsync") => "readFileAsync".to_string(),
            // std/math
            ("std/math", "PI") => "nami_std_pi".to_string(),
            ("std/math", "E") => "nami_std_e".to_string(),
            ("std/math", n) => format!("nami_std_{n}"),
            // std/time
            ("std/time", "now") => "nowMs".to_string(),
            ("std/time", "monotonic") => "monotonicMs".to_string(),
            ("std/time", "sleep") => "sleepMs".to_string(),
            ("std/time", "iso") => "formatISO".to_string(),
            ("std/time", "format") => "formatTime".to_string(),
            // std/json
            ("std/json", "parse") => "parseJSON".to_string(),
            ("std/json", "stringify") => "toJSON".to_string(),
            // std/http
            ("std/http", "get") => "httpGet".to_string(),
            ("std/http", "post") => "httpPost".to_string(),
            ("std/http", "request") => "httpRequest".to_string(),
            ("std/http", "text") => "textResponse".to_string(),
            ("std/http", "json") => "jsonResponse".to_string(),
            ("std/http", "html") => "htmlResponse".to_string(),
            ("std/http", "bytes") => "bytesResponse".to_string(),
            ("std/http", "redirect") => "redirectResponse".to_string(),
            ("std/http", "status") => "statusResponse".to_string(),
            ("std/http", "decodeURI") => "percentDecode".to_string(),
            ("std/http", "parseForm") => "parseFormUrlEncoded".to_string(),
            ("std/http", "safePath") => "normalizeSafePath".to_string(),
            ("std/http", "formatCookie") => "formatSetCookie".to_string(),
            ("std/http", "verifyCookie") => "verifySignedCookie".to_string(),
            // std/crypto
            ("std/crypto", "toHex") => "hexEncode".to_string(),
            ("std/crypto", "fromHex") => "hexDecode".to_string(),
            ("std/crypto", "toBase64") => "base64Encode".to_string(),
            ("std/crypto", "fromBase64") => "base64Decode".to_string(),
            ("std/crypto", "toBase64Url") => "base64UrlEncode".to_string(),
            ("std/crypto", "fromBase64Url") => "base64UrlDecode".to_string(),
            ("std/crypto", "timingSafeEqual") => "constantTimeEq".to_string(),
            ("std/crypto", "timingSafeEqualBytes") => "constantTimeEqBytes".to_string(),
            // std/regex
            ("std/regex", "match") => "regexMatch".to_string(),
            ("std/regex", "find") => "regexFind".to_string(),
            ("std/regex", "findAll") => "regexFindAll".to_string(),
            ("std/regex", "replace") => "regexReplace".to_string(),
            ("std/regex", "replaceAll") => "regexReplaceAll".to_string(),
            ("std/regex", "split") => "regexSplit".to_string(),
            // std/cli
            ("std/cli", "flag") => "getFlag".to_string(),
            ("std/cli", "has") => "hasFlag".to_string(),
            ("std/cli", "positionals") => "positionalArgs".to_string(),
            _ => name.to_string(),
        }
    } else {
        c_fn_name(name)
    }
}

pub(crate) fn format_var_decl(
    mutable: bool,
    ty: &Type,
    name: &str,
) -> Result<String, CodegenError> {
    let base = c_type_name(ty)?;
    if mutable || matches!(ty, Type::Array(_) | Type::Map(_, _)) {
        Ok(format!("{base} {name}"))
    } else {
        Ok(format!("const {base} {name}"))
    }
}

pub(crate) fn is_borrowed_expr(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Ident(_)
        | ExprKind::Member { .. }
        | ExprKind::OptionalMember { .. }
        | ExprKind::Index { .. } => true,
        ExprKind::Call { callee, .. } => {
            if let ExprKind::Member { property, .. } = &callee.kind {
                matches!(
                    property.as_str(),
                    "get" | "at" | "asString" | "first" | "last"
                )
            } else {
                false
            }
        }
        _ => false,
    }
}

pub(crate) fn escape_c_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}
