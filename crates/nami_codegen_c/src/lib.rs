use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::{self, Write};

mod arc;
mod async_runtime;
mod builtin_scan;
mod channel_runtime;
mod cli_runtime;
mod crypto_runtime;
mod expr;
mod fs_path_runtime;
mod helpers;
mod http_runtime;
mod ir;
mod json_runtime;
mod json_serde;
mod regex_runtime;
mod runtime;
mod stmt;
#[cfg(test)]
mod tests;
mod time_runtime;

use builtin_scan::collect_used_builtins;
use helpers::*;

use nami_parser::ast::{
    BinaryOp, BindingPattern, Block, ElseBranch, Expr, ExprKind, FunctionDecl, Item, Program, Stmt,
    SwitchArm, SwitchPattern, TagValue, TemplatePart, UnaryOp,
};
use nami_types::{
    FormatKind, InterfaceInfo, InterfaceMethodInfo, Type, block_always_exits, extract_null_check,
    infer_mutating_methods, parse_format_spec, resolve_type, stmt_always_exits, type_key,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodegenError {
    pub message: String,
}

impl fmt::Display for CodegenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Codegen error: {}", self.message)
    }
}

impl std::error::Error for CodegenError {}

pub fn emit_c(program: &Program) -> Result<String, CodegenError> {
    let mut cg = CGenerator::new();
    cg.generate(program, false)?;
    Ok(cg.out)
}

#[derive(Default, Clone, Debug)]
pub struct RuntimeCacheUnits {
    pub json_c: Option<String>,
    pub regex_c: Option<String>,
    pub json_serde_c: Option<String>,
}

pub fn emit_c_with_runtime_cache(
    program: &Program,
) -> Result<(String, RuntimeCacheUnits), CodegenError> {
    let mut cg = CGenerator::new();
    cg.external_runtime = true;
    cg.generate(program, false)?;
    let units = RuntimeCacheUnits {
        json_c: if cg.emitted_external_json {
            Some(json_runtime::standalone_json_runtime_c())
        } else {
            None
        },
        regex_c: if cg.emitted_external_regex {
            Some(regex_runtime::standalone_regex_runtime_c())
        } else {
            None
        },
        json_serde_c: if cg.emitted_external_json_serde {
            Some(json_serde::standalone_json_serde_runtime_c())
        } else {
            None
        },
    };
    Ok((cg.out, units))
}

pub fn emit_c_with_json_cache(program: &Program) -> Result<(String, Option<String>), CodegenError> {
    let (c, units) = emit_c_with_runtime_cache(program)?;
    Ok((c, units.json_c))
}

pub fn collect_link_libs(program: &Program) -> Vec<String> {
    let mut libs = Vec::new();
    for item in &program.items {
        if let Item::ExternBlock(eb) = item
            && let Some(link) = &eb.link
            && !link.is_empty()
            && !link.starts_with('-')
            && link
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-'))
            && !libs.contains(link)
        {
            libs.push(link.clone());
        }
    }
    libs
}

pub fn program_uses_async(program: &Program) -> bool {
    collect_used_builtins(program).uses_async
}

pub fn program_uses_http(program: &Program) -> bool {
    collect_used_builtins(program).uses_http()
}

pub fn program_uses_crypto(program: &Program) -> bool {
    collect_used_builtins(program).uses_crypto()
}

pub fn emit_c_tests(program: &Program) -> Result<String, CodegenError> {
    let mut cg = CGenerator::new();
    cg.generate(program, true)?;
    Ok(cg.out)
}

enum SwitchTarget {
    Return,
    AssignVar(String),
    Discard,
}

#[derive(Debug, Clone)]
struct CUnionVariant {
    tag_value: TagValue,
    fields: Vec<(String, Type)>,
}

#[derive(Debug, Clone)]
struct CUnionInfo {
    tag_field: String,
    variants: Vec<CUnionVariant>,
}

struct CGenerator {
    out: String,
    indent: usize,
    structs: HashMap<String, Vec<(String, Type)>>,
    ref_types: HashSet<String>,
    unions: HashMap<String, CUnionInfo>,
    interfaces: HashMap<String, InterfaceInfo>,
    iface_vtables_emitted: BTreeSet<(String, String)>,
    vtable_buf: String,
    json_serde_buf: String,
    json_decode_emitted: BTreeSet<String>,
    json_encode_emitted: BTreeSet<String>,
    json_serde_prelude_emitted: bool,
    extra_array_defs: Vec<(String, Type)>,
    fn_types_seen: BTreeSet<String>,
    fn_types: Vec<(String, Vec<Type>, Type)>,
    closure_buf: String,
    closure_counter: usize,
    fn_returns: HashMap<String, Type>,
    fn_params: HashMap<String, Vec<Type>>,
    imported_std: HashMap<String, String>,
    std_namespaces: HashMap<String, String>,
    extern_fns: HashMap<String, (Vec<Type>, Type)>,
    method_returns: HashMap<(String, String), Type>,
    mutating_methods: HashSet<(String, String)>,
    scopes: Vec<HashMap<String, Type>>,
    owned_scopes: Vec<Vec<(String, Type)>>,
    loop_arc_markers: Vec<usize>,
    loop_continue_labels: Vec<Option<String>>,
    narrowed_non_null: HashSet<String>,
    in_coro_params: HashSet<String>,
    in_main: bool,
    uses_async: bool,
    test_mode: bool,
    in_test_fn: bool,
    self_is_ptr: bool,
    external_runtime: bool,
    emitted_external_json: bool,
    emitted_external_regex: bool,
    emitted_external_json_serde: bool,
    current_return_ty: Type,
    tmp_counter: usize,
    allow_temp_hoist: bool,
    pending_temp_releases: Vec<(String, Type)>,
    sv_views: HashMap<String, (String, String)>,
}

impl CGenerator {
    fn new() -> Self {
        Self {
            out: String::new(),
            indent: 0,
            structs: HashMap::new(),
            ref_types: HashSet::new(),
            unions: HashMap::new(),
            interfaces: HashMap::new(),
            iface_vtables_emitted: BTreeSet::new(),
            vtable_buf: String::new(),
            json_serde_buf: String::new(),
            json_decode_emitted: BTreeSet::new(),
            json_encode_emitted: BTreeSet::new(),
            json_serde_prelude_emitted: false,
            extra_array_defs: Vec::new(),
            fn_types_seen: BTreeSet::new(),
            fn_types: Vec::new(),
            closure_buf: String::new(),
            closure_counter: 0,
            fn_returns: HashMap::new(),
            fn_params: HashMap::new(),
            imported_std: HashMap::new(),
            std_namespaces: HashMap::new(),
            extern_fns: HashMap::new(),
            method_returns: HashMap::new(),
            mutating_methods: HashSet::new(),
            scopes: Vec::new(),
            owned_scopes: Vec::new(),
            loop_arc_markers: Vec::new(),
            loop_continue_labels: Vec::new(),
            narrowed_non_null: HashSet::new(),
            in_coro_params: HashSet::new(),
            in_main: false,
            uses_async: false,
            test_mode: false,
            in_test_fn: false,
            self_is_ptr: false,
            external_runtime: false,
            emitted_external_json: false,
            emitted_external_regex: false,
            emitted_external_json_serde: false,
            current_return_ty: Type::Void,
            tmp_counter: 0,
            allow_temp_hoist: false,
            pending_temp_releases: Vec::new(),
            sv_views: HashMap::new(),
        }
    }

    fn hoist_owned_temp(&mut self, ty: &Type, expr_c: String) -> Result<String, CodegenError> {
        let tmp = self.next_tmp("ctmp");
        let c_ty = c_type_name(ty)?;
        self.write_indent();
        writeln!(self.out, "{c_ty} {tmp} = {expr_c};").unwrap();
        self.pending_temp_releases.push((tmp.clone(), ty.clone()));
        Ok(tmp)
    }

    fn flush_temp_releases(&mut self) {
        let pending = std::mem::take(&mut self.pending_temp_releases);
        for (name, ty) in pending.into_iter().rev() {
            if let Ok(Some(stmt)) = self.release_stmt_for_type(&ty, &name) {
                self.write_indent();
                writeln!(self.out, "{stmt}").unwrap();
            }
        }
    }

    fn is_niche_opt(&self, ty: &Type) -> bool {
        matches!(
            ty,
            Type::Nullable(inner)
                if matches!(inner.as_ref(), Type::Named(n) if self.ref_types.contains(n) && n != "JsonValue")
        )
    }

    fn next_tmp(&mut self, prefix: &str) -> String {
        let id = self.tmp_counter;
        self.tmp_counter += 1;
        format!("_{prefix}_{id}")
    }

    fn generate(&mut self, program: &Program, test_mode: bool) -> Result<(), CodegenError> {
        self.test_mode = test_mode;
        self.mutating_methods = infer_mutating_methods(program);

        // Register builtins + user function return types
        self.fn_returns
            .insert("toInt".to_string(), Type::Nullable(Box::new(Type::Int)));
        self.fn_returns.insert("Error".to_string(), Type::Error);
        self.fn_returns.insert("println".to_string(), Type::Void);
        self.fn_returns.insert(
            "readFile".to_string(),
            Type::Tuple(vec![Type::String, Type::Nullable(Box::new(Type::Error))]),
        );
        self.fn_returns.insert(
            "writeFile".to_string(),
            Type::Tuple(vec![Type::Bool, Type::Nullable(Box::new(Type::Error))]),
        );
        self.fn_returns
            .insert("args".to_string(), Type::Array(Box::new(Type::String)));
        self.fn_returns.insert("exit".to_string(), Type::Void);
        self.fn_returns.insert(
            "parseJSON".to_string(),
            Type::Tuple(vec![
                Type::Named("JsonValue".to_string()),
                Type::Nullable(Box::new(Type::Error)),
            ]),
        );
        self.fn_returns.insert("toJSON".to_string(), Type::String);
        self.fn_returns
            .insert("env".to_string(), Type::Nullable(Box::new(Type::String)));
        self.fn_returns.insert("fileExists".to_string(), Type::Bool);
        self.fn_returns.insert(
            "removeFile".to_string(),
            Type::Tuple(vec![Type::Bool, Type::Nullable(Box::new(Type::Error))]),
        );
        self.fn_returns.insert(
            "cwd".to_string(),
            Type::Tuple(vec![Type::String, Type::Nullable(Box::new(Type::Error))]),
        );
        self.fn_returns.insert(
            "httpGet".to_string(),
            Type::Tuple(vec![Type::String, Type::Nullable(Box::new(Type::Error))]),
        );
        self.fn_returns.insert(
            "httpPost".to_string(),
            Type::Tuple(vec![Type::String, Type::Nullable(Box::new(Type::Error))]),
        );
        self.fn_returns.insert(
            "sleepAsync".to_string(),
            Type::Promise(Box::new(Type::Void)),
        );
        self.fn_returns.insert(
            "readFileAsync".to_string(),
            Type::Promise(Box::new(Type::Tuple(vec![
                Type::String,
                Type::Nullable(Box::new(Type::Error)),
            ]))),
        );
        self.ref_types.insert("JsonValue".to_string());
        self.structs.insert(
            "JsonValue".to_string(),
            vec![("length".to_string(), Type::Int)],
        );
        let jv_ty = Type::Named("JsonValue".to_string());
        self.method_returns
            .insert(("JsonValue".to_string(), "isNull".to_string()), Type::Bool);
        self.method_returns.insert(
            ("JsonValue".to_string(), "asBool".to_string()),
            Type::Nullable(Box::new(Type::Bool)),
        );
        self.method_returns.insert(
            ("JsonValue".to_string(), "asInt".to_string()),
            Type::Nullable(Box::new(Type::Int)),
        );
        self.method_returns.insert(
            ("JsonValue".to_string(), "asFloat".to_string()),
            Type::Nullable(Box::new(Type::Float)),
        );
        self.method_returns.insert(
            ("JsonValue".to_string(), "asString".to_string()),
            Type::Nullable(Box::new(Type::String)),
        );
        self.method_returns.insert(
            ("JsonValue".to_string(), "get".to_string()),
            Type::Nullable(Box::new(jv_ty.clone())),
        );
        self.method_returns.insert(
            ("JsonValue".to_string(), "at".to_string()),
            Type::Nullable(Box::new(jv_ty)),
        );

        let mut tuple_types: BTreeSet<String> = BTreeSet::new();
        let mut tuple_defs: Vec<(String, Vec<Type>)> = Vec::new();
        let mut array_types: BTreeSet<String> = BTreeSet::new();
        let mut array_defs: Vec<(String, Type)> = Vec::new();
        let mut map_types: BTreeSet<String> = BTreeSet::new();
        let mut map_defs: Vec<(String, Type, Type)> = Vec::new();
        let mut struct_order: Vec<String> = Vec::new();
        let mut union_order: Vec<String> = Vec::new();
        let mut iface_order: Vec<String> = Vec::new();
        let mut opt_struct_types: BTreeSet<String> = BTreeSet::new();

        for item in &program.items {
            match item {
                Item::Import(_) | Item::ImportC(_) => {}
                Item::InterfaceDecl(id) => {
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
                    iface_order.push(id.name.clone());
                    self.interfaces
                        .insert(id.name.clone(), InterfaceInfo { fields, methods });
                }
                Item::UnionDecl(ud) => {
                    let tag_field = ud
                        .variants
                        .first()
                        .map(|v| v.tag_field.clone())
                        .unwrap_or_default();
                    let variants = ud
                        .variants
                        .iter()
                        .map(|v| CUnionVariant {
                            tag_value: v.tag_value.clone(),
                            fields: v
                                .fields
                                .iter()
                                .map(|(n, ty)| (n.clone(), resolve_type(ty)))
                                .collect(),
                        })
                        .collect();
                    union_order.push(ud.name.clone());
                    self.unions.insert(
                        ud.name.clone(),
                        CUnionInfo {
                            tag_field,
                            variants,
                        },
                    );
                }
                Item::ExternBlock(eb) => {
                    for ext in &eb.functions {
                        let params: Vec<Type> =
                            ext.params.iter().map(|p| resolve_type(&p.ty)).collect();
                        let ret = ext
                            .return_type
                            .as_ref()
                            .map(resolve_type)
                            .unwrap_or(Type::Void);
                        self.fn_returns.insert(ext.name.clone(), ret.clone());
                        self.fn_params.insert(ext.name.clone(), params.clone());
                        self.extern_fns.insert(ext.name.clone(), (params, ret));
                    }
                }
                Item::TypeDecl(td) => {
                    let mut fields = Vec::with_capacity(td.fields.len());
                    for f in &td.fields {
                        let base = resolve_type(&f.ty);
                        let final_ty =
                            if f.optional && !matches!(base, Type::Nullable(_) | Type::Weak(_)) {
                                Type::Nullable(Box::new(base))
                            } else {
                                base
                            };
                        register_composite_type(
                            &final_ty,
                            &mut array_types,
                            &mut array_defs,
                            &mut map_types,
                            &mut map_defs,
                            &mut opt_struct_types,
                        )?;
                        fields.push((f.name.clone(), final_ty));
                    }
                    struct_order.push(td.name.clone());
                    if td.is_ref {
                        self.ref_types.insert(td.name.clone());
                    }
                    self.structs.insert(td.name.clone(), fields);
                }
                Item::Function(func) => {
                    let ret = func
                        .return_type
                        .as_ref()
                        .map(resolve_type)
                        .unwrap_or(Type::Void);
                    self.register_fn_types_in_type(&ret)?;
                    register_composite_type(
                        &ret,
                        &mut array_types,
                        &mut array_defs,
                        &mut map_types,
                        &mut map_defs,
                        &mut opt_struct_types,
                    )?;
                    if let Type::Tuple(ref elems) = ret {
                        let name = c_type_name(&ret)?;
                        if tuple_types.insert(name.clone()) {
                            tuple_defs.push((name, elems.clone()));
                        }
                    }
                    for p in &func.params {
                        let p_ty = resolve_type(&p.ty);
                        self.register_fn_types_in_type(&p_ty)?;
                        register_composite_type(
                            &p_ty,
                            &mut array_types,
                            &mut array_defs,
                            &mut map_types,
                            &mut map_defs,
                            &mut opt_struct_types,
                        )?;
                        if let Type::Tuple(ref elems) = p_ty {
                            let name = c_type_name(&p_ty)?;
                            if tuple_types.insert(name.clone()) {
                                tuple_defs.push((name, elems.clone()));
                            }
                        }
                    }
                    collect_block_composite_types(
                        &func.body,
                        &mut array_types,
                        &mut array_defs,
                        &mut map_types,
                        &mut map_defs,
                        &mut opt_struct_types,
                    )?;
                    if let Some(ref recv_expr) = func.receiver {
                        let recv_key = type_key(&resolve_type(recv_expr));
                        self.method_returns
                            .insert((recv_key, func.name.clone()), ret);
                    } else {
                        self.fn_params.insert(
                            func.name.clone(),
                            func.params.iter().map(|p| resolve_type(&p.ty)).collect(),
                        );
                        self.fn_returns.insert(func.name.clone(), ret);
                    }
                }
                Item::TestDecl(td) => {
                    if test_mode {
                        collect_block_composite_types(
                            &td.body,
                            &mut array_types,
                            &mut array_defs,
                            &mut map_types,
                            &mut map_defs,
                            &mut opt_struct_types,
                        )?;
                    }
                }
            }
        }

        let used = collect_used_builtins(program);
        self.imported_std = used.imported_std.clone();
        self.std_namespaces = used.std_namespaces.clone();
        for (sym, mod_path) in &self.imported_std {
            if let Some(m) = nami_types::stdlib::resolve_std_module(mod_path)
                && let Some((_, sig)) = m.functions.iter().find(|(n, _)| *n == sym.as_str())
            {
                self.fn_returns.insert(sym.clone(), sig.return_type.clone());
                self.fn_params.insert(sym.clone(), sig.params.clone());
                if matches!(
                    sym.as_str(),
                    "serve" | "serveOn" | "textResponse" | "jsonResponse" | "statusResponse"
                ) {
                    for td in &m.types {
                        if !self.structs.contains_key(td.name) {
                            self.structs.insert(
                                td.name.to_string(),
                                td.fields
                                    .iter()
                                    .map(|f| (f.name.clone(), f.ty.clone()))
                                    .collect(),
                            );
                        }
                    }
                }
            }
        }
        if used.needs_posix() {
            writeln!(
                self.out,
                "#if defined(__APPLE__) && !defined(_DARWIN_C_SOURCE)"
            )
            .unwrap();
            writeln!(self.out, "#define _DARWIN_C_SOURCE 1").unwrap();
            writeln!(self.out, "#endif").unwrap();
            writeln!(
                self.out,
                "#if defined(__linux__) && !defined(_DEFAULT_SOURCE)"
            )
            .unwrap();
            writeln!(self.out, "#define _DEFAULT_SOURCE 1").unwrap();
            writeln!(self.out, "#endif").unwrap();
            writeln!(self.out, "#ifndef _POSIX_C_SOURCE").unwrap();
            writeln!(self.out, "#define _POSIX_C_SOURCE 200809L").unwrap();
            writeln!(self.out, "#endif").unwrap();
        }
        writeln!(self.out, "#include <ctype.h>").unwrap();
        writeln!(self.out, "#include <errno.h>").unwrap();
        writeln!(self.out, "#include <inttypes.h>").unwrap();
        writeln!(self.out, "#include <math.h>").unwrap();
        writeln!(self.out, "#include <stdarg.h>").unwrap();
        writeln!(self.out, "#include <stdbool.h>").unwrap();
        writeln!(self.out, "#include <stdint.h>").unwrap();
        writeln!(self.out, "#include <stdio.h>").unwrap();
        writeln!(self.out, "#include <stdlib.h>").unwrap();
        writeln!(self.out, "#include <string.h>").unwrap();
        writeln!(self.out).unwrap();

        // Compile-time ARC string runtime (100% pure ISO C11; rc == NULL for static literals)
        writeln!(self.out, "#ifdef NAMI_ARC_DEBUG").unwrap();
        writeln!(self.out, "static int64_t nami_arc_live = 0;").unwrap();
        writeln!(self.out, "#endif").unwrap();
        writeln!(
            self.out,
            "#if defined(__GNUC__) || defined(__clang__)\nstatic __attribute__((cold, noinline, noreturn)) void nami_oom(void) {{ fprintf(stderr, \"panic: out of memory\\n\"); exit(1); }}\nstatic __attribute__((cold, noinline, noreturn)) void nami_oob(void) {{ fprintf(stderr, \"panic: index out of bounds\\n\"); exit(1); }}\n#else\nstatic void nami_oom(void) {{ fprintf(stderr, \"panic: out of memory\\n\"); exit(1); }}\nstatic void nami_oob(void) {{ fprintf(stderr, \"panic: index out of bounds\\n\"); exit(1); }}\n#endif"
        )
        .unwrap();
        writeln!(
            self.out,
            "typedef struct {{ const char* ptr; int64_t* rc; }} nami_str_t;"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline nami_str_t nami_str_lit(const char* s) {{ return (nami_str_t){{ .ptr = s, .rc = NULL }}; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline nami_str_t nami_str_retain(nami_str_t s) {{ if (s.rc) (*s.rc)++; return s; }}"
        )
        .unwrap();
        // Single-allocation layout: [int64_t rc][char bytes...], so `free(s.rc)` frees both.
        writeln!(
            self.out,
            "static inline nami_str_t nami_str_alloc(size_t size, char** out_buf) {{ unsigned char* raw = (unsigned char*)malloc(sizeof(int64_t) + size); if (!raw) {{ *out_buf = NULL; return nami_str_lit(\"\"); }} int64_t* rc = (int64_t*)raw; *rc = 1; *out_buf = (char*)(raw + sizeof(int64_t));\n#ifdef NAMI_ARC_DEBUG\n    nami_arc_live++;\n#endif\n    return (nami_str_t){{ .ptr = *out_buf, .rc = rc }}; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void nami_str_release(nami_str_t s) {{"
        )
        .unwrap();
        writeln!(self.out, "    if (s.rc && --(*s.rc) == 0) {{").unwrap();
        writeln!(self.out, "        free(s.rc);").unwrap();
        writeln!(self.out, "        #ifdef NAMI_ARC_DEBUG").unwrap();
        writeln!(self.out, "        nami_arc_live--;").unwrap();
        writeln!(self.out, "        #endif").unwrap();
        writeln!(self.out, "    }}").unwrap();
        writeln!(self.out, "}}").unwrap();
        writeln!(
            self.out,
            "static inline nami_str_t nami_str_concat(nami_str_t a, nami_str_t b, bool drop_a, bool drop_b) {{ size_t la = strlen(a.ptr); size_t lb = strlen(b.ptr); char* buf = NULL; nami_str_t res = nami_str_alloc(la + lb + 1, &buf); if (!buf) {{ if (drop_a) nami_str_release(a); if (drop_b) nami_str_release(b); return res; }} memcpy(buf, a.ptr, la); memcpy(buf + la, b.ptr, lb); buf[la + lb] = '\\0'; if (drop_a) nami_str_release(a); if (drop_b) nami_str_release(b); return res; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline bool nami_str_eq(nami_str_t a, nami_str_t b, bool drop_a, bool drop_b) {{ bool eq = strcmp(a.ptr, b.ptr) == 0; if (drop_a) nami_str_release(a); if (drop_b) nami_str_release(b); return eq; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline nami_str_t nami_i64_to_str(int64_t v) {{ char tmp[24]; uint64_t u = (v < 0) ? ((uint64_t)(-(v + 1)) + UINT64_C(1)) : (uint64_t)v; char* p = tmp + sizeof(tmp); do {{ *--p = (char)('0' + (u % 10)); u /= 10; }} while (u != 0); if (v < 0) *--p = '-'; size_t len = (size_t)((tmp + sizeof(tmp)) - p); char* buf = NULL; nami_str_t res = nami_str_alloc(len + 1, &buf); if (buf) {{ memcpy(buf, p, len); buf[len] = '\\0'; }} return res; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline int64_t nami_div_i64(int64_t a, int64_t b) {{ if (b == 0) {{ fprintf(stderr, \"panic: division by zero\\n\"); exit(1); }} if (a == INT64_MIN && b == -1) {{ return INT64_MIN; }} return a / b; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline int64_t nami_mod_i64(int64_t a, int64_t b) {{ if (b == 0) {{ fprintf(stderr, \"panic: modulo by zero\\n\"); exit(1); }} if (a == INT64_MIN && b == -1) {{ return 0; }} return a % b; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline int32_t nami_div_i32(int32_t a, int32_t b) {{ if (b == 0) {{ fprintf(stderr, \"panic: division by zero\\n\"); exit(1); }} if (a == INT32_MIN && b == -1) {{ return INT32_MIN; }} return a / b; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline int32_t nami_mod_i32(int32_t a, int32_t b) {{ if (b == 0) {{ fprintf(stderr, \"panic: modulo by zero\\n\"); exit(1); }} if (a == INT32_MIN && b == -1) {{ return 0; }} return a % b; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline uint64_t nami_div_u64(uint64_t a, uint64_t b) {{ if (b == 0) {{ fprintf(stderr, \"panic: division by zero\\n\"); exit(1); }} return a / b; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline uint64_t nami_mod_u64(uint64_t a, uint64_t b) {{ if (b == 0) {{ fprintf(stderr, \"panic: modulo by zero\\n\"); exit(1); }} return a % b; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline uint32_t nami_div_u32(uint32_t a, uint32_t b) {{ if (b == 0) {{ fprintf(stderr, \"panic: division by zero\\n\"); exit(1); }} return a / b; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline uint32_t nami_mod_u32(uint32_t a, uint32_t b) {{ if (b == 0) {{ fprintf(stderr, \"panic: modulo by zero\\n\"); exit(1); }} return a % b; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline uint8_t nami_div_u8(uint8_t a, uint8_t b) {{ if (b == 0) {{ fprintf(stderr, \"panic: division by zero\\n\"); exit(1); }} return (uint8_t)(a / b); }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline uint8_t nami_mod_u8(uint8_t a, uint8_t b) {{ if (b == 0) {{ fprintf(stderr, \"panic: modulo by zero\\n\"); exit(1); }} return (uint8_t)(a % b); }}"
        )
        .unwrap();
        // Safe float -> integer narrowing (NaN -> 0, IEEE-754 >= 2^63 / >= 2^64 clamp boundaries)
        writeln!(
            self.out,
            "static inline int64_t nami_float_to_i64(double v) {{ if (v != v) return 0; if (v >= 9223372036854775808.0) return INT64_MAX; if (v <= -9223372036854775808.0) return INT64_MIN; return (int64_t)v; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline uint64_t nami_float_to_u64(double v) {{ if (v != v || v <= 0.0) return 0; if (v >= 18446744073709551616.0) return UINT64_MAX; return (uint64_t)v; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline int32_t nami_float_to_i32(double v) {{ if (v != v) return 0; if (v >= 2147483647.0) return INT32_MAX; if (v <= -2147483648.0) return INT32_MIN; return (int32_t)v; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline uint32_t nami_float_to_u32(double v) {{ if (v != v || v <= 0.0) return 0; if (v >= 4294967295.0) return UINT32_MAX; return (uint32_t)v; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline uint8_t nami_float_to_u8(double v) {{ if (v != v || v <= 0.0) return 0; if (v >= 255.0) return 255; return (uint8_t)v; }}"
        )
        .unwrap();
        // Safe shifts: logical for << and unsigned >>, arithmetic for signed >>
        writeln!(
            self.out,
            "static inline int64_t nami_shl_i64(int64_t a, int64_t s) {{ if (s < 0 || s >= 64) return 0; return (int64_t)((uint64_t)a << (unsigned)s); }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline int64_t nami_shr_i64(int64_t a, int64_t s) {{ if (s < 0) return 0; if (s >= 64) return a < 0 ? -1 : 0; if (a >= 0) return (int64_t)((uint64_t)a >> (unsigned)s); return (int64_t)(~((~(uint64_t)a) >> (unsigned)s)); }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline int32_t nami_shl_i32(int32_t a, int64_t s) {{ if (s < 0 || s >= 32) return 0; return (int32_t)((uint32_t)a << (unsigned)s); }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline int32_t nami_shr_i32(int32_t a, int64_t s) {{ if (s < 0) return 0; if (s >= 32) return a < 0 ? -1 : 0; if (a >= 0) return (int32_t)((uint32_t)a >> (unsigned)s); return (int32_t)(~((~(uint32_t)a) >> (unsigned)s)); }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline uint64_t nami_shl_u64(uint64_t a, int64_t s) {{ if (s < 0 || s >= 64) return 0; return a << (unsigned)s; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline uint64_t nami_shr_u64(uint64_t a, int64_t s) {{ if (s < 0 || s >= 64) return 0; return a >> (unsigned)s; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline uint32_t nami_shl_u32(uint32_t a, int64_t s) {{ if (s < 0 || s >= 32) return 0; return a << (unsigned)s; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline uint32_t nami_shr_u32(uint32_t a, int64_t s) {{ if (s < 0 || s >= 32) return 0; return a >> (unsigned)s; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline uint8_t nami_shl_u8(uint8_t a, int64_t s) {{ if (s < 0 || s >= 8) return 0; return (uint8_t)((uint32_t)a << (unsigned)s); }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline uint8_t nami_shr_u8(uint8_t a, int64_t s) {{ if (s < 0 || s >= 8) return 0; return (uint8_t)((uint32_t)a >> (unsigned)s); }}"
        )
        .unwrap();
        writeln!(self.out).unwrap();

        // Core runtime types (stack value types)
        writeln!(self.out, "static int nami_argc = 0;").unwrap();
        writeln!(self.out, "static char** nami_argv = NULL;").unwrap();
        writeln!(
            self.out,
            "typedef struct {{ nami_str_t message; }} nami_error_t;"
        )
        .unwrap();
        writeln!(
            self.out,
            "typedef struct {{ bool has_value; int64_t value; }} nami_opt_int_t;"
        )
        .unwrap();
        writeln!(
            self.out,
            "typedef struct {{ bool has_value; int32_t value; }} nami_opt_i32_t;"
        )
        .unwrap();
        writeln!(
            self.out,
            "typedef struct {{ bool has_value; uint8_t value; }} nami_opt_u8_t;"
        )
        .unwrap();
        writeln!(
            self.out,
            "typedef struct {{ bool has_value; uint32_t value; }} nami_opt_u32_t;"
        )
        .unwrap();
        writeln!(
            self.out,
            "typedef struct {{ bool has_value; uint64_t value; }} nami_opt_u64_t;"
        )
        .unwrap();
        writeln!(
            self.out,
            "typedef struct {{ bool has_value; double value; }} nami_opt_float_t;"
        )
        .unwrap();
        writeln!(
            self.out,
            "typedef struct {{ bool has_value; float value; }} nami_opt_f32_t;"
        )
        .unwrap();
        writeln!(
            self.out,
            "typedef struct {{ bool has_value; bool value; }} nami_opt_bool_t;"
        )
        .unwrap();
        writeln!(
            self.out,
            "typedef struct {{ bool has_value; nami_str_t value; }} nami_opt_string_t;"
        )
        .unwrap();
        writeln!(
            self.out,
            "typedef struct {{ bool has_value; nami_error_t value; }} nami_opt_error_t;"
        )
        .unwrap();
        writeln!(
            self.out,
            "typedef struct {{ bool has_value; void* value; }} nami_opt_ptr_t;"
        )
        .unwrap();

        // Emit `extern "C"` headers and safe ABI wrapper shims.
        if !self.extern_fns.is_empty() {
            let mut seen_headers = HashSet::new();
            for item in &program.items {
                if let Item::ExternBlock(eb) = item
                    && let Some(hdr) = &eb.header
                    && seen_headers.insert(hdr.clone())
                {
                    let include_line = if hdr.contains('/') {
                        format!("#include \"{hdr}\"")
                    } else {
                        format!("#include <{hdr}>")
                    };
                    writeln!(self.out, "{include_line}").unwrap();
                }
            }
            writeln!(self.out).unwrap();
            writeln!(
                self.out,
                "static inline nami_str_t nami_ext_cstr_copy(const char* s) {{"
            )
            .unwrap();
            writeln!(self.out, "    if (!s) return nami_str_lit(\"\");").unwrap();
            writeln!(self.out, "    size_t n = strlen(s);").unwrap();
            writeln!(
                self.out,
                "    char* buf = NULL; nami_str_t res = nami_str_alloc(n + 1, &buf);"
            )
            .unwrap();
            writeln!(self.out, "    if (buf) memcpy(buf, s, n + 1);").unwrap();
            writeln!(self.out, "    return res;").unwrap();
            writeln!(self.out, "}}").unwrap();
            writeln!(
                self.out,
                "static inline nami_opt_string_t nami_ext_cstr_copy_opt(const char* s) {{"
            )
            .unwrap();
            writeln!(
                self.out,
                "    if (!s) return (nami_opt_string_t){{ .has_value = false }};"
            )
            .unwrap();
            writeln!(
                self.out,
                "    return (nami_opt_string_t){{ .has_value = true, .value = nami_ext_cstr_copy(s) }};"
            )
            .unwrap();
            writeln!(self.out, "}}").unwrap();

            for item in &program.items {
                let Item::ExternBlock(eb) = item else {
                    continue;
                };
                for ext in &eb.functions {
                    let ret = ext
                        .return_type
                        .as_ref()
                        .map(resolve_type)
                        .unwrap_or(Type::Void);
                    let ret_c = c_type_name(&ret)?;
                    let mut sig_params = Vec::with_capacity(ext.params.len());
                    let mut call_args = Vec::with_capacity(ext.params.len());
                    for (i, p) in ext.params.iter().enumerate() {
                        let pty = resolve_type(&p.ty);
                        let pty_c = c_type_name(&pty)?;
                        let pname = format!("_ep{i}");
                        sig_params.push(format!("{pty_c} {pname}"));
                        match pty {
                            Type::String => call_args.push(format!("{pname}.ptr")),
                            Type::Nullable(inner) if *inner == Type::Ptr => {
                                call_args
                                    .push(format!("({pname}.has_value ? {pname}.value : NULL)"));
                            }
                            _ => call_args.push(pname),
                        }
                    }
                    let call_expr = format!("{}({})", ext.name, call_args.join(", "));
                    writeln!(
                        self.out,
                        "static inline {ret_c} nami_ext_{}({}) {{",
                        ext.name,
                        sig_params.join(", ")
                    )
                    .unwrap();
                    match &ret {
                        Type::Void => writeln!(self.out, "    {call_expr};").unwrap(),
                        Type::String => {
                            writeln!(self.out, "    return nami_ext_cstr_copy({call_expr});")
                                .unwrap();
                        }
                        Type::Nullable(inner) if **inner == Type::String => {
                            writeln!(self.out, "    return nami_ext_cstr_copy_opt({call_expr});")
                                .unwrap();
                        }
                        Type::Nullable(inner) if **inner == Type::Ptr => {
                            writeln!(self.out, "    void* _er = {call_expr};").unwrap();
                            writeln!(
                                self.out,
                                "    return (nami_opt_ptr_t){{ .has_value = (_er != NULL), .value = _er }};"
                            )
                            .unwrap();
                        }
                        _ => writeln!(self.out, "    return {call_expr};").unwrap(),
                    }
                    writeln!(self.out, "}}").unwrap();
                }
            }
            writeln!(self.out).unwrap();
        }

        // Emit runtime helpers only when actually referenced by the AST
        let uses_read_file = used.read_file || used.uses_async;
        let uses_write_file = used.write_file;
        let uses_args = used.args;
        let uses_split = used.split;
        self.uses_async = used.uses_async;
        let uses_json = used.json;
        let uses_env = used.env;
        let uses_io_extra = used.io_extra;
        let uses_fs_extra = used.fs_extra;
        let uses_path = used.path;
        let uses_strings_utf8 = used.strings_utf8;
        let uses_math = used.math;
        let uses_time = used.time;
        let uses_file_exists = used.file_exists;
        let uses_remove_file = used.remove_file;
        let uses_cwd = used.cwd;
        let uses_http = used.http;
        let uses_http_client_ex = used.http_client_ex;
        let uses_http_server = used.http_server;
        let uses_crypto = used.crypto;
        let uses_regex = used.regex;
        let uses_cli = used.cli;
        let uses_cli_parse_flags = used.cli_parse_flags;
        if uses_http_client_ex {
            for sname in ["HttpClientRequest", "HttpClientResponse"] {
                if !struct_order.iter().any(|s| s == sname)
                    && let Some(m) = nami_types::stdlib::resolve_std_module("std/http")
                    && let Some(td) = m.types.iter().find(|t| t.name == sname)
                {
                    let fields: Vec<(String, Type)> = td
                        .fields
                        .iter()
                        .map(|f| (f.name.clone(), f.ty.clone()))
                        .collect();
                    for (_, fty) in &fields {
                        register_composite_type(
                            fty,
                            &mut array_types,
                            &mut array_defs,
                            &mut map_types,
                            &mut map_defs,
                            &mut opt_struct_types,
                        )?;
                    }
                    struct_order.push(sname.to_string());
                    self.structs.insert(sname.to_string(), fields);
                }
            }
            let t_ty = Type::Tuple(vec![
                Type::Named("HttpClientResponse".to_string()),
                Type::Nullable(Box::new(Type::Error)),
            ]);
            let t_name = c_type_name(&t_ty)?;
            if tuple_types.insert(t_name.clone()) {
                tuple_defs.push((
                    t_name,
                    vec![
                        Type::Named("HttpClientResponse".to_string()),
                        Type::Nullable(Box::new(Type::Error)),
                    ],
                ));
            }
        }
        if uses_http_server {
            for sname in [
                "HttpHeader",
                "HttpRequest",
                "HttpResponse",
                "CookieOptions",
                "FormPart",
                "ServeOptions",
            ] {
                if !struct_order.iter().any(|s| s == sname)
                    && let Some(m) = nami_types::stdlib::resolve_std_module("std/http")
                    && let Some(td) = m.types.iter().find(|t| t.name == sname)
                {
                    let fields: Vec<(String, Type)> = td
                        .fields
                        .iter()
                        .map(|f| (f.name.clone(), f.ty.clone()))
                        .collect();
                    for (_, fty) in &fields {
                        register_composite_type(
                            fty,
                            &mut array_types,
                            &mut array_defs,
                            &mut map_types,
                            &mut map_defs,
                            &mut opt_struct_types,
                        )?;
                    }
                    struct_order.push(sname.to_string());
                    self.structs.insert(sname.to_string(), fields);
                }
            }
            let arr_part_ty = Type::Array(Box::new(Type::Named("FormPart".to_string())));
            register_composite_type(
                &arr_part_ty,
                &mut array_types,
                &mut array_defs,
                &mut map_types,
                &mut map_defs,
                &mut opt_struct_types,
            )?;
            let tp_ty = Type::Tuple(vec![
                arr_part_ty.clone(),
                Type::Nullable(Box::new(Type::Error)),
            ]);
            let tp_name = c_type_name(&tp_ty)?;
            if tuple_types.insert(tp_name.clone()) {
                tuple_defs.push((
                    tp_name,
                    vec![arr_part_ty, Type::Nullable(Box::new(Type::Error))],
                ));
            }
            let h_ty = Type::Fn(
                vec![Type::Named("HttpRequest".to_string())],
                Box::new(Type::Named("HttpResponse".to_string())),
            );
            self.register_fn_types_in_type(&h_ty)?;
        }
        if uses_crypto {
            let arr_u8_ty = Type::Array(Box::new(Type::U8));
            register_composite_type(
                &arr_u8_ty,
                &mut array_types,
                &mut array_defs,
                &mut map_types,
                &mut map_defs,
                &mut opt_struct_types,
            )?;
            let t_ty = Type::Tuple(vec![
                arr_u8_ty.clone(),
                Type::Nullable(Box::new(Type::Error)),
            ]);
            let t_name = c_type_name(&t_ty)?;
            if tuple_types.insert(t_name.clone()) {
                tuple_defs.push((
                    t_name,
                    vec![arr_u8_ty, Type::Nullable(Box::new(Type::Error))],
                ));
            }
        }
        if uses_read_file || uses_cwd || uses_http || uses_http_server || uses_crypto || uses_regex
        {
            let t_ty = Type::Tuple(vec![Type::String, Type::Nullable(Box::new(Type::Error))]);
            let t_name = c_type_name(&t_ty)?;
            if tuple_types.insert(t_name.clone()) {
                tuple_defs.push((
                    t_name,
                    vec![Type::String, Type::Nullable(Box::new(Type::Error))],
                ));
            }
        }
        if uses_write_file || uses_remove_file || uses_fs_extra || uses_http_server || uses_regex {
            let t_ty = Type::Tuple(vec![Type::Bool, Type::Nullable(Box::new(Type::Error))]);
            let t_name = c_type_name(&t_ty)?;
            if tuple_types.insert(t_name.clone()) {
                tuple_defs.push((
                    t_name,
                    vec![Type::Bool, Type::Nullable(Box::new(Type::Error))],
                ));
            }
        }
        if uses_regex {
            let opt_str_ty = Type::Nullable(Box::new(Type::String));
            let arr_str_ty = Type::Array(Box::new(Type::String));
            register_composite_type(
                &arr_str_ty,
                &mut array_types,
                &mut array_defs,
                &mut map_types,
                &mut map_defs,
                &mut opt_struct_types,
            )?;
            for inner in [opt_str_ty, arr_str_ty] {
                let t_ty = Type::Tuple(vec![inner.clone(), Type::Nullable(Box::new(Type::Error))]);
                let t_name = c_type_name(&t_ty)?;
                if tuple_types.insert(t_name.clone()) {
                    tuple_defs.push((t_name, vec![inner, Type::Nullable(Box::new(Type::Error))]));
                }
            }
        }
        if uses_cli {
            let arr_str_ty = Type::Array(Box::new(Type::String));
            register_composite_type(
                &arr_str_ty,
                &mut array_types,
                &mut array_defs,
                &mut map_types,
                &mut map_defs,
                &mut opt_struct_types,
            )?;
            if uses_cli_parse_flags {
                let map_ss_ty = Type::Map(Box::new(Type::String), Box::new(Type::String));
                register_composite_type(
                    &map_ss_ty,
                    &mut array_types,
                    &mut array_defs,
                    &mut map_types,
                    &mut map_defs,
                    &mut opt_struct_types,
                )?;
            }
        }
        if uses_args || uses_split || uses_fs_extra || uses_strings_utf8 {
            let a_ty = Type::Array(Box::new(Type::String));
            let a_name = c_type_name(&a_ty)?;
            if array_types.insert(a_name.clone()) {
                array_defs.push((a_name, Type::String));
            }
        }
        if uses_fs_extra {
            let t_ty = Type::Tuple(vec![
                Type::Array(Box::new(Type::String)),
                Type::Nullable(Box::new(Type::Error)),
            ]);
            let t_name = c_type_name(&t_ty)?;
            if tuple_types.insert(t_name.clone()) {
                tuple_defs.push((
                    t_name,
                    vec![
                        Type::Array(Box::new(Type::String)),
                        Type::Nullable(Box::new(Type::Error)),
                    ],
                ));
            }
        }
        if uses_json {
            let t_ty = Type::Tuple(vec![
                Type::Named("JsonValue".to_string()),
                Type::Nullable(Box::new(Type::Error)),
            ]);
            let t_name = c_type_name(&t_ty)?;
            if tuple_types.insert(t_name.clone()) {
                tuple_defs.push((
                    t_name,
                    vec![
                        Type::Named("JsonValue".to_string()),
                        Type::Nullable(Box::new(Type::Error)),
                    ],
                ));
            }
            let mut decode_tys = Vec::new();
            json_serde::collect_json_decode_types(program, &mut decode_tys);
            for dty in decode_tys {
                register_composite_type(
                    &dty,
                    &mut array_types,
                    &mut array_defs,
                    &mut map_types,
                    &mut map_defs,
                    &mut opt_struct_types,
                )?;
                let dtup = Type::Tuple(vec![dty.clone(), Type::Nullable(Box::new(Type::Error))]);
                let dtup_name = c_type_name(&dtup)?;
                if tuple_types.insert(dtup_name.clone()) {
                    tuple_defs.push((dtup_name, vec![dty, Type::Nullable(Box::new(Type::Error))]));
                }
            }
            writeln!(self.out, "typedef struct nami_json_box_s nami_json_box_t;").unwrap();
            writeln!(self.out, "typedef nami_json_box_t* JsonValue;").unwrap();
            writeln!(
                self.out,
                "typedef struct {{ bool has_value; JsonValue value; }} nami_opt_JsonValue_t;"
            )
            .unwrap();
            writeln!(
                self.out,
                "struct nami_json_box_s {{ int64_t rc; int tag; int64_t length; union {{ bool b; int64_t i; double f; nami_str_t s; struct {{ JsonValue* items; int64_t cap; }} arr; struct {{ nami_str_t* keys; JsonValue* vals; int64_t cap; int64_t* buckets; int64_t bucket_cap; }} obj; }} data; }};"
            )
            .unwrap();
            let json_decl_prefix = if self.external_runtime {
                ""
            } else {
                "static inline "
            };
            writeln!(
                self.out,
                "{json_decl_prefix}JsonValue JsonValue_retain(JsonValue v);"
            )
            .unwrap();
            writeln!(
                self.out,
                "{json_decl_prefix}void JsonValue_release(JsonValue* p);"
            )
            .unwrap();
            writeln!(
                self.out,
                "{json_decl_prefix}nami_opt_JsonValue_t nami_opt_JsonValue_t_retain(nami_opt_JsonValue_t o);"
            )
            .unwrap();
            writeln!(
                self.out,
                "{json_decl_prefix}void nami_opt_JsonValue_t_release(nami_opt_JsonValue_t* o);"
            )
            .unwrap();
        }

        // Phase 1a: forward-declare all struct, union, array, and map typedefs first
        let mut emitted_typedefs: BTreeSet<String> = BTreeSet::new();
        for s_name in &struct_order {
            if self.ref_types.contains(s_name) {
                writeln!(self.out, "typedef struct {s_name}_box_s {s_name}_box;").unwrap();
                writeln!(self.out, "typedef {s_name}_box* {s_name};").unwrap();
                writeln!(
                    self.out,
                    "typedef struct {{ {s_name} ptr; }} nami_weak_{s_name}_t;"
                )
                .unwrap();
                if s_name == "JsonValue" {
                    writeln!(
                        self.out,
                        "typedef struct {{ bool has_value; {s_name} value; }} nami_opt_{s_name}_t;"
                    )
                    .unwrap();
                } else {
                    writeln!(self.out, "typedef {s_name} nami_opt_{s_name}_t;").unwrap();
                }
                opt_struct_types.insert(s_name.clone());
            } else {
                writeln!(self.out, "typedef struct {s_name}_s {s_name};").unwrap();
            }
        }
        for u_name in &union_order {
            writeln!(self.out, "typedef struct {u_name}_s {u_name};").unwrap();
        }
        for (arr_name, _) in &array_defs {
            writeln!(self.out, "typedef struct {arr_name}_s {arr_name};").unwrap();
        }
        for (map_name, _, _) in &map_defs {
            writeln!(self.out, "typedef struct {map_name}_s {map_name};").unwrap();
        }
        // Phase 1a-ii: emit interfaces (fat pointer + vtable structs; only use pointers to structs/unions)
        for i_name in &iface_order {
            let info = self.interfaces.get(i_name).unwrap();
            let mut vt_fields = Vec::new();
            for (fname, fty) in &info.fields {
                vt_fields.push(format!(
                    "{} (*get_{fname})(const void* data);",
                    c_type_name(fty)?
                ));
            }
            for m in &info.methods {
                let mut p_types = vec!["const void* data".to_string()];
                for pt in &m.params {
                    p_types.push(c_type_name(pt)?);
                }
                vt_fields.push(format!(
                    "{} (*{})({});",
                    c_type_name(&m.return_type)?,
                    m.name,
                    p_types.join(", ")
                ));
            }
            writeln!(
                self.out,
                "typedef struct {{ {} }} {i_name}_vtable_t;",
                vt_fields.join(" ")
            )
            .unwrap();
            writeln!(
                self.out,
                "typedef struct {{ const void* data; const {i_name}_vtable_t* vtable; }} {i_name};"
            )
            .unwrap();
        }
        // Phase 1b: emit array and map struct bodies (pointer-only, safe with forward-declared structs/unions)
        for (arr_name, elem_ty) in &array_defs {
            self.emit_array_typedef(
                arr_name,
                elem_ty,
                &mut emitted_typedefs,
                &mut opt_struct_types,
            )?;
        }
        for (map_name, key_ty, val_ty) in &map_defs {
            self.emit_map_typedef(
                map_name,
                key_ty,
                val_ty,
                &mut emitted_typedefs,
                &mut opt_struct_types,
            )?;
        }
        // Emit opt wrappers for arrays and maps before struct bodies so optional array/map fields compile in C11
        for (arr_name, elem_ty) in &array_defs {
            let arr_opt_key = format!("arr_{}", c_mangle_part(elem_ty)?);
            if opt_struct_types.insert(arr_opt_key.clone()) {
                writeln!(
                    self.out,
                    "typedef struct {{ bool has_value; {arr_name} value; }} nami_opt_{arr_opt_key}_t;"
                )
                .unwrap();
            }
        }
        for (map_name, key_ty, val_ty) in &map_defs {
            let map_opt_key = format!("map_{}_{}", c_mangle_part(key_ty)?, c_mangle_part(val_ty)?);
            if opt_struct_types.insert(map_opt_key.clone()) {
                writeln!(
                    self.out,
                    "typedef struct {{ bool has_value; {map_name} value; }} nami_opt_{map_opt_key}_t;"
                )
                .unwrap();
            }
        }
        // Phase 1c: emit struct and union bodies (may embed arrays and maps by value)
        for s_name in &struct_order {
            let fields = self.structs.get(s_name).unwrap();
            let rendered: Result<Vec<String>, CodegenError> = fields
                .iter()
                .map(|(fname, fty)| Ok(format!("{} {fname};", c_type_name(fty)?)))
                .collect();
            if self.ref_types.contains(s_name) {
                let mut box_fields = vec![
                    "int64_t strong_rc;".to_string(),
                    "int64_t weak_rc;".to_string(),
                ];
                box_fields.extend(rendered?);
                writeln!(
                    self.out,
                    "struct {s_name}_box_s {{ {} }};",
                    box_fields.join(" ")
                )
                .unwrap();
            } else {
                writeln!(self.out, "struct {s_name}_s {{ {} }};", rendered?.join(" ")).unwrap();
                if opt_struct_types.contains(s_name) {
                    writeln!(
                        self.out,
                        "typedef struct {{ bool has_value; {s_name} value; }} nami_opt_{s_name}_t;"
                    )
                    .unwrap();
                }
            }
        }
        for u_name in &union_order {
            let info = self.unions.get(u_name).unwrap();
            let mut variant_structs = Vec::new();
            for (idx, v) in info.variants.iter().enumerate() {
                if v.fields.is_empty() {
                    variant_structs.push(format!("struct {{ char _empty; }} v{idx};"));
                } else {
                    let f_strs: Result<Vec<String>, CodegenError> = v
                        .fields
                        .iter()
                        .map(|(fnm, fty)| Ok(format!("{} {fnm};", c_type_name(fty)?)))
                        .collect();
                    variant_structs.push(format!("struct {{ {} }} v{idx};", f_strs?.join(" ")));
                }
            }
            writeln!(
                self.out,
                "struct {u_name}_s {{ int tag; union {{ {} }} data; }};",
                variant_structs.join(" ")
            )
            .unwrap();
        }
        // Phase 1c-ii: emit opt wrappers for interfaces referenced by arrays/maps
        for i_name in &iface_order {
            if opt_struct_types.contains(i_name) {
                writeln!(
                    self.out,
                    "typedef struct {{ bool has_value; {i_name} value; }} nami_opt_{i_name}_t;"
                )
                .unwrap();
            }
        }
        // Emit tuple definitions (after struct, union, array, and map bodies so `[T, Error?]` compiles in C11)
        for (name, elems) in &tuple_defs {
            let fields: Result<Vec<String>, CodegenError> = elems
                .iter()
                .enumerate()
                .map(|(i, ty)| Ok(format!("{} v{i};", c_type_name(ty)?)))
                .collect();
            writeln!(
                self.out,
                "typedef struct {{ {} }} {name};",
                fields?.join(" ")
            )
            .unwrap();
        }
        // Phase 1d: forward-declare recursive retain/release & clone/free helpers
        // so arbitrarily nested structs, unions, tuples, optionals, arrays, and maps compile in ISO C11.
        writeln!(
            self.out,
            "static inline nami_error_t nami_error_t_retain(nami_error_t e);"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void nami_error_t_release(nami_error_t* e);"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline nami_opt_string_t nami_opt_string_t_retain(nami_opt_string_t o);"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void nami_opt_string_t_release(nami_opt_string_t* o);"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline nami_opt_error_t nami_opt_error_t_retain(nami_opt_error_t o);"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void nami_opt_error_t_release(nami_opt_error_t* o);"
        )
        .unwrap();
        for (name, elems) in &tuple_defs {
            if elems.iter().any(|e| self.type_has_heap(e)) {
                writeln!(self.out, "static inline {name} {name}_retain({name} v);").unwrap();
                writeln!(self.out, "static inline void {name}_release({name}* v);").unwrap();
            }
        }
        for s_name in &struct_order {
            let fields = self.structs.get(s_name).unwrap().clone();
            if self.ref_types.contains(s_name) {
                writeln!(
                    self.out,
                    "static inline {s_name} {s_name}_new({s_name}_box init);"
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static inline {s_name} {s_name}_retain({s_name} v);"
                )
                .unwrap();
                writeln!(self.out, "static void {s_name}_release({s_name}* v);").unwrap();
                writeln!(self.out, "static inline nami_weak_{s_name}_t nami_weak_{s_name}_t_from_strong({s_name} p);").unwrap();
                writeln!(self.out, "static inline nami_weak_{s_name}_t nami_weak_{s_name}_t_retain(nami_weak_{s_name}_t w);").unwrap();
                writeln!(
                    self.out,
                    "static inline void nami_weak_{s_name}_t_release(nami_weak_{s_name}_t* w);"
                )
                .unwrap();
                writeln!(self.out, "static inline nami_opt_{s_name}_t nami_weak_{s_name}_t_load(nami_weak_{s_name}_t w);").unwrap();
                writeln!(self.out, "static inline nami_opt_{s_name}_t nami_opt_{s_name}_t_retain(nami_opt_{s_name}_t o);").unwrap();
                writeln!(
                    self.out,
                    "static inline void nami_opt_{s_name}_t_release(nami_opt_{s_name}_t* o);"
                )
                .unwrap();
            } else if fields.iter().any(|(_, fty)| self.type_has_heap(fty)) {
                writeln!(
                    self.out,
                    "static inline {s_name} {s_name}_retain({s_name} v);"
                )
                .unwrap();
                writeln!(self.out, "static void {s_name}_release({s_name}* v);").unwrap();
                if opt_struct_types.contains(s_name) {
                    writeln!(self.out, "static inline nami_opt_{s_name}_t nami_opt_{s_name}_t_retain(nami_opt_{s_name}_t o);").unwrap();
                    writeln!(
                        self.out,
                        "static inline void nami_opt_{s_name}_t_release(nami_opt_{s_name}_t* o);"
                    )
                    .unwrap();
                }
            }
        }
        for u_name in &union_order {
            let info = self.unions.get(u_name).unwrap().clone();
            if info
                .variants
                .iter()
                .any(|v| v.fields.iter().any(|(_, fty)| self.type_has_heap(fty)))
            {
                writeln!(
                    self.out,
                    "static inline {u_name} {u_name}_retain({u_name} v);"
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static inline void {u_name}_release({u_name}* v);"
                )
                .unwrap();
            }
        }
        for (arr_name, elem_ty) in &array_defs {
            let arr_opt_key = format!("arr_{}", c_mangle_part(elem_ty)?);
            if opt_struct_types.contains(&arr_opt_key) {
                writeln!(self.out, "static inline nami_opt_{arr_opt_key}_t nami_opt_{arr_opt_key}_t_retain(nami_opt_{arr_opt_key}_t o);").unwrap();
                writeln!(self.out, "static inline void nami_opt_{arr_opt_key}_t_release(nami_opt_{arr_opt_key}_t* o);").unwrap();
            }
            writeln!(
                self.out,
                "static inline void {arr_name}_free({arr_name}* a);"
            )
            .unwrap();
            writeln!(
                self.out,
                "static inline {arr_name} {arr_name}_clone({arr_name} a);"
            )
            .unwrap();
        }
        for (map_name, key_ty, val_ty) in &map_defs {
            let map_opt_key = format!("map_{}_{}", c_mangle_part(key_ty)?, c_mangle_part(val_ty)?);
            if opt_struct_types.contains(&map_opt_key) {
                writeln!(self.out, "static inline nami_opt_{map_opt_key}_t nami_opt_{map_opt_key}_t_retain(nami_opt_{map_opt_key}_t o);").unwrap();
                writeln!(self.out, "static inline void nami_opt_{map_opt_key}_t_release(nami_opt_{map_opt_key}_t* o);").unwrap();
            }
            writeln!(
                self.out,
                "static inline void {map_name}_free({map_name}* m);"
            )
            .unwrap();
            writeln!(
                self.out,
                "static inline {map_name} {map_name}_clone({map_name} m);"
            )
            .unwrap();
        }
        if !map_defs.is_empty() {
            writeln!(
                self.out,
                "static inline uint64_t nami_hash_str(nami_str_t s) {{ uint64_t h = UINT64_C(14695981039346656037); for (const unsigned char* p = (const unsigned char*)s.ptr; *p; p++) {{ h ^= *p; h *= UINT64_C(1099511628211); }} return h; }}"
            )
            .unwrap();
            writeln!(
                self.out,
                "static inline uint64_t nami_hash_int(int64_t x) {{ uint64_t z = (uint64_t)x + UINT64_C(0x9e3779b97f4a7c15); z = (z ^ (z >> 30)) * UINT64_C(0xbf58476d1ce4e5b9); z = (z ^ (z >> 27)) * UINT64_C(0x94d049bb133111eb); return z ^ (z >> 31); }}"
            )
            .unwrap();
            writeln!(
                self.out,
                "static inline uint64_t nami_hash_bool(bool b) {{ return b ? UINT64_C(1) : UINT64_C(0); }}"
            )
            .unwrap();
        }
        // Phase 2: emit array runtime helpers (skipping typedef since already emitted)
        for (arr_name, elem_ty) in &array_defs {
            self.emit_array_runtime_helpers(arr_name, elem_ty)?;
        }
        // Phase 3: emit map runtime helpers
        for (map_name, key_ty, val_ty) in &map_defs {
            self.emit_map_runtime_helpers(map_name, key_ty, val_ty)?;
        }
        // Phase 4: emit recursive retain/release helpers for error, tuples, structs, unions, and optionals
        if used.uses_async {
            writeln!(self.out, "{}", async_runtime::ASYNC_RUNTIME_C).unwrap();
            let mut emitted_promises: BTreeSet<String> = BTreeSet::new();
            emitted_promises.insert("nami_promise_void_t".to_string());
            emitted_promises.insert("nami_promise_tuple_string_opt_error_t".to_string());
            for item in &program.items {
                if let Item::Function(func) = item
                    && let Some(rt) = &func.return_type
                    && let Type::Promise(inner) = resolve_type(rt)
                {
                    let pty = Type::Promise(inner.clone());
                    let pname = c_type_name(&pty)?;
                    if emitted_promises.insert(pname.clone()) {
                        let inner_c = c_type_name(&inner)?;
                        writeln!(
                            self.out,
                            "typedef struct {{ nami_async_job_t* job; int resolved; {inner_c} value; }} {pname};"
                        )
                        .unwrap();
                    }
                }
            }
            writeln!(self.out).unwrap();
        }
        if uses_http {
            self.out.push_str(http_runtime::HTTP_RUNTIME_C);
        }
        if uses_json {
            if self.external_runtime {
                self.emitted_external_json = true;
                self.out.push_str(json_runtime::JSON_RUNTIME_DECLS_C);
            } else {
                self.out.push_str(json_runtime::JSON_RUNTIME_C);
            }
        }
        self.emit_composite_arc_helpers(
            &tuple_defs,
            &struct_order,
            &union_order,
            &array_defs,
            &map_defs,
            &opt_struct_types,
        )?;
        writeln!(self.out).unwrap();

        // Builtin helpers (pure ISO C11)
        writeln!(
            self.out,
            "static inline int64_t nami_opt_int_or(nami_opt_int_t o, int64_t fb) {{ return o.has_value ? o.value : fb; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline double nami_opt_float_or(nami_opt_float_t o, double fb) {{ return o.has_value ? o.value : fb; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline bool nami_opt_bool_or(nami_opt_bool_t o, bool fb) {{ return o.has_value ? o.value : fb; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline nami_str_t nami_opt_string_or(nami_opt_string_t o, nami_str_t fb) {{ return o.has_value ? nami_str_retain(o.value) : fb; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline nami_opt_int_t toInt(nami_str_t str) {{"
        )
        .unwrap();
        writeln!(self.out, "    const char* s = str.ptr;").unwrap();
        writeln!(
            self.out,
            "    if (!s || *s == '\\0') return (nami_opt_int_t){{ .has_value = false, .value = 0 }};"
        )
        .unwrap();
        writeln!(self.out, "    char* end = NULL;").unwrap();
        writeln!(self.out, "    errno = 0;").unwrap();
        writeln!(self.out, "    long long val = strtoll(s, &end, 10);").unwrap();
        writeln!(
            self.out,
            "    if (errno != 0 || end == s || *end != '\\0') return (nami_opt_int_t){{ .has_value = false, .value = 0 }};"
        )
        .unwrap();
        writeln!(
            self.out,
            "    return (nami_opt_int_t){{ .has_value = true, .value = (int64_t)val }};"
        )
        .unwrap();
        writeln!(self.out, "}}").unwrap();
        writeln!(
            self.out,
            "static inline nami_opt_float_t toFloat(nami_str_t str) {{"
        )
        .unwrap();
        writeln!(self.out, "    const char* s = str.ptr;").unwrap();
        writeln!(
            self.out,
            "    if (!s || *s == '\\0') return (nami_opt_float_t){{ .has_value = false, .value = 0.0 }};"
        )
        .unwrap();
        writeln!(self.out, "    char* end = NULL;").unwrap();
        writeln!(self.out, "    errno = 0;").unwrap();
        writeln!(self.out, "    double val = strtod(s, &end);").unwrap();
        writeln!(
            self.out,
            "    if (errno != 0 || end == s || *end != '\\0') return (nami_opt_float_t){{ .has_value = false, .value = 0.0 }};"
        )
        .unwrap();
        writeln!(
            self.out,
            "    return (nami_opt_float_t){{ .has_value = true, .value = val }};"
        )
        .unwrap();
        writeln!(self.out, "}}").unwrap();
        writeln!(self.out).unwrap();

        writeln!(
            self.out,
            "static inline nami_str_t nami_format(const char* fmt, ...) {{"
        )
        .unwrap();
        writeln!(self.out, "    char sbuf[256];").unwrap();
        writeln!(self.out, "    va_list args, args_copy;").unwrap();
        writeln!(self.out, "    va_start(args, fmt);").unwrap();
        writeln!(self.out, "    va_copy(args_copy, args);").unwrap();
        writeln!(
            self.out,
            "    int len = vsnprintf(sbuf, sizeof(sbuf), fmt, args);"
        )
        .unwrap();
        writeln!(self.out, "    va_end(args);").unwrap();
        writeln!(
            self.out,
            "    if (len < 0) {{ va_end(args_copy); return nami_str_lit(\"\"); }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "    char* buf = NULL; nami_str_t res = nami_str_alloc((size_t)len + 1, &buf);"
        )
        .unwrap();
        writeln!(
            self.out,
            "    if (!buf) {{ va_end(args_copy); return res; }}"
        )
        .unwrap();
        writeln!(self.out, "    if ((size_t)len < sizeof(sbuf)) {{").unwrap();
        writeln!(self.out, "        memcpy(buf, sbuf, (size_t)len + 1);").unwrap();
        writeln!(self.out, "    }} else {{").unwrap();
        writeln!(
            self.out,
            "        vsnprintf(buf, (size_t)len + 1, fmt, args_copy);"
        )
        .unwrap();
        writeln!(self.out, "    }}").unwrap();
        writeln!(self.out, "    va_end(args_copy);").unwrap();
        writeln!(self.out, "    return res;").unwrap();
        writeln!(self.out, "}}").unwrap();
        writeln!(self.out).unwrap();

        // Format helpers for template string specifiers (`${expr:spec}`).
        if used.fmt_spec {
            writeln!(self.out, "static nami_str_t nami_fmt_int_ex(int64_t v, int base, int upper, int width, int zero_pad, int bit_width, int is_unsigned) {{").unwrap();
            writeln!(self.out, "    char raw[72];").unwrap();
            writeln!(self.out, "    int rlen = 0;").unwrap();
            writeln!(self.out, "    int is_neg = 0;").unwrap();
            writeln!(self.out, "    uint64_t uval = 0;").unwrap();
            writeln!(self.out, "    uint64_t mask = (bit_width == 8) ? UINT64_C(0xFF) : (bit_width == 32) ? UINT64_C(0xFFFFFFFF) : ~UINT64_C(0);").unwrap();
            writeln!(self.out, "    if (is_unsigned) {{").unwrap();
            writeln!(self.out, "        uval = ((uint64_t)v) & mask;").unwrap();
            writeln!(self.out, "    }} else if (base == 10) {{").unwrap();
            writeln!(self.out, "        is_neg = (v < 0);").unwrap();
            writeln!(
                self.out,
                "        uval = is_neg ? ((uint64_t)0 - (uint64_t)v) : (uint64_t)v;"
            )
            .unwrap();
            writeln!(self.out, "    }} else {{").unwrap();
            writeln!(self.out, "        uval = ((uint64_t)v) & mask;").unwrap();
            writeln!(self.out, "    }}").unwrap();
            writeln!(
                self.out,
                "    const char* digits = upper ? \"0123456789ABCDEF\" : \"0123456789abcdef\";"
            )
            .unwrap();
            writeln!(self.out, "    do {{").unwrap();
            writeln!(
                self.out,
                "        raw[rlen++] = digits[uval % (uint64_t)base];"
            )
            .unwrap();
            writeln!(self.out, "        uval /= (uint64_t)base;").unwrap();
            writeln!(self.out, "    }} while (uval != 0);").unwrap();
            writeln!(self.out, "    int content_len = rlen + (is_neg ? 1 : 0);").unwrap();
            writeln!(
                self.out,
                "    int pad = (width > content_len) ? (width - content_len) : 0;"
            )
            .unwrap();
            writeln!(self.out, "    int total = content_len + pad;").unwrap();
            writeln!(
                self.out,
                "    char* buf = NULL; nami_str_t res = nami_str_alloc((size_t)total + 1, &buf);"
            )
            .unwrap();
            writeln!(self.out, "    if (!buf) return res;").unwrap();
            writeln!(self.out, "    int p = 0;").unwrap();
            writeln!(self.out, "    if (zero_pad) {{").unwrap();
            writeln!(self.out, "        if (is_neg) buf[p++] = '-';").unwrap();
            writeln!(
                self.out,
                "        for (int i = 0; i < pad; i++) buf[p++] = '0';"
            )
            .unwrap();
            writeln!(self.out, "    }} else {{").unwrap();
            writeln!(
                self.out,
                "        for (int i = 0; i < pad; i++) buf[p++] = ' ';"
            )
            .unwrap();
            writeln!(self.out, "        if (is_neg) buf[p++] = '-';").unwrap();
            writeln!(self.out, "    }}").unwrap();
            writeln!(
                self.out,
                "    for (int i = rlen - 1; i >= 0; i--) buf[p++] = raw[i];"
            )
            .unwrap();
            writeln!(self.out, "    buf[p] = '\\0';").unwrap();
            writeln!(self.out, "    return res;").unwrap();
            writeln!(self.out, "}}").unwrap();
            writeln!(self.out).unwrap();

            writeln!(self.out, "static nami_str_t nami_fmt_float(double v, int width, int precision, int zero_pad) {{").unwrap();
            writeln!(self.out, "    char fmt[24];").unwrap();
            writeln!(self.out, "    if (width > 0 && zero_pad) snprintf(fmt, sizeof(fmt), \"%%0%d.%df\", width, precision);").unwrap();
            writeln!(self.out, "    else if (width > 0) snprintf(fmt, sizeof(fmt), \"%%%d.%df\", width, precision);").unwrap();
            writeln!(
                self.out,
                "    else snprintf(fmt, sizeof(fmt), \"%%.%df\", precision);"
            )
            .unwrap();
            writeln!(self.out, "    int len = snprintf(NULL, 0, fmt, v);").unwrap();
            writeln!(self.out, "    if (len < 0) return nami_str_lit(\"\");").unwrap();
            writeln!(
                self.out,
                "    char* buf = NULL; nami_str_t res = nami_str_alloc((size_t)len + 1, &buf);"
            )
            .unwrap();
            writeln!(self.out, "    if (!buf) return res;").unwrap();
            writeln!(self.out, "    snprintf(buf, (size_t)len + 1, fmt, v);").unwrap();
            writeln!(self.out, "    return res;").unwrap();
            writeln!(self.out, "}}").unwrap();
            writeln!(self.out).unwrap();
            self.out.push_str(
                r#"static inline size_t nami_buf_int(char* dst, int64_t v, int base, int upper, int width, int zero_pad, int bit_width) {
    static const char dl[] = "0123456789abcdef";
    static const char du[] = "0123456789ABCDEF";
    const char* digits = upper ? du : dl;
    char raw[70];
    int rlen = 0;
    int is_neg = 0;
    uint64_t u;
    if (base == 10 && v < 0) {
        is_neg = 1;
        u = (uint64_t)(-(v + 1)) + UINT64_C(1);
    } else {
        u = (uint64_t)v;
        if (bit_width == 8) u &= UINT64_C(0xFF);
        else if (bit_width == 32) u &= UINT64_C(0xFFFFFFFF);
    }
    if (u == 0) {
        raw[rlen++] = '0';
    } else {
        while (u > 0) { raw[rlen++] = digits[u % (uint64_t)base]; u /= (uint64_t)base; }
    }
    int core = rlen + is_neg;
    int pad = (width > core) ? (width - core) : 0;
    size_t p = 0;
    if (zero_pad) {
        if (is_neg) dst[p++] = '-';
        for (int i = 0; i < pad; i++) dst[p++] = '0';
    } else {
        for (int i = 0; i < pad; i++) dst[p++] = ' ';
        if (is_neg) dst[p++] = '-';
    }
    for (int i = rlen - 1; i >= 0; i--) dst[p++] = raw[i];
    return p;
}
"#,
            );
        }

        if uses_read_file
            || uses_write_file
            || uses_file_exists
            || uses_remove_file
            || uses_cwd
            || uses_fs_extra
        {
            self.emit_fs_win32_helpers();
        }
        if uses_read_file {
            writeln!(
                self.out,
                "static inline nami_tuple_string_opt_error_t readFile(nami_str_t path) {{ FILE* f = nami_fopen_utf8(path.ptr, \"rb\"); if (!f) {{ return (nami_tuple_string_opt_error_t){{ .v0 = nami_str_lit(\"\"), .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = nami_str_lit(\"failed to open file\") }} }} }}; }} fseek(f, 0, SEEK_END); long sz = ftell(f); fseek(f, 0, SEEK_SET); if (sz < 0) {{ fclose(f); return (nami_tuple_string_opt_error_t){{ .v0 = nami_str_lit(\"\"), .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = nami_str_lit(\"failed to stat file\") }} }} }}; }} char* buf = NULL; nami_str_t content = nami_str_alloc((size_t)sz + 1, &buf); if (!buf) {{ fclose(f); return (nami_tuple_string_opt_error_t){{ .v0 = nami_str_lit(\"\"), .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = nami_str_lit(\"out of memory\") }} }} }}; }} size_t nread = fread(buf, 1, (size_t)sz, f); buf[nread] = '\\0'; fclose(f); return (nami_tuple_string_opt_error_t){{ .v0 = content, .v1 = (nami_opt_error_t){{ .has_value = false }} }}; }}"
            )
            .unwrap();
        }
        if uses_write_file {
            writeln!(
                self.out,
                "static inline nami_tuple_bool_opt_error_t writeFile(nami_str_t path, nami_str_t content) {{ FILE* f = nami_fopen_utf8(path.ptr, \"wb\"); if (!f) {{ return (nami_tuple_bool_opt_error_t){{ .v0 = false, .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = nami_str_lit(\"failed to write file\") }} }} }}; }} size_t len = strlen(content.ptr); size_t nw = fwrite(content.ptr, 1, len, f); fclose(f); if (nw != len) {{ return (nami_tuple_bool_opt_error_t){{ .v0 = false, .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = nami_str_lit(\"incomplete write\") }} }} }}; }} return (nami_tuple_bool_opt_error_t){{ .v0 = true, .v1 = (nami_opt_error_t){{ .has_value = false }} }}; }}"
            )
            .unwrap();
        }
        if uses_args {
            writeln!(
                self.out,
                "static inline nami_arr_string_t args(void) {{ nami_arr_string_t out = (nami_arr_string_t){{ .data = NULL, .length = 0, .cap = 0, .heap = false }}; for (int i = 0; i < nami_argc; i++) {{ nami_arr_string_t_push(&out, nami_str_lit(nami_argv[i])); }} return out; }}"
            )
            .unwrap();
        }
        if uses_env {
            writeln!(
                self.out,
                "static inline nami_opt_string_t env(nami_str_t name) {{ const char* val = getenv(name.ptr); if (!val) return (nami_opt_string_t){{ .has_value = false, .value = nami_str_lit(\"\") }}; return (nami_opt_string_t){{ .has_value = true, .value = nami_str_lit(val) }}; }}"
            )
            .unwrap();
        }
        if uses_io_extra {
            self.emit_io_extra_runtime();
        }
        if uses_fs_extra {
            self.emit_fs_extra_runtime();
        }
        if uses_path {
            self.emit_path_runtime();
        }
        if uses_strings_utf8 {
            self.emit_strings_utf8_runtime();
        }
        if uses_math {
            self.emit_math_runtime();
        }
        if uses_time {
            self.emit_time_runtime();
        }
        if uses_crypto {
            self.emit_crypto_runtime();
        }
        if uses_regex {
            self.emit_regex_runtime();
        }
        if uses_cli {
            self.emit_cli_runtime(uses_cli_parse_flags);
        }
        if uses_file_exists {
            writeln!(
                self.out,
                "static inline bool fileExists(nami_str_t path) {{ FILE* f = nami_fopen_utf8(path.ptr, \"rb\"); if (!f) return false; fclose(f); return true; }}"
            )
            .unwrap();
        }
        if uses_remove_file {
            writeln!(
                self.out,
                "#ifdef _WIN32\nstatic inline nami_tuple_bool_opt_error_t removeFile(nami_str_t path) {{ wchar_t* wp = nami_utf8_to_wide(path.ptr); if (!wp) return (nami_tuple_bool_opt_error_t){{ .v0 = false, .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = nami_str_lit(\"invalid UTF-8 path\") }} }} }}; BOOL ok = DeleteFileW(wp); DWORD err = ok ? 0 : GetLastError(); free(wp); if (ok) return (nami_tuple_bool_opt_error_t){{ .v0 = true, .v1 = (nami_opt_error_t){{ .has_value = false }} }}; return (nami_tuple_bool_opt_error_t){{ .v0 = false, .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = nami_win32_err_str(err) }} }} }}; }}\n#else\nstatic inline nami_tuple_bool_opt_error_t removeFile(nami_str_t path) {{ if (remove(path.ptr) == 0) {{ return (nami_tuple_bool_opt_error_t){{ .v0 = true, .v1 = (nami_opt_error_t){{ .has_value = false }} }}; }} const char* msg = strerror(errno); size_t n = strlen(msg); char* buf = NULL; nami_str_t es = nami_str_alloc(n + 1, &buf); if (buf) memcpy(buf, msg, n + 1); return (nami_tuple_bool_opt_error_t){{ .v0 = false, .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = es }} }} }}; }}\n#endif"
            )
            .unwrap();
        }
        if uses_cwd {
            writeln!(self.out, "#ifdef _WIN32").unwrap();
            writeln!(self.out, "#include <direct.h>").unwrap();
            writeln!(
                self.out,
                "static inline nami_tuple_string_opt_error_t cwd(void) {{ size_t cap = 256; while (cap <= 65536) {{ wchar_t* tmp = (wchar_t*)malloc(cap * sizeof(wchar_t)); if (!tmp) return (nami_tuple_string_opt_error_t){{ .v0 = nami_str_lit(\"\"), .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = nami_str_lit(\"out of memory\") }} }} }}; if (_wgetcwd(tmp, (int)cap) != NULL) {{ nami_str_t s = nami_wide_to_utf8(tmp); free(tmp); return (nami_tuple_string_opt_error_t){{ .v0 = s, .v1 = (nami_opt_error_t){{ .has_value = false }} }}; }} int err = errno; free(tmp); if (err != ERANGE) {{ return (nami_tuple_string_opt_error_t){{ .v0 = nami_str_lit(\"\"), .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = nami_str_lit(\"failed to get cwd\") }} }} }}; }} cap *= 2; }} return (nami_tuple_string_opt_error_t){{ .v0 = nami_str_lit(\"\"), .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = nami_str_lit(\"failed to get cwd\") }} }} }}; }}"
            )
            .unwrap();
            writeln!(self.out, "#else").unwrap();
            writeln!(self.out, "#include <unistd.h>").unwrap();
            writeln!(
                self.out,
                "static inline nami_tuple_string_opt_error_t cwd(void) {{ size_t cap = 256; while (cap <= 65536) {{ char* tmp = (char*)malloc(cap); if (!tmp) return (nami_tuple_string_opt_error_t){{ .v0 = nami_str_lit(\"\"), .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = nami_str_lit(\"out of memory\") }} }} }}; if (getcwd(tmp, cap) != NULL) {{ size_t n = strlen(tmp); char* buf = NULL; nami_str_t s = nami_str_alloc(n + 1, &buf); if (buf) memcpy(buf, tmp, n + 1); free(tmp); return (nami_tuple_string_opt_error_t){{ .v0 = s, .v1 = (nami_opt_error_t){{ .has_value = false }} }}; }} int err = errno; free(tmp); if (err != ERANGE) {{ const char* msg = strerror(err); size_t mn = strlen(msg); char* mbuf = NULL; nami_str_t ms = nami_str_alloc(mn + 1, &mbuf); if (mbuf) memcpy(mbuf, msg, mn + 1); return (nami_tuple_string_opt_error_t){{ .v0 = nami_str_lit(\"\"), .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = ms }} }} }}; }} cap *= 2; }} return (nami_tuple_string_opt_error_t){{ .v0 = nami_str_lit(\"\"), .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = nami_str_lit(\"failed to get cwd\") }} }} }}; }}"
            )
            .unwrap();
            writeln!(self.out, "#endif").unwrap();
        }
        writeln!(
            self.out,
            "static inline nami_str_t nami_str_trim(nami_str_t s) {{ const char* start = s.ptr; while (*start && isspace((unsigned char)*start)) start++; const char* end = start + strlen(start); while (end > start && isspace((unsigned char)end[-1])) end--; size_t len = (size_t)(end - start); char* buf = NULL; nami_str_t res = nami_str_alloc(len + 1, &buf); if (!buf) return res; memcpy(buf, start, len); buf[len] = '\\0'; return res; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline nami_str_t nami_str_toUpper(nami_str_t s) {{ size_t len = strlen(s.ptr); char* buf = NULL; nami_str_t res = nami_str_alloc(len + 1, &buf); if (!buf) return res; for (size_t i = 0; i < len; i++) buf[i] = (char)toupper((unsigned char)s.ptr[i]); buf[len] = '\\0'; return res; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline nami_str_t nami_str_toLower(nami_str_t s) {{ size_t len = strlen(s.ptr); char* buf = NULL; nami_str_t res = nami_str_alloc(len + 1, &buf); if (!buf) return res; for (size_t i = 0; i < len; i++) buf[i] = (char)tolower((unsigned char)s.ptr[i]); buf[len] = '\\0'; return res; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline bool nami_str_includes(nami_str_t s, nami_str_t sub) {{ return strstr(s.ptr, sub.ptr) != NULL; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline bool nami_str_startsWith(nami_str_t s, nami_str_t pre) {{ size_t plen = strlen(pre.ptr); return strncmp(s.ptr, pre.ptr, plen) == 0; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline bool nami_str_endsWith(nami_str_t s, nami_str_t suf) {{ size_t slen = strlen(s.ptr); size_t xlen = strlen(suf.ptr); if (xlen > slen) return false; return strcmp(s.ptr + slen - xlen, suf.ptr) == 0; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline nami_str_t nami_str_replace(nami_str_t s, nami_str_t from, nami_str_t to) {{ size_t flen = strlen(from.ptr); if (flen == 0) return nami_str_retain(s); size_t tlen = strlen(to.ptr); size_t slen = strlen(s.ptr); size_t count = 0; const char* p = s.ptr; while ((p = strstr(p, from.ptr)) != NULL) {{ count++; p += flen; }} if (count == 0) return nami_str_retain(s); if (tlen > flen && count > (SIZE_MAX - slen - 1) / (tlen - flen)) {{ fprintf(stderr, \"panic: string replace size overflow\\n\"); exit(1); }} size_t total = (tlen >= flen) ? (slen + count * (tlen - flen) + 1) : (slen - count * (flen - tlen) + 1); char* buf = NULL; nami_str_t res = nami_str_alloc(total, &buf); if (!buf) return res; char* out = buf; p = s.ptr; const char* hit; while ((hit = strstr(p, from.ptr)) != NULL) {{ size_t n = (size_t)(hit - p); memcpy(out, p, n); out += n; memcpy(out, to.ptr, tlen); out += tlen; p = hit + flen; }} size_t rem = strlen(p); memcpy(out, p, rem); out[rem] = '\\0'; return res; }}"
        )
        .unwrap();
        if uses_split {
            writeln!(
                self.out,
                "static inline nami_arr_string_t nami_str_split(nami_str_t s, nami_str_t sep) {{ nami_arr_string_t out = (nami_arr_string_t){{ .data = NULL, .length = 0, .cap = 0, .heap = false }}; size_t slen = strlen(sep.ptr); if (slen == 0) {{ nami_arr_string_t_push(&out, s); return out; }} const char* p = s.ptr; const char* hit; if (slen == 1) {{ char ch = sep.ptr[0]; while ((hit = strchr(p, ch)) != NULL) {{ size_t n = (size_t)(hit - p); char* buf = NULL; nami_str_t part = nami_str_alloc(n + 1, &buf); if (buf) {{ memcpy(buf, p, n); buf[n] = '\\0'; }} if (!out.heap || out.length >= out.cap) {{ nami_arr_string_t_reserve(&out, out.cap == 0 ? 16 : out.cap * 2); }} out.data[out.length++] = part; p = hit + 1; }} }} else {{ while ((hit = strstr(p, sep.ptr)) != NULL) {{ size_t n = (size_t)(hit - p); char* buf = NULL; nami_str_t part = nami_str_alloc(n + 1, &buf); if (buf) {{ memcpy(buf, p, n); buf[n] = '\\0'; }} if (!out.heap || out.length >= out.cap) {{ nami_arr_string_t_reserve(&out, out.cap == 0 ? 16 : out.cap * 2); }} out.data[out.length++] = part; p = hit + slen; }} }} size_t n = strlen(p); char* buf = NULL; nami_str_t part = nami_str_alloc(n + 1, &buf); if (buf) {{ memcpy(buf, p, n); buf[n] = '\\0'; }} if (!out.heap || out.length >= out.cap) {{ nami_arr_string_t_reserve(&out, out.cap == 0 ? 16 : out.cap * 2); }} out.data[out.length++] = part; return out; }}"
            )
            .unwrap();
            writeln!(
                self.out,
                "static inline bool nami_sv_includes(const char* h, int64_t hlen, nami_str_t needle) {{ size_t nlen = needle.ptr ? strlen(needle.ptr) : 0; if (nlen == 0) return true; if (hlen < 0 || nlen > (size_t)hlen) return false; const char* p = h; size_t rem = (size_t)hlen - nlen + 1; unsigned char f = (unsigned char)needle.ptr[0]; while (rem > 0) {{ const char* m = (const char*)memchr(p, f, rem); if (!m) return false; if (nlen == 1 || memcmp(m, needle.ptr, nlen) == 0) return true; size_t adv = (size_t)(m - p) + 1; p += adv; rem -= adv; }} return false; }}"
            )
            .unwrap();
            writeln!(
                self.out,
                "static inline bool nami_sv_startsWith(const char* h, int64_t hlen, nami_str_t prefix) {{ size_t plen = prefix.ptr ? strlen(prefix.ptr) : 0; if (hlen < 0 || plen > (size_t)hlen) return false; return plen == 0 || memcmp(h, prefix.ptr, plen) == 0; }}"
            )
            .unwrap();
            writeln!(
                self.out,
                "static inline bool nami_sv_endsWith(const char* h, int64_t hlen, nami_str_t suffix) {{ size_t slen = suffix.ptr ? strlen(suffix.ptr) : 0; if (hlen < 0 || slen > (size_t)hlen) return false; return slen == 0 || memcmp(h + ((size_t)hlen - slen), suffix.ptr, slen) == 0; }}"
            )
            .unwrap();
        }
        writeln!(
            self.out,
            "static inline void nami_exit(int64_t code) {{ exit((int)code); }}"
        )
        .unwrap();
        if test_mode {
            writeln!(self.out, "static bool nami_test_failed = false;").unwrap();
        }
        writeln!(self.out).unwrap();

        // Forward declarations for non-main user functions (buffered so lazily discovered
        // Type::Fn typedefs and closure functions can be spliced right before them).
        let main_out_header = std::mem::take(&mut self.out);
        let mut has_non_main = false;
        for item in &program.items {
            let Item::Function(func) = item else {
                continue;
            };
            if func.name == "main" {
                continue;
            }
            let sig = self.format_fn_signature(func)?;
            writeln!(self.out, "{sig};").unwrap();
            has_non_main = true;
        }
        if has_non_main {
            writeln!(self.out).unwrap();
        }
        let forward_decls_buf = std::mem::take(&mut self.out);

        // Emit function definitions into a temporary buffer so static interface vtables,
        // lazily discovered array types (e.g. from `.map(...)`), and closure types/functions
        // can be spliced before them.
        let mut array_defs_seen = array_types;
        let mut array_defs_extra: Vec<(String, Type)> = Vec::new();
        let mut first_fn = true;
        let mut test_names: Vec<String> = Vec::new();
        for item in &program.items {
            match item {
                Item::Function(func) => {
                    if test_mode && func.receiver.is_none() && func.name == "main" {
                        continue;
                    }
                    if !first_fn {
                        writeln!(self.out).unwrap();
                    }
                    first_fn = false;
                    self.emit_function(func)?;
                }
                Item::TestDecl(td) if test_mode => {
                    if !first_fn {
                        writeln!(self.out).unwrap();
                    }
                    first_fn = false;
                    let idx = test_names.len();
                    test_names.push(td.name.clone());
                    writeln!(self.out, "static void nami_test_{idx}(void) {{").unwrap();
                    self.indent += 1;
                    self.in_main = false;
                    self.in_test_fn = true;
                    self.current_return_ty = Type::Void;
                    self.narrowed_non_null.clear();
                    self.push_scope();
                    let always_returns = self.emit_block_stmts(&td.body)?;
                    if !always_returns {
                        self.emit_top_scope_releases();
                    }
                    self.pop_scope();
                    self.in_test_fn = false;
                    self.indent -= 1;
                    writeln!(self.out, "}}").unwrap();
                }
                _ => {}
            }
        }
        if test_mode {
            writeln!(self.out).unwrap();
            writeln!(self.out, "int main(int _nami_argc, char** _nami_argv) {{").unwrap();
            writeln!(self.out, "    nami_argc = _nami_argc;").unwrap();
            writeln!(self.out, "    nami_argv = _nami_argv;").unwrap();
            writeln!(self.out, "    int _passed = 0;").unwrap();
            writeln!(self.out, "    int _failed = 0;").unwrap();
            for (idx, tname) in test_names.iter().enumerate() {
                let esc = escape_c_string(tname);
                writeln!(self.out, "    nami_test_failed = false;").unwrap();
                writeln!(self.out, "    nami_test_{idx}();").unwrap();
                writeln!(
                    self.out,
                    "    if (nami_test_failed) {{ _failed++; fprintf(stderr, \"FAIL %s\\n\", {esc}); }} else {{ _passed++; printf(\"PASS %s\\n\", {esc}); }}"
                )
                .unwrap();
            }
            writeln!(
                self.out,
                "    printf(\"\\n%d passed, %d failed\\n\", _passed, _failed);"
            )
            .unwrap();
            if used.uses_async {
                writeln!(self.out, "    nami_async_shutdown();").unwrap();
            }
            writeln!(self.out, "#ifdef NAMI_ARC_DEBUG").unwrap();
            writeln!(
                self.out,
                "    fprintf(stderr, \"ARC_LIVE=%\" PRId64 \"\\n\", nami_arc_live);"
            )
            .unwrap();
            writeln!(self.out, "#endif").unwrap();
            writeln!(self.out, "    return _failed == 0 ? 0 : 1;").unwrap();
            writeln!(self.out, "}}").unwrap();
        }
        let fn_defs_buf = std::mem::take(&mut self.out);
        self.out = main_out_header;
        for (arr_name, elem_ty) in &self.extra_array_defs.clone() {
            if array_defs_seen.insert(arr_name.clone()) {
                array_defs_extra.push((arr_name.clone(), elem_ty.clone()));
            }
        }
        for (arr_name, elem_ty) in &array_defs_extra {
            writeln!(self.out, "typedef struct {arr_name}_s {arr_name};").unwrap();
            self.emit_array_typedef(
                arr_name,
                elem_ty,
                &mut emitted_typedefs,
                &mut opt_struct_types,
            )?;
            let arr_opt_key = format!("arr_{}", c_mangle_part(elem_ty)?);
            if opt_struct_types.insert(arr_opt_key.clone()) {
                writeln!(
                    self.out,
                    "typedef struct {{ bool has_value; {arr_name} value; }} nami_opt_{arr_opt_key}_t;"
                )
                .unwrap();
            }
            self.emit_array_runtime_helpers(arr_name, elem_ty)?;
        }
        if !self.fn_types.is_empty() {
            let fts = self.fn_types.clone();
            for (fn_c_name, params, ret) in &fts {
                let c_ret = c_type_name(ret)?;
                let mut c_params = vec!["void* env".to_string()];
                for (i, p) in params.iter().enumerate() {
                    c_params.push(format!("{} _p{i}", c_type_name(p)?));
                }
                writeln!(
                    self.out,
                    "typedef struct {{ {c_ret} (*call)({}); void* env; void (*drop)(void* env); }} {fn_c_name};",
                    c_params.join(", ")
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static inline {fn_c_name} {fn_c_name}_retain({fn_c_name} f) {{ if (f.env) (*(int64_t*)f.env)++; return f; }}"
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static inline void {fn_c_name}_release({fn_c_name}* f) {{ if (f->env && --(*(int64_t*)f->env) == 0) {{ if (f->drop) f->drop(f->env); free(f->env); f->env = NULL; \n#ifdef NAMI_ARC_DEBUG\n    nami_arc_live--;\n#endif\n }} }}"
                )
                .unwrap();
            }
            writeln!(self.out).unwrap();
        }
        if uses_http_client_ex {
            self.emit_http_client_ex_runtime();
        }
        if uses_http_server {
            self.emit_http_server_runtime();
        }
        self.out.push_str(&forward_decls_buf);
        if !self.vtable_buf.is_empty() {
            self.out.push_str(&self.vtable_buf);
            writeln!(self.out).unwrap();
        }
        if !self.closure_buf.is_empty() {
            self.out.push_str(&self.closure_buf);
            writeln!(self.out).unwrap();
        }
        if !self.json_serde_buf.is_empty() {
            self.out.push_str(&self.json_serde_buf);
            writeln!(self.out).unwrap();
        }
        self.out.push_str(&fn_defs_buf);

        Ok(())
    }

    pub(crate) fn ensure_fn_type(
        &mut self,
        params: &[Type],
        ret: &Type,
    ) -> Result<String, CodegenError> {
        let fn_ty = Type::Fn(params.to_vec(), Box::new(ret.clone()));
        let name = c_type_name(&fn_ty)?;
        if self.fn_types_seen.insert(name.clone()) {
            self.fn_types
                .push((name.clone(), params.to_vec(), ret.clone()));
        }
        Ok(name)
    }

    pub(crate) fn register_fn_types_in_type(&mut self, ty: &Type) -> Result<(), CodegenError> {
        match ty {
            Type::Fn(params, ret) => {
                for p in params {
                    self.register_fn_types_in_type(p)?;
                }
                self.register_fn_types_in_type(ret)?;
                let _ = self.ensure_fn_type(params, ret)?;
            }
            Type::Array(inner) | Type::Nullable(inner) | Type::Weak(inner) => {
                self.register_fn_types_in_type(inner)?;
            }
            Type::Map(k, v) => {
                self.register_fn_types_in_type(k)?;
                self.register_fn_types_in_type(v)?;
            }
            Type::Tuple(elems) => {
                for e in elems {
                    self.register_fn_types_in_type(e)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}
