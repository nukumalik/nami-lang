use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::{self, Write};

mod json_runtime;

use nami_parser::ast::{
    BinaryOp, BindingPattern, Block, ElseBranch, Expr, ExprKind, FunctionDecl, Item, Program, Stmt,
    SwitchArm, TagValue, TemplatePart, UnaryOp,
};
use nami_types::{
    InterfaceInfo, InterfaceMethodInfo, Type, block_always_exits, extract_null_check,
    infer_mutating_methods, resolve_type, stmt_always_exits, type_key,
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
    cg.generate(program)?;
    Ok(cg.out)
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
    extra_array_defs: Vec<(String, Type)>,
    fn_returns: HashMap<String, Type>,
    fn_params: HashMap<String, Vec<Type>>,
    method_returns: HashMap<(String, String), Type>,
    mutating_methods: HashSet<(String, String)>,
    scopes: Vec<HashMap<String, Type>>,
    owned_scopes: Vec<Vec<(String, Type)>>,
    loop_arc_markers: Vec<usize>,
    loop_continue_labels: Vec<Option<String>>,
    narrowed_non_null: HashSet<String>,
    in_main: bool,
    self_is_ptr: bool,
    current_return_ty: Type,
    tmp_counter: usize,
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
            extra_array_defs: Vec::new(),
            fn_returns: HashMap::new(),
            fn_params: HashMap::new(),
            method_returns: HashMap::new(),
            mutating_methods: HashSet::new(),
            scopes: Vec::new(),
            owned_scopes: Vec::new(),
            loop_arc_markers: Vec::new(),
            loop_continue_labels: Vec::new(),
            narrowed_non_null: HashSet::new(),
            in_main: false,
            self_is_ptr: false,
            current_return_ty: Type::Void,
            tmp_counter: 0,
        }
    }

    fn next_tmp(&mut self, prefix: &str) -> String {
        let id = self.tmp_counter;
        self.tmp_counter += 1;
        format!("_{prefix}_{id}")
    }

    fn generate(&mut self, program: &Program) -> Result<(), CodegenError> {
        self.mutating_methods = infer_mutating_methods(program);

        // Register builtins + user function return types
        self.fn_returns
            .insert("toInt".to_string(), Type::Nullable(Box::new(Type::Int)));
        self.fn_returns.insert("Error".to_string(), Type::Error);
        self.fn_returns.insert("println".to_string(), Type::Void);
        self.fn_returns.insert(
            "readFile".to_string(),
            Type::Tuple(vec![
                Type::String,
                Type::Nullable(Box::new(Type::Error)),
            ]),
        );
        self.fn_returns.insert(
            "writeFile".to_string(),
            Type::Tuple(vec![
                Type::Bool,
                Type::Nullable(Box::new(Type::Error)),
            ]),
        );
        self.fn_returns.insert(
            "args".to_string(),
            Type::Array(Box::new(Type::String)),
        );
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
            Type::Tuple(vec![
                Type::Bool,
                Type::Nullable(Box::new(Type::Error)),
            ]),
        );
        self.fn_returns.insert(
            "cwd".to_string(),
            Type::Tuple(vec![
                Type::String,
                Type::Nullable(Box::new(Type::Error)),
            ]),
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
                Item::Import(_) => {}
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
                    self.unions
                        .insert(ud.name.clone(), CUnionInfo { tag_field, variants });
                }
                Item::TypeDecl(td) => {
                    let mut fields = Vec::with_capacity(td.fields.len());
                    for f in &td.fields {
                        let base = resolve_type(&f.ty);
                        let final_ty = if f.optional
                            && !matches!(base, Type::Nullable(_) | Type::Weak(_))
                        {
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
                        self.method_returns.insert((recv_key, func.name.clone()), ret);
                    } else {
                        self.fn_params.insert(
                            func.name.clone(),
                            func.params.iter().map(|p| resolve_type(&p.ty)).collect(),
                        );
                        self.fn_returns.insert(func.name.clone(), ret);
                    }
                }
            }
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
            "static inline int64_t nami_div_i64(int64_t a, int64_t b) {{ if (b == 0) {{ fprintf(stderr, \"panic: division by zero\\n\"); exit(1); }} if (a == INT64_MIN && b == -1) {{ fprintf(stderr, \"panic: integer overflow\\n\"); exit(1); }} return a / b; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline int64_t nami_mod_i64(int64_t a, int64_t b) {{ if (b == 0) {{ fprintf(stderr, \"panic: modulo by zero\\n\"); exit(1); }} if (a == INT64_MIN && b == -1) {{ return 0; }} return a % b; }}"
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
            "typedef struct {{ bool has_value; double value; }} nami_opt_float_t;"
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

        // Emit `nami_arr_string_t` / tuple types needed by stdlib builtins if referenced
        let mut uses_read_file = false;
        let mut uses_write_file = false;
        let mut uses_args = false;
        let mut uses_split = false;
        let mut uses_json = false;
        let mut uses_env = false;
        let mut uses_file_exists = false;
        let mut uses_remove_file = false;
        let mut uses_cwd = false;
        for item in &program.items {
            if let Item::Function(func) = item {
                let s = format!("{:?}", func.body);
                if s.contains("\"readFile\"") {
                    uses_read_file = true;
                }
                if s.contains("\"writeFile\"") {
                    uses_write_file = true;
                }
                if s.contains("\"args\"") {
                    uses_args = true;
                }
                if s.contains("\"split\"") {
                    uses_split = true;
                }
                if s.contains("\"parseJSON\"") || s.contains("\"toJSON\"") {
                    uses_json = true;
                }
                if s.contains("\"env\"") {
                    uses_env = true;
                }
                if s.contains("\"fileExists\"") {
                    uses_file_exists = true;
                }
                if s.contains("\"removeFile\"") {
                    uses_remove_file = true;
                }
                if s.contains("\"cwd\"") {
                    uses_cwd = true;
                }
            }
        }
        if uses_read_file || uses_cwd {
            let t_ty = Type::Tuple(vec![
                Type::String,
                Type::Nullable(Box::new(Type::Error)),
            ]);
            let t_name = c_type_name(&t_ty)?;
            if tuple_types.insert(t_name.clone()) {
                tuple_defs.push((
                    t_name,
                    vec![Type::String, Type::Nullable(Box::new(Type::Error))],
                ));
            }
        }
        if uses_write_file || uses_remove_file {
            let t_ty = Type::Tuple(vec![
                Type::Bool,
                Type::Nullable(Box::new(Type::Error)),
            ]);
            let t_name = c_type_name(&t_ty)?;
            if tuple_types.insert(t_name.clone()) {
                tuple_defs.push((
                    t_name,
                    vec![Type::Bool, Type::Nullable(Box::new(Type::Error))],
                ));
            }
        }
        if uses_args || uses_split {
            let a_ty = Type::Array(Box::new(Type::String));
            let a_name = c_type_name(&a_ty)?;
            if array_types.insert(a_name.clone()) {
                array_defs.push((a_name, Type::String));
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
            writeln!(self.out, "typedef struct nami_json_box_s nami_json_box_t;").unwrap();
            writeln!(self.out, "typedef nami_json_box_t* JsonValue;").unwrap();
            writeln!(
                self.out,
                "typedef struct {{ bool has_value; JsonValue value; }} nami_opt_JsonValue_t;"
            )
            .unwrap();
            writeln!(
                self.out,
                "struct nami_json_box_s {{ int64_t rc; int tag; int64_t length; union {{ bool b; int64_t i; double f; nami_str_t s; struct {{ JsonValue* items; int64_t cap; }} arr; struct {{ nami_str_t* keys; JsonValue* vals; int64_t cap; }} obj; }} data; }};"
            )
            .unwrap();
            writeln!(self.out, "static inline JsonValue JsonValue_retain(JsonValue v);").unwrap();
            writeln!(self.out, "static inline void JsonValue_release(JsonValue* p);").unwrap();
            writeln!(self.out, "static inline nami_opt_JsonValue_t nami_opt_JsonValue_t_retain(nami_opt_JsonValue_t o);").unwrap();
            writeln!(self.out, "static inline void nami_opt_JsonValue_t_release(nami_opt_JsonValue_t* o);").unwrap();
        }

        // Emit tuple definitions
        for (name, elems) in &tuple_defs {
            let fields: Result<Vec<String>, CodegenError> = elems
                .iter()
                .enumerate()
                .map(|(i, ty)| Ok(format!("{} v{i};", c_type_name(ty)?)))
                .collect();
            writeln!(self.out, "typedef struct {{ {} }} {name};", fields?.join(" ")).unwrap();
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
                writeln!(
                    self.out,
                    "typedef struct {{ bool has_value; {s_name} value; }} nami_opt_{s_name}_t;"
                )
                .unwrap();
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
                vt_fields.push(format!("{} (*get_{fname})(const void* data);", c_type_name(fty)?));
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
            self.emit_array_typedef(arr_name, elem_ty, &mut emitted_typedefs, &mut opt_struct_types)?;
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
        // Phase 1d: emit opt wrappers for arrays and maps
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
        // Phase 1d: forward-declare recursive retain/release & clone/free helpers
        // so arbitrarily nested structs, unions, tuples, optionals, arrays, and maps compile in ISO C11.
        writeln!(self.out, "static inline nami_error_t nami_error_t_retain(nami_error_t e);").unwrap();
        writeln!(self.out, "static inline void nami_error_t_release(nami_error_t* e);").unwrap();
        writeln!(self.out, "static inline nami_opt_string_t nami_opt_string_t_retain(nami_opt_string_t o);").unwrap();
        writeln!(self.out, "static inline void nami_opt_string_t_release(nami_opt_string_t* o);").unwrap();
        writeln!(self.out, "static inline nami_opt_error_t nami_opt_error_t_retain(nami_opt_error_t o);").unwrap();
        writeln!(self.out, "static inline void nami_opt_error_t_release(nami_opt_error_t* o);").unwrap();
        for (name, elems) in &tuple_defs {
            if elems.iter().any(|e| self.type_has_heap(e)) {
                writeln!(self.out, "static inline {name} {name}_retain({name} v);").unwrap();
                writeln!(self.out, "static inline void {name}_release({name}* v);").unwrap();
            }
        }
        for s_name in &struct_order {
            let fields = self.structs.get(s_name).unwrap().clone();
            if self.ref_types.contains(s_name) {
                writeln!(self.out, "static inline {s_name} {s_name}_new({s_name}_box init);").unwrap();
                writeln!(self.out, "static inline {s_name} {s_name}_retain({s_name} v);").unwrap();
                writeln!(self.out, "static inline void {s_name}_release({s_name}* v);").unwrap();
                writeln!(self.out, "static inline nami_weak_{s_name}_t nami_weak_{s_name}_t_from_strong({s_name} p);").unwrap();
                writeln!(self.out, "static inline nami_weak_{s_name}_t nami_weak_{s_name}_t_retain(nami_weak_{s_name}_t w);").unwrap();
                writeln!(self.out, "static inline void nami_weak_{s_name}_t_release(nami_weak_{s_name}_t* w);").unwrap();
                writeln!(self.out, "static inline nami_opt_{s_name}_t nami_weak_{s_name}_t_load(nami_weak_{s_name}_t w);").unwrap();
                writeln!(self.out, "static inline nami_opt_{s_name}_t nami_opt_{s_name}_t_retain(nami_opt_{s_name}_t o);").unwrap();
                writeln!(self.out, "static inline void nami_opt_{s_name}_t_release(nami_opt_{s_name}_t* o);").unwrap();
            } else if fields.iter().any(|(_, fty)| self.type_has_heap(fty)) {
                writeln!(self.out, "static inline {s_name} {s_name}_retain({s_name} v);").unwrap();
                writeln!(self.out, "static inline void {s_name}_release({s_name}* v);").unwrap();
                if opt_struct_types.contains(s_name) {
                    writeln!(self.out, "static inline nami_opt_{s_name}_t nami_opt_{s_name}_t_retain(nami_opt_{s_name}_t o);").unwrap();
                    writeln!(self.out, "static inline void nami_opt_{s_name}_t_release(nami_opt_{s_name}_t* o);").unwrap();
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
                writeln!(self.out, "static inline {u_name} {u_name}_retain({u_name} v);").unwrap();
                writeln!(self.out, "static inline void {u_name}_release({u_name}* v);").unwrap();
            }
        }
        for (arr_name, elem_ty) in &array_defs {
            let arr_opt_key = format!("arr_{}", c_mangle_part(elem_ty)?);
            if opt_struct_types.contains(&arr_opt_key) {
                writeln!(self.out, "static inline nami_opt_{arr_opt_key}_t nami_opt_{arr_opt_key}_t_retain(nami_opt_{arr_opt_key}_t o);").unwrap();
                writeln!(self.out, "static inline void nami_opt_{arr_opt_key}_t_release(nami_opt_{arr_opt_key}_t* o);").unwrap();
            }
            writeln!(self.out, "static inline void {arr_name}_free({arr_name}* a);").unwrap();
            writeln!(self.out, "static inline {arr_name} {arr_name}_clone({arr_name} a);").unwrap();
        }
        for (map_name, key_ty, val_ty) in &map_defs {
            let map_opt_key = format!("map_{}_{}", c_mangle_part(key_ty)?, c_mangle_part(val_ty)?);
            if opt_struct_types.contains(&map_opt_key) {
                writeln!(self.out, "static inline nami_opt_{map_opt_key}_t nami_opt_{map_opt_key}_t_retain(nami_opt_{map_opt_key}_t o);").unwrap();
                writeln!(self.out, "static inline void nami_opt_{map_opt_key}_t_release(nami_opt_{map_opt_key}_t* o);").unwrap();
            }
            writeln!(self.out, "static inline void {map_name}_free({map_name}* m);").unwrap();
            writeln!(self.out, "static inline {map_name} {map_name}_clone({map_name} m);").unwrap();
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
        if uses_json {
            self.out.push_str(json_runtime::JSON_RUNTIME_C);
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
            "static nami_str_t nami_format(const char* fmt, ...) {{"
        )
        .unwrap();
        writeln!(self.out, "    va_list args, args_copy;").unwrap();
        writeln!(self.out, "    va_start(args, fmt);").unwrap();
        writeln!(self.out, "    va_copy(args_copy, args);").unwrap();
        writeln!(self.out, "    int len = vsnprintf(NULL, 0, fmt, args);").unwrap();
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
        writeln!(
            self.out,
            "    vsnprintf(buf, (size_t)len + 1, fmt, args_copy);"
        )
        .unwrap();
        writeln!(self.out, "    va_end(args_copy);").unwrap();
        writeln!(self.out, "    return res;").unwrap();
        writeln!(self.out, "}}").unwrap();
        writeln!(self.out).unwrap();

        if uses_read_file {
            writeln!(
                self.out,
                "static inline nami_tuple_string_opt_error_t readFile(nami_str_t path) {{ FILE* f = fopen(path.ptr, \"rb\"); if (!f) {{ return (nami_tuple_string_opt_error_t){{ .v0 = nami_str_lit(\"\"), .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = nami_str_lit(\"failed to open file\") }} }} }}; }} fseek(f, 0, SEEK_END); long sz = ftell(f); fseek(f, 0, SEEK_SET); if (sz < 0) {{ fclose(f); return (nami_tuple_string_opt_error_t){{ .v0 = nami_str_lit(\"\"), .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = nami_str_lit(\"failed to stat file\") }} }} }}; }} char* buf = NULL; nami_str_t content = nami_str_alloc((size_t)sz + 1, &buf); if (!buf) {{ fclose(f); return (nami_tuple_string_opt_error_t){{ .v0 = nami_str_lit(\"\"), .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = nami_str_lit(\"out of memory\") }} }} }}; }} size_t nread = fread(buf, 1, (size_t)sz, f); buf[nread] = '\\0'; fclose(f); return (nami_tuple_string_opt_error_t){{ .v0 = content, .v1 = (nami_opt_error_t){{ .has_value = false }} }}; }}"
            )
            .unwrap();
        }
        if uses_write_file {
            writeln!(
                self.out,
                "static inline nami_tuple_bool_opt_error_t writeFile(nami_str_t path, nami_str_t content) {{ FILE* f = fopen(path.ptr, \"wb\"); if (!f) {{ return (nami_tuple_bool_opt_error_t){{ .v0 = false, .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = nami_str_lit(\"failed to write file\") }} }} }}; }} size_t len = strlen(content.ptr); size_t nw = fwrite(content.ptr, 1, len, f); fclose(f); if (nw != len) {{ return (nami_tuple_bool_opt_error_t){{ .v0 = false, .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = nami_str_lit(\"incomplete write\") }} }} }}; }} return (nami_tuple_bool_opt_error_t){{ .v0 = true, .v1 = (nami_opt_error_t){{ .has_value = false }} }}; }}"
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
                "static inline nami_opt_string_t env(nami_str_t name) {{ const char* val = getenv(name.ptr); if (!val) return (nami_opt_string_t){{ .has_value = false, .value = nami_str_lit(\"\") }}; size_t n = strlen(val); char* buf = NULL; nami_str_t s = nami_str_alloc(n + 1, &buf); if (buf) {{ memcpy(buf, val, n + 1); }} return (nami_opt_string_t){{ .has_value = true, .value = s }}; }}"
            )
            .unwrap();
        }
        if uses_file_exists {
            writeln!(
                self.out,
                "static inline bool fileExists(nami_str_t path) {{ FILE* f = fopen(path.ptr, \"rb\"); if (!f) return false; fclose(f); return true; }}"
            )
            .unwrap();
        }
        if uses_remove_file {
            writeln!(
                self.out,
                "static inline nami_tuple_bool_opt_error_t removeFile(nami_str_t path) {{ if (remove(path.ptr) == 0) {{ return (nami_tuple_bool_opt_error_t){{ .v0 = true, .v1 = (nami_opt_error_t){{ .has_value = false }} }}; }} return (nami_tuple_bool_opt_error_t){{ .v0 = false, .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = nami_str_lit(\"failed to remove file\") }} }} }}; }}"
            )
            .unwrap();
        }
        if uses_cwd {
            writeln!(self.out, "#ifdef _WIN32").unwrap();
            writeln!(self.out, "#include <direct.h>").unwrap();
            writeln!(self.out, "#define nami_getcwd _getcwd").unwrap();
            writeln!(self.out, "#else").unwrap();
            writeln!(self.out, "#include <unistd.h>").unwrap();
            writeln!(self.out, "#define nami_getcwd getcwd").unwrap();
            writeln!(self.out, "#endif").unwrap();
            writeln!(
                self.out,
                "static inline nami_tuple_string_opt_error_t cwd(void) {{ size_t cap = 256; while (cap <= 65536) {{ char* tmp = (char*)malloc(cap); if (!tmp) return (nami_tuple_string_opt_error_t){{ .v0 = nami_str_lit(\"\"), .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = nami_str_lit(\"out of memory\") }} }} }}; if (nami_getcwd(tmp, cap) != NULL) {{ size_t n = strlen(tmp); char* buf = NULL; nami_str_t s = nami_str_alloc(n + 1, &buf); if (buf) memcpy(buf, tmp, n + 1); free(tmp); return (nami_tuple_string_opt_error_t){{ .v0 = s, .v1 = (nami_opt_error_t){{ .has_value = false }} }}; }} free(tmp); if (errno != ERANGE) break; cap *= 2; }} return (nami_tuple_string_opt_error_t){{ .v0 = nami_str_lit(\"\"), .v1 = (nami_opt_error_t){{ .has_value = true, .value = (nami_error_t){{ .message = nami_str_lit(\"failed to get cwd\") }} }} }}; }}"
            )
            .unwrap();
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
            "static inline nami_str_t nami_str_replace(nami_str_t s, nami_str_t from, nami_str_t to) {{ size_t flen = strlen(from.ptr); if (flen == 0) return nami_str_retain(s); size_t tlen = strlen(to.ptr); size_t count = 0; const char* p = s.ptr; while ((p = strstr(p, from.ptr)) != NULL) {{ count++; p += flen; }} size_t total = strlen(s.ptr) + count * tlen - count * flen + 1; char* buf = NULL; nami_str_t res = nami_str_alloc(total, &buf); if (!buf) return res; char* out = buf; p = s.ptr; const char* hit; while ((hit = strstr(p, from.ptr)) != NULL) {{ size_t n = (size_t)(hit - p); memcpy(out, p, n); out += n; memcpy(out, to.ptr, tlen); out += tlen; p = hit + flen; }} strcpy(out, p); return res; }}"
        )
        .unwrap();
        if uses_split {
            writeln!(
                self.out,
                "static inline nami_arr_string_t nami_str_split(nami_str_t s, nami_str_t sep) {{ nami_arr_string_t out = (nami_arr_string_t){{ .data = NULL, .length = 0, .cap = 0, .heap = false }}; size_t slen = strlen(sep.ptr); if (slen == 0) {{ nami_arr_string_t_push(&out, s); return out; }} const char* p = s.ptr; const char* hit; while ((hit = strstr(p, sep.ptr)) != NULL) {{ size_t n = (size_t)(hit - p); char* buf = NULL; nami_str_t part = nami_str_alloc(n + 1, &buf); if (buf) {{ memcpy(buf, p, n); buf[n] = '\\0'; }} nami_arr_string_t_push(&out, part); nami_str_release(part); p = hit + slen; }} size_t n = strlen(p); char* buf = NULL; nami_str_t part = nami_str_alloc(n + 1, &buf); if (buf) {{ memcpy(buf, p, n); buf[n] = '\\0'; }} nami_arr_string_t_push(&out, part); nami_str_release(part); return out; }}"
            )
            .unwrap();
        }
        writeln!(
            self.out,
            "static inline void nami_exit(int64_t code) {{ exit((int)code); }}"
        )
        .unwrap();
        writeln!(self.out).unwrap();

        // Forward declarations for non-main user functions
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

        // Emit function definitions into a temporary buffer so static interface vtables
        // and lazily discovered array types (e.g. from `.map(...)`) can be spliced before them.
        let array_defs_buf = std::mem::take(&mut self.out);
        let mut array_defs_seen = array_types;
        let mut array_defs_extra: Vec<(String, Type)> = Vec::new();
        let main_out_header = array_defs_buf;
        let mut first_fn = true;
        for item in &program.items {
            let Item::Function(func) = item else {
                continue;
            };
            if !first_fn {
                writeln!(self.out).unwrap();
            }
            first_fn = false;
            self.emit_function(func)?;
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
            self.emit_array_typedef(arr_name, elem_ty, &mut emitted_typedefs, &mut opt_struct_types)?;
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
        if !self.vtable_buf.is_empty() {
            self.out.push_str(&self.vtable_buf);
            writeln!(self.out).unwrap();
        }
        self.out.push_str(&fn_defs_buf);

        Ok(())
    }

    fn emit_array_typedef(
        &mut self,
        arr_name: &str,
        elem_ty: &Type,
        emitted: &mut BTreeSet<String>,
        opt_types: &mut BTreeSet<String>,
    ) -> Result<(), CodegenError> {
        if !emitted.insert(arr_name.to_string()) {
            return Ok(());
        }
        let elem_c = c_type_name(elem_ty)?;
        if let Type::Named(n) = elem_ty {
            opt_types.insert(n.clone());
        }
        writeln!(
            self.out,
            "struct {arr_name}_s {{ {elem_c}* data; int64_t length; int64_t cap; bool heap; }};"
        )
        .unwrap();
        Ok(())
    }

    fn emit_map_typedef(
        &mut self,
        map_name: &str,
        key_ty: &Type,
        val_ty: &Type,
        emitted: &mut BTreeSet<String>,
        opt_types: &mut BTreeSet<String>,
    ) -> Result<(), CodegenError> {
        if !emitted.insert(map_name.to_string()) {
            return Ok(());
        }
        let key_c = c_type_name(key_ty)?;
        let val_c = c_type_name(val_ty)?;
        if let Type::Named(n) = val_ty {
            opt_types.insert(n.clone());
        }
        writeln!(
            self.out,
            "typedef struct {{ uint8_t state; {key_c} key; {val_c} value; }} {map_name}_entry_t;"
        )
        .unwrap();
        writeln!(
            self.out,
            "struct {map_name}_s {{ {map_name}_entry_t* entries; int64_t length; int64_t cap; }};"
        )
        .unwrap();
        Ok(())
    }

    fn emit_array_runtime_helpers(
        &mut self,
        arr_name: &str,
        elem_ty: &Type,
    ) -> Result<(), CodegenError> {
        let elem_c = c_type_name(elem_ty)?;
        let opt_c = c_type_name(&Type::Nullable(Box::new(elem_ty.clone())))
            .unwrap_or_else(|_| String::new());
        let push_assign = format!(
            "a->data[a->length++] = {};",
            self.retain_expr_for_type(elem_ty, "val")?
        );
        let unshift_assign = format!(
            "a->data[0] = {}; a->length++;",
            self.retain_expr_for_type(elem_ty, "val")?
        );
        let release_all = match self.release_stmt_for_type(elem_ty, "a->data[i]")? {
            Some(stmt) => format!("for (int64_t i = 0; i < a->length; i++) {{ {stmt} }} "),
            None => String::new(),
        };
        let clone_elem = self.retain_expr_for_type(elem_ty, "a.data[i]")?;
        writeln!(
            self.out,
            "static inline {elem_c} {arr_name}_get({arr_name} a, int64_t i) {{ if (i < 0 || i >= a.length) {{ fprintf(stderr, \"panic: index out of bounds\\n\"); exit(1); }} return a.data[i]; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void {arr_name}_push({arr_name}* a, {elem_c} val) {{ if (!a->heap || a->length >= a->cap) {{ int64_t ncap = a->cap == 0 ? (a->length > 4 ? a->length * 2 : 8) : a->cap * 2; {elem_c}* nd = ({elem_c}*)malloc((size_t)ncap * sizeof({elem_c})); if (!nd) {{ fprintf(stderr, \"panic: out of memory\\n\"); exit(1); }} if (a->length > 0 && a->data) {{ memcpy(nd, a->data, (size_t)a->length * sizeof({elem_c})); }} if (a->heap) {{ free(a->data); }} else {{ \n#ifdef NAMI_ARC_DEBUG\n    nami_arc_live++;\n#endif\n    }} a->data = nd; a->cap = ncap; a->heap = true; }} {push_assign} }}"
        )
        .unwrap();
        if !opt_c.is_empty() {
            writeln!(
                self.out,
                "static inline {opt_c} {arr_name}_pop({arr_name}* a) {{ if (a->length == 0) return ({opt_c}){{ .has_value = false }}; return ({opt_c}){{ .has_value = true, .value = a->data[--a->length] }}; }}"
            )
            .unwrap();
        }
        writeln!(
            self.out,
            "static inline void {arr_name}_free({arr_name}* a) {{ if (a->heap && a->data) {{ {release_all}free(a->data); a->data = NULL; a->cap = 0; a->heap = false;\n#ifdef NAMI_ARC_DEBUG\n    nami_arc_live--;\n#endif\n    }} }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline {arr_name} {arr_name}_clone({arr_name} a) {{ {arr_name} out = ({arr_name}){{ .data = NULL, .length = 0, .cap = 0, .heap = false }}; if (a.length == 0) return out; {elem_c}* nd = ({elem_c}*)malloc((size_t)a.length * sizeof({elem_c})); if (!nd) {{ fprintf(stderr, \"panic: out of memory\\n\"); exit(1); }}\n#ifdef NAMI_ARC_DEBUG\n    nami_arc_live++;\n#endif\n    for (int64_t i = 0; i < a.length; i++) {{ nd[i] = {clone_elem}; }} out.data = nd; out.length = a.length; out.cap = a.length; out.heap = true; return out; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline bool {arr_name}_isEmpty({arr_name} a) {{ return a.length == 0; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void {arr_name}_clear({arr_name}* a) {{ {release_all}a->length = 0; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void {arr_name}_reverse({arr_name}* a) {{ for (int64_t l = 0, r = a->length - 1; l < r; l++, r--) {{ {elem_c} tmp = a->data[l]; a->data[l] = a->data[r]; a->data[r] = tmp; }} }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void {arr_name}_unshift({arr_name}* a, {elem_c} val) {{ if (!a->heap || a->length >= a->cap) {{ int64_t ncap = a->cap == 0 ? (a->length > 4 ? a->length * 2 : 8) : a->cap * 2; {elem_c}* nd = ({elem_c}*)malloc((size_t)ncap * sizeof({elem_c})); if (!nd) {{ fprintf(stderr, \"panic: out of memory\\n\"); exit(1); }} if (a->length > 0 && a->data) {{ memcpy(nd + 1, a->data, (size_t)a->length * sizeof({elem_c})); }} if (a->heap) {{ free(a->data); }} else {{\n#ifdef NAMI_ARC_DEBUG\n    nami_arc_live++;\n#endif\n    }} a->data = nd; a->cap = ncap; a->heap = true; }} else if (a->length > 0) {{ memmove(a->data + 1, a->data, (size_t)a->length * sizeof({elem_c})); }} {unshift_assign} }}"
        )
        .unwrap();
        if !opt_c.is_empty() {
            writeln!(
                self.out,
                "static inline {opt_c} {arr_name}_first({arr_name} a) {{ if (a.length == 0) return ({opt_c}){{ .has_value = false }}; return ({opt_c}){{ .has_value = true, .value = a.data[0] }}; }}"
            )
            .unwrap();
            writeln!(
                self.out,
                "static inline {opt_c} {arr_name}_last({arr_name} a) {{ if (a.length == 0) return ({opt_c}){{ .has_value = false }}; return ({opt_c}){{ .has_value = true, .value = a.data[a.length - 1] }}; }}"
            )
            .unwrap();
            writeln!(
                self.out,
                "static inline {opt_c} {arr_name}_shift({arr_name}* a) {{ if (a->length == 0) return ({opt_c}){{ .has_value = false }}; {elem_c} first = a->data[0]; a->length--; if (a->length > 0) {{ memmove(a->data, a->data + 1, (size_t)a->length * sizeof({elem_c})); }} return ({opt_c}){{ .has_value = true, .value = first }}; }}"
            )
            .unwrap();
        }
        if matches!(elem_ty, Type::Int | Type::Float | Type::Bool | Type::String) {
            let eq_expr = if *elem_ty == Type::String {
                "strcmp(a.data[i].ptr, val.ptr) == 0"
            } else {
                "a.data[i] == val"
            };
            writeln!(
                self.out,
                "static inline bool {arr_name}_contains({arr_name} a, {elem_c} val) {{ for (int64_t i = 0; i < a.length; i++) {{ if ({eq_expr}) return true; }} return false; }}"
            )
            .unwrap();
            writeln!(
                self.out,
                "static inline nami_opt_int_t {arr_name}_indexOf({arr_name} a, {elem_c} val) {{ for (int64_t i = 0; i < a.length; i++) {{ if ({eq_expr}) return (nami_opt_int_t){{ .has_value = true, .value = i }}; }} return (nami_opt_int_t){{ .has_value = false }}; }}"
            )
            .unwrap();
        }
        if *elem_ty == Type::String {
            writeln!(
                self.out,
                "static nami_str_t {arr_name}_join({arr_name} a, nami_str_t sep) {{ if (a.length == 0) return nami_str_lit(\"\"); size_t slen = strlen(sep.ptr); size_t total = 1; for (int64_t i = 0; i < a.length; i++) {{ total += strlen(a.data[i].ptr); if (i > 0) total += slen; }} char* buf = NULL; nami_str_t res = nami_str_alloc(total, &buf); if (!buf) return res; char* p = buf; for (int64_t i = 0; i < a.length; i++) {{ if (i > 0 && slen > 0) {{ memcpy(p, sep.ptr, slen); p += slen; }} size_t elen = strlen(a.data[i].ptr); memcpy(p, a.data[i].ptr, elen); p += elen; }} *p = '\\0'; return res; }}"
            )
            .unwrap();
        }
        Ok(())
    }

    fn emit_map_runtime_helpers(
        &mut self,
        map_name: &str,
        key_ty: &Type,
        val_ty: &Type,
    ) -> Result<(), CodegenError> {
        let key_c = c_type_name(key_ty)?;
        let val_c = c_type_name(val_ty)?;
        let arr_k = c_type_name(&Type::Array(Box::new(key_ty.clone())))?;
        let arr_v = c_type_name(&Type::Array(Box::new(val_ty.clone())))?;
        let opt_v = if matches!(val_ty, Type::Nullable(_)) {
            c_type_name(val_ty)?
        } else {
            c_type_name(&Type::Nullable(Box::new(val_ty.clone())))?
        };
        let hash_expr = match key_ty {
            Type::String => "nami_hash_str(key)",
            Type::Int => "nami_hash_int(key)",
            Type::Bool => "nami_hash_bool(key)",
            other => {
                return Err(CodegenError {
                    message: format!("unsupported map key type `{other}` in C codegen"),
                });
            }
        };
        let key_eq = match key_ty {
            Type::String => "strcmp(e->key.ptr, key.ptr) == 0",
            _ => "e->key == key",
        };
        let retain_k = self.retain_expr_for_type(key_ty, "key")?;
        let release_k = match self.release_stmt_for_type(key_ty, "e->key")? {
            Some(stmt) => format!("{stmt} "),
            None => String::new(),
        };
        let retain_val = self.retain_expr_for_type(val_ty, "val")?;
        let release_v = match self.release_stmt_for_type(val_ty, "e->value")? {
            Some(stmt) => format!("{stmt} "),
            None => String::new(),
        };
        let opt_return_hit = if matches!(val_ty, Type::Nullable(_)) {
            "return e->value;".to_string()
        } else {
            format!("return ({opt_v}){{ .has_value = true, .value = e->value }};")
        };

        writeln!(
            self.out,
            "static inline void {map_name}_grow({map_name}* m, int64_t new_cap) {{ {map_name}_entry_t* ne = ({map_name}_entry_t*)calloc((size_t)new_cap, sizeof({map_name}_entry_t)); if (!ne) {{ fprintf(stderr, \"panic: out of memory\\n\"); exit(1); }} for (int64_t i = 0; i < m->cap; i++) {{ if (m->entries[i].state == 1) {{ {key_c} key = m->entries[i].key; size_t idx = (size_t)({hash_expr} & (uint64_t)(new_cap - 1)); while (ne[idx].state == 1) {{ idx = (idx + 1) & (size_t)(new_cap - 1); }} ne[idx] = m->entries[i]; }} }} if (!m->entries) {{\n#ifdef NAMI_ARC_DEBUG\n    nami_arc_live++;\n#endif\n    }} free(m->entries); m->entries = ne; m->cap = new_cap; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void {map_name}_set({map_name}* m, {key_c} key, {val_c} val) {{ if (m->cap == 0 || (m->length + 1) * 10 >= m->cap * 7) {{ int64_t ncap = m->cap == 0 ? 8 : m->cap * 2; {map_name}_grow(m, ncap); }} size_t mask = (size_t)(m->cap - 1); size_t idx = (size_t)({hash_expr} & (uint64_t)mask); size_t first_tomb = (size_t)-1; while (true) {{ {map_name}_entry_t* e = &m->entries[idx]; if (e->state == 0) {{ size_t dst = (first_tomb != (size_t)-1) ? first_tomb : idx; m->entries[dst].state = 1; m->entries[dst].key = {retain_k}; m->entries[dst].value = {retain_val}; m->length++; return; }} if (e->state == 1 && ({key_eq})) {{ {release_v}e->value = {retain_val}; return; }} if (e->state == 2 && first_tomb == (size_t)-1) {{ first_tomb = idx; }} idx = (idx + 1) & mask; }} }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline {opt_v} {map_name}_get({map_name} m, {key_c} key) {{ if (m.cap == 0 || m.length == 0) return ({opt_v}){{ .has_value = false }}; size_t mask = (size_t)(m.cap - 1); size_t idx = (size_t)({hash_expr} & (uint64_t)mask); while (true) {{ {map_name}_entry_t* e = &m.entries[idx]; if (e->state == 0) return ({opt_v}){{ .has_value = false }}; if (e->state == 1 && ({key_eq})) {{ {opt_return_hit} }} idx = (idx + 1) & mask; }} }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline bool {map_name}_has({map_name} m, {key_c} key) {{ if (m.cap == 0 || m.length == 0) return false; size_t mask = (size_t)(m.cap - 1); size_t idx = (size_t)({hash_expr} & (uint64_t)mask); while (true) {{ {map_name}_entry_t* e = &m.entries[idx]; if (e->state == 0) return false; if (e->state == 1 && ({key_eq})) return true; idx = (idx + 1) & mask; }} }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline bool {map_name}_delete({map_name}* m, {key_c} key) {{ if (m->cap == 0 || m->length == 0) return false; size_t mask = (size_t)(m->cap - 1); size_t idx = (size_t)({hash_expr} & (uint64_t)mask); while (true) {{ {map_name}_entry_t* e = &m->entries[idx]; if (e->state == 0) return false; if (e->state == 1 && ({key_eq})) {{ {release_k}{release_v}e->state = 2; m->length--; return true; }} idx = (idx + 1) & mask; }} }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void {map_name}_clear({map_name}* m) {{ if (!m->entries) return; for (int64_t i = 0; i < m->cap; i++) {{ {map_name}_entry_t* e = &m->entries[i]; if (e->state == 1) {{ {release_k}{release_v}}} e->state = 0; }} m->length = 0; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void {map_name}_free({map_name}* m) {{ if (m->entries) {{ for (int64_t i = 0; i < m->cap; i++) {{ {map_name}_entry_t* e = &m->entries[i]; if (e->state == 1) {{ {release_k}{release_v}}} }} free(m->entries); m->entries = NULL; m->length = 0; m->cap = 0;\n#ifdef NAMI_ARC_DEBUG\n    nami_arc_live--;\n#endif\n    }} }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline {map_name} {map_name}_clone({map_name} m) {{ {map_name} out = ({map_name}){{ .entries = NULL, .length = 0, .cap = 0 }}; if (m.length == 0) return out; {map_name}_grow(&out, m.cap); for (int64_t i = 0; i < m.cap; i++) {{ if (m.entries[i].state == 1) {{ {map_name}_set(&out, m.entries[i].key, m.entries[i].value); }} }} return out; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline {arr_k} {map_name}_keys({map_name} m) {{ {arr_k} out = ({arr_k}){{ .data = NULL, .length = 0, .cap = 0, .heap = false }}; for (int64_t i = 0; i < m.cap; i++) {{ if (m.entries[i].state == 1) {{ {arr_k}_push(&out, m.entries[i].key); }} }} return out; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline {arr_v} {map_name}_values({map_name} m) {{ {arr_v} out = ({arr_v}){{ .data = NULL, .length = 0, .cap = 0, .heap = false }}; for (int64_t i = 0; i < m.cap; i++) {{ if (m.entries[i].state == 1) {{ {arr_v}_push(&out, m.entries[i].value); }} }} return out; }}"
        )
        .unwrap();
        Ok(())
    }

    fn type_has_heap(&self, ty: &Type) -> bool {
        let mut visited = HashSet::new();
        self.type_has_heap_inner(ty, &mut visited)
    }

    fn type_has_heap_inner(&self, ty: &Type, visited: &mut HashSet<String>) -> bool {
        match ty {
            Type::String | Type::Error | Type::Array(_) | Type::Map(_, _) | Type::Weak(_) => true,
            Type::Nullable(inner) => self.type_has_heap_inner(inner, visited),
            Type::Tuple(elems) => elems.iter().any(|e| self.type_has_heap_inner(e, visited)),
            Type::Named(name) => {
                if self.ref_types.contains(name) {
                    return true;
                }
                if !visited.insert(name.clone()) {
                    return false;
                }
                if let Some(fields) = self.structs.get(name) {
                    return fields
                        .iter()
                        .any(|(_, fty)| self.type_has_heap_inner(fty, visited));
                }
                if let Some(uinfo) = self.unions.get(name) {
                    return uinfo.variants.iter().any(|v| {
                        v.fields
                            .iter()
                            .any(|(_, fty)| self.type_has_heap_inner(fty, visited))
                    });
                }
                false
            }
            _ => false,
        }
    }

    fn needs_retain_after_emit_as(&self, expr: &Expr, actual: &Type, expected: &Type) -> bool {
        if !self.type_has_heap(expected) || !is_borrowed_expr(expr) {
            return false;
        }
        // `emit_expr_as` already retains/downgrades/loads when converting into Weak or Nullable.
        if matches!(expected, Type::Weak(_)) {
            return false;
        }
        if matches!(expected, Type::Nullable(_)) && actual != expected {
            return false;
        }
        true
    }

    fn retain_expr_for_type(&self, ty: &Type, expr: &str) -> Result<String, CodegenError> {
        if !self.type_has_heap(ty) {
            return Ok(expr.to_string());
        }
        match ty {
            Type::String => Ok(format!("nami_str_retain({expr})")),
            Type::Array(_) | Type::Map(_, _) => Ok(format!("{}_clone({expr})", c_type_name(ty)?)),
            Type::Error | Type::Nullable(_) | Type::Weak(_) | Type::Tuple(_) | Type::Named(_) => {
                Ok(format!("{}_retain({expr})", c_type_name(ty)?))
            }
            _ => Ok(expr.to_string()),
        }
    }

    fn release_stmt_for_type(&self, ty: &Type, expr: &str) -> Result<Option<String>, CodegenError> {
        if !self.type_has_heap(ty) {
            return Ok(None);
        }
        match ty {
            Type::String => Ok(Some(format!("nami_str_release({expr});"))),
            Type::Array(_) | Type::Map(_, _) => {
                Ok(Some(format!("{}_free(&{expr});", c_type_name(ty)?)))
            }
            Type::Error | Type::Nullable(_) | Type::Weak(_) | Type::Tuple(_) | Type::Named(_) => {
                Ok(Some(format!("{}_release(&{expr});", c_type_name(ty)?)))
            }
            _ => Ok(None),
        }
    }

    fn emit_composite_arc_helpers(
        &mut self,
        tuple_defs: &[(String, Vec<Type>)],
        struct_order: &[String],
        union_order: &[String],
        array_defs: &[(String, Type)],
        map_defs: &[(String, Type, Type)],
        opt_struct_types: &BTreeSet<String>,
    ) -> Result<(), CodegenError> {
        // Error
        writeln!(
            self.out,
            "static inline nami_error_t nami_error_t_retain(nami_error_t e) {{ e.message = nami_str_retain(e.message); return e; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void nami_error_t_release(nami_error_t* e) {{ nami_str_release(e->message); }}"
        )
        .unwrap();
        // Builtin heap optionals
        writeln!(
            self.out,
            "static inline nami_opt_string_t nami_opt_string_t_retain(nami_opt_string_t o) {{ if (o.has_value) o.value = nami_str_retain(o.value); return o; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void nami_opt_string_t_release(nami_opt_string_t* o) {{ if (o->has_value) nami_str_release(o->value); }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline nami_opt_error_t nami_opt_error_t_retain(nami_opt_error_t o) {{ if (o.has_value) o.value = nami_error_t_retain(o.value); return o; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void nami_opt_error_t_release(nami_opt_error_t* o) {{ if (o->has_value) nami_error_t_release(&o->value); }}"
        )
        .unwrap();

        // Tuples
        for (name, elems) in tuple_defs {
            if !elems.iter().any(|e| self.type_has_heap(e)) {
                continue;
            }
            let mut retain_stmts = Vec::new();
            let mut release_stmts = Vec::new();
            for (i, ety) in elems.iter().enumerate() {
                if self.type_has_heap(ety) {
                    let r_expr = self.retain_expr_for_type(ety, &format!("v.v{i}"))?;
                    retain_stmts.push(format!("v.v{i} = {r_expr};"));
                    if let Some(rel) = self.release_stmt_for_type(ety, &format!("v->v{i}"))? {
                        release_stmts.push(rel);
                    }
                }
            }
            writeln!(
                self.out,
                "static inline {name} {name}_retain({name} v) {{ {} return v; }}",
                retain_stmts.join(" ")
            )
            .unwrap();
            writeln!(
                self.out,
                "static inline void {name}_release({name}* v) {{ {} }}",
                release_stmts.join(" ")
            )
            .unwrap();
        }

        // Structs & ref types
        for s_name in struct_order {
            let fields = self.structs.get(s_name).unwrap().clone();
            if self.ref_types.contains(s_name) {
                let mut release_stmts = Vec::new();
                for (fname, fty) in &fields {
                    if let Some(rel) = self.release_stmt_for_type(fty, &format!("box->{fname}"))? {
                        release_stmts.push(rel);
                    }
                }
                writeln!(
                    self.out,
                    "static inline {s_name} {s_name}_new({s_name}_box init) {{ {s_name} box = ({s_name})malloc(sizeof({s_name}_box)); if (!box) {{ fprintf(stderr, \"panic: out of memory\\n\"); exit(1); }} *box = init; box->strong_rc = 1; box->weak_rc = 1;\n#ifdef NAMI_ARC_DEBUG\n    nami_arc_live++;\n#endif\n    return box; }}"
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static inline {s_name} {s_name}_retain({s_name} v) {{ if (v) v->strong_rc++; return v; }}"
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static inline void {s_name}_release({s_name}* v) {{ if (*v && --((*v)->strong_rc) == 0) {{ {s_name} box = *v; *v = NULL; {} if (--(box->weak_rc) == 0) {{ free(box);\n#ifdef NAMI_ARC_DEBUG\n    nami_arc_live--;\n#endif\n    }} }} }}",
                    release_stmts.join(" ")
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static inline nami_weak_{s_name}_t nami_weak_{s_name}_t_from_strong({s_name} p) {{ if (p) p->weak_rc++; return (nami_weak_{s_name}_t){{ .ptr = p }}; }}"
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static inline nami_weak_{s_name}_t nami_weak_{s_name}_t_retain(nami_weak_{s_name}_t w) {{ if (w.ptr) w.ptr->weak_rc++; return w; }}"
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static inline void nami_weak_{s_name}_t_release(nami_weak_{s_name}_t* w) {{ if (w->ptr) {{ if (--(w->ptr->weak_rc) == 0) {{ free(w->ptr);\n#ifdef NAMI_ARC_DEBUG\n    nami_arc_live--;\n#endif\n    }} w->ptr = NULL; }} }}"
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static inline nami_opt_{s_name}_t nami_weak_{s_name}_t_load(nami_weak_{s_name}_t w) {{ if (w.ptr && w.ptr->strong_rc > 0) {{ w.ptr->strong_rc++; return (nami_opt_{s_name}_t){{ .has_value = true, .value = w.ptr }}; }} return (nami_opt_{s_name}_t){{ .has_value = false, .value = NULL }}; }}"
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static inline nami_opt_{s_name}_t nami_opt_{s_name}_t_retain(nami_opt_{s_name}_t o) {{ if (o.has_value) o.value = {s_name}_retain(o.value); return o; }}"
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static inline void nami_opt_{s_name}_t_release(nami_opt_{s_name}_t* o) {{ if (o->has_value) {s_name}_release(&o->value); }}"
                )
                .unwrap();
                continue;
            }
            if !fields.iter().any(|(_, fty)| self.type_has_heap(fty)) {
                continue;
            }
            let mut retain_stmts = Vec::new();
            let mut release_stmts = Vec::new();
            for (fname, fty) in &fields {
                if self.type_has_heap(fty) {
                    let r_expr = self.retain_expr_for_type(fty, &format!("v.{fname}"))?;
                    retain_stmts.push(format!("v.{fname} = {r_expr};"));
                    if let Some(rel) = self.release_stmt_for_type(fty, &format!("v->{fname}"))? {
                        release_stmts.push(rel);
                    }
                }
            }
            writeln!(
                self.out,
                "static inline {s_name} {s_name}_retain({s_name} v) {{ {} return v; }}",
                retain_stmts.join(" ")
            )
            .unwrap();
            writeln!(
                self.out,
                "static inline void {s_name}_release({s_name}* v) {{ {} }}",
                release_stmts.join(" ")
            )
            .unwrap();
            if opt_struct_types.contains(s_name) {
                writeln!(
                    self.out,
                    "static inline nami_opt_{s_name}_t nami_opt_{s_name}_t_retain(nami_opt_{s_name}_t o) {{ if (o.has_value) o.value = {s_name}_retain(o.value); return o; }}"
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static inline void nami_opt_{s_name}_t_release(nami_opt_{s_name}_t* o) {{ if (o->has_value) {s_name}_release(&o->value); }}"
                )
                .unwrap();
            }
        }

        // Unions
        for u_name in union_order {
            let info = self.unions.get(u_name).unwrap().clone();
            if !info
                .variants
                .iter()
                .any(|v| v.fields.iter().any(|(_, fty)| self.type_has_heap(fty)))
            {
                continue;
            }
            let mut retain_cases = Vec::new();
            let mut release_cases = Vec::new();
            for (idx, v) in info.variants.iter().enumerate() {
                let mut r_body = Vec::new();
                let mut rel_body = Vec::new();
                for (fname, fty) in &v.fields {
                    if self.type_has_heap(fty) {
                        let r_expr =
                            self.retain_expr_for_type(fty, &format!("v.data.v{idx}.{fname}"))?;
                        r_body.push(format!("v.data.v{idx}.{fname} = {r_expr};"));
                        if let Some(rel) =
                            self.release_stmt_for_type(fty, &format!("v->data.v{idx}.{fname}"))?
                        {
                            rel_body.push(rel);
                        }
                    }
                }
                if !r_body.is_empty() {
                    retain_cases.push(format!("case {idx}: {} break;", r_body.join(" ")));
                }
                if !rel_body.is_empty() {
                    release_cases.push(format!("case {idx}: {} break;", rel_body.join(" ")));
                }
            }
            writeln!(
                self.out,
                "static inline {u_name} {u_name}_retain({u_name} v) {{ switch (v.tag) {{ {} default: break; }} return v; }}",
                retain_cases.join(" ")
            )
            .unwrap();
            writeln!(
                self.out,
                "static inline void {u_name}_release({u_name}* v) {{ switch (v->tag) {{ {} default: break; }} }}",
                release_cases.join(" ")
            )
            .unwrap();
        }

        // Optional wrappers for arrays & maps
        for (arr_name, elem_ty) in array_defs {
            let arr_opt_key = format!("arr_{}", c_mangle_part(elem_ty)?);
            if opt_struct_types.contains(&arr_opt_key) {
                writeln!(
                    self.out,
                    "static inline nami_opt_{arr_opt_key}_t nami_opt_{arr_opt_key}_t_retain(nami_opt_{arr_opt_key}_t o) {{ if (o.has_value) o.value = {arr_name}_clone(o.value); return o; }}"
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static inline void nami_opt_{arr_opt_key}_t_release(nami_opt_{arr_opt_key}_t* o) {{ if (o->has_value) {arr_name}_free(&o->value); }}"
                )
                .unwrap();
            }
        }
        for (map_name, key_ty, val_ty) in map_defs {
            let map_opt_key = format!("map_{}_{}", c_mangle_part(key_ty)?, c_mangle_part(val_ty)?);
            if opt_struct_types.contains(&map_opt_key) {
                writeln!(
                    self.out,
                    "static inline nami_opt_{map_opt_key}_t nami_opt_{map_opt_key}_t_retain(nami_opt_{map_opt_key}_t o) {{ if (o.has_value) o.value = {map_name}_clone(o.value); return o; }}"
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static inline void nami_opt_{map_opt_key}_t_release(nami_opt_{map_opt_key}_t* o) {{ if (o->has_value) {map_name}_free(&o->value); }}"
                )
                .unwrap();
            }
        }

        Ok(())
    }

    fn emit_hof_var_decl(
        &mut self,
        name: &str,
        value: &Expr,
    ) -> Result<Option<Type>, CodegenError> {
        let ExprKind::Call { callee, args } = &value.kind else {
            return Ok(None);
        };
        let ExprKind::Member { object, property } = &callee.kind else {
            return Ok(None);
        };
        if !matches!(property.as_str(), "map" | "filter" | "find") || args.len() != 1 {
            return Ok(None);
        }
        let ExprKind::Arrow { param, body } = &args[0].kind else {
            return Ok(None);
        };
        let Type::Array(elem_ty) = self.infer_expr(object) else {
            return Ok(None);
        };
        let obj_c = self.emit_expr(object)?;
        let idx_tmp = self.next_tmp("i");

        match property.as_str() {
            "map" => {
                let out_elem_ty =
                    self.infer_expr_with_bindings(body, &[(param.clone(), (*elem_ty).clone())]);
                let out_arr_ty = Type::Array(Box::new(out_elem_ty.clone()));
                let arr_c = c_type_name(&out_arr_ty)?;
                self.extra_array_defs.push((arr_c.clone(), out_elem_ty.clone()));
                let out_elem_c = c_type_name(&out_elem_ty)?;
                let _ = out_elem_c;
                self.write_indent();
                writeln!(
                    self.out,
                    "{arr_c} {name} = ({arr_c}){{ .data = NULL, .length = 0, .cap = 0, .heap = false }};"
                )
                .unwrap();
                self.write_indent();
                writeln!(
                    self.out,
                    "for (int64_t {idx_tmp} = 0; {idx_tmp} < {obj_c}.length; {idx_tmp}++) {{"
                )
                .unwrap();
                self.indent += 1;
                self.push_scope();
                let decl = format_var_decl(false, &elem_ty, param)?;
                self.write_indent();
                writeln!(self.out, "{decl} = {obj_c}.data[{idx_tmp}];").unwrap();
                self.define(param.clone(), (*elem_ty).clone());
                let body_c = self.emit_expr(body)?;
                if out_elem_ty == Type::String && !is_borrowed_expr(body) && !matches!(body.kind, ExprKind::String(_)) {
                    let tmp = self.next_tmp("mstr");
                    self.write_indent();
                    writeln!(self.out, "const nami_str_t {tmp} = {body_c};").unwrap();
                    self.write_indent();
                    writeln!(self.out, "{arr_c}_push(&{name}, {tmp});").unwrap();
                    self.write_indent();
                    writeln!(self.out, "nami_str_release({tmp});").unwrap();
                } else {
                    self.write_indent();
                    writeln!(self.out, "{arr_c}_push(&{name}, {body_c});").unwrap();
                }
                self.pop_scope();
                self.indent -= 1;
                self.write_indent();
                writeln!(self.out, "}}").unwrap();
                self.track_owned_var(name.to_string(), out_arr_ty.clone());
                self.define(name.to_string(), out_arr_ty.clone());
                Ok(Some(out_arr_ty))
            }
            "filter" => {
                let out_arr_ty = Type::Array(elem_ty.clone());
                let arr_c = c_type_name(&out_arr_ty)?;
                self.extra_array_defs.push((arr_c.clone(), (*elem_ty).clone()));
                self.write_indent();
                writeln!(
                    self.out,
                    "{arr_c} {name} = ({arr_c}){{ .data = NULL, .length = 0, .cap = 0, .heap = false }};"
                )
                .unwrap();
                self.write_indent();
                writeln!(
                    self.out,
                    "for (int64_t {idx_tmp} = 0; {idx_tmp} < {obj_c}.length; {idx_tmp}++) {{"
                )
                .unwrap();
                self.indent += 1;
                self.push_scope();
                let decl = format_var_decl(false, &elem_ty, param)?;
                self.write_indent();
                writeln!(self.out, "{decl} = {obj_c}.data[{idx_tmp}];").unwrap();
                self.define(param.clone(), (*elem_ty).clone());
                let cond_c = self.emit_expr(body)?;
                self.write_indent();
                writeln!(self.out, "if ({cond_c}) {{ {arr_c}_push(&{name}, {param}); }}").unwrap();
                self.pop_scope();
                self.indent -= 1;
                self.write_indent();
                writeln!(self.out, "}}").unwrap();
                self.track_owned_var(name.to_string(), out_arr_ty.clone());
                self.define(name.to_string(), out_arr_ty.clone());
                Ok(Some(out_arr_ty))
            }
            "find" => {
                let opt_ty = Type::Nullable(elem_ty.clone());
                let opt_c = c_type_name(&opt_ty)?;
                self.write_indent();
                writeln!(self.out, "{opt_c} {name} = ({opt_c}){{ .has_value = false }};").unwrap();
                self.write_indent();
                writeln!(
                    self.out,
                    "for (int64_t {idx_tmp} = 0; {idx_tmp} < {obj_c}.length; {idx_tmp}++) {{"
                )
                .unwrap();
                self.indent += 1;
                self.push_scope();
                let decl = format_var_decl(false, &elem_ty, param)?;
                self.write_indent();
                writeln!(self.out, "{decl} = {obj_c}.data[{idx_tmp}];").unwrap();
                self.define(param.clone(), (*elem_ty).clone());
                let cond_c = self.emit_expr(body)?;
                self.write_indent();
                writeln!(
                    self.out,
                    "if ({cond_c}) {{ {name} = ({opt_c}){{ .has_value = true, .value = {param} }}; break; }}"
                )
                .unwrap();
                self.pop_scope();
                self.indent -= 1;
                self.write_indent();
                writeln!(self.out, "}}").unwrap();
                self.define(name.to_string(), opt_ty.clone());
                Ok(Some(opt_ty))
            }
            _ => Ok(None),
        }
    }

    fn format_fn_signature(&self, func: &FunctionDecl) -> Result<String, CodegenError> {
        let ret_ty = func
            .return_type
            .as_ref()
            .map(resolve_type)
            .unwrap_or(Type::Void);
        let c_ret = c_type_name(&ret_ty)?;
        let (c_name, is_mutating_method) = if let Some(ref recv_expr) = func.receiver {
            let recv_key = type_key(&resolve_type(recv_expr));
            let is_mut = !self.ref_types.contains(&recv_key)
                && self
                    .mutating_methods
                    .contains(&(recv_key.clone(), func.name.clone()));
            (format!("{recv_key}_{}", func.name), is_mut)
        } else {
            (c_fn_name(&func.name), false)
        };
        let mut params = Vec::new();
        for (idx, p) in func.params.iter().enumerate() {
            let p_ty = resolve_type(&p.ty);
            let base = c_type_name(&p_ty)?;
            if func.receiver.is_some() && idx == 0 && p.name == "self" {
                if is_mutating_method {
                    params.push(format!("{base}* self"));
                } else {
                    params.push(format!("{base} self"));
                }
            } else {
                params.push(format!("{base} {}", p.name));
            }
        }
        let param_list = if params.is_empty() {
            "void".to_string()
        } else {
            params.join(", ")
        };
        Ok(format!("{c_ret} {c_name}({param_list})"))
    }

    fn emit_function(&mut self, func: &FunctionDecl) -> Result<(), CodegenError> {
        self.in_main = func.receiver.is_none() && func.name == "main";
        self.self_is_ptr = func.receiver.as_ref().is_some_and(|r| {
            let recv_key = type_key(&resolve_type(r));
            self.ref_types.contains(&recv_key)
                || self
                    .mutating_methods
                    .contains(&(recv_key, func.name.clone()))
        });
        self.current_return_ty = func
            .return_type
            .as_ref()
            .map(resolve_type)
            .unwrap_or(Type::Void);
        self.narrowed_non_null.clear();

        if self.in_main {
            writeln!(self.out, "int main(int _nami_argc, char** _nami_argv) {{").unwrap();
            writeln!(self.out, "    nami_argc = _nami_argc;").unwrap();
            writeln!(self.out, "    nami_argv = _nami_argv;").unwrap();
        } else {
            let sig = self.format_fn_signature(func)?;
            writeln!(self.out, "{sig} {{").unwrap();
        }

        self.indent += 1;
        self.push_scope();
        for p in &func.params {
            self.define(p.name.clone(), resolve_type(&p.ty));
        }

        let always_returns = self.emit_block_stmts(&func.body)?;
        if !always_returns {
            self.emit_top_scope_releases();
        }

        if self.in_main {
            writeln!(self.out, "#ifdef NAMI_ARC_DEBUG").unwrap();
            self.write_indent();
            writeln!(
                self.out,
                "fprintf(stderr, \"ARC_LIVE=%\" PRId64 \"\\n\", nami_arc_live);"
            )
            .unwrap();
            writeln!(self.out, "#endif").unwrap();
            self.write_indent();
            writeln!(self.out, "return 0;").unwrap();
        }

        self.pop_scope();
        self.indent -= 1;
        writeln!(self.out, "}}").unwrap();
        self.in_main = false;
        self.self_is_ptr = false;
        self.narrowed_non_null.clear();
        Ok(())
    }

    fn emit_block_stmts(&mut self, block: &Block) -> Result<bool, CodegenError> {
        let mut always_returns = false;
        for stmt in &block.stmts {
            if self.emit_stmt(stmt)? {
                always_returns = true;
            }
        }
        Ok(always_returns)
    }

    fn emit_stmt(&mut self, stmt: &Stmt) -> Result<bool, CodegenError> {
        match stmt {
            Stmt::VarDecl {
                mutable,
                pattern,
                ty,
                value,
                ..
            } => {
                match pattern {
                    BindingPattern::Ident(name) => {
                        if self.emit_hof_var_decl(name, value)?.is_some() {
                            return Ok(false);
                        }
                        if let ExprKind::Try { expr: inner } = &value.kind {
                            let inner_ty = self.infer_expr(inner);
                            let inner_c = self.emit_expr(inner)?;
                            let tmp = self.next_tmp("try");
                            let inner_c_ty = c_type_name(&inner_ty)?;
                            self.write_indent();
                            writeln!(self.out, "const {inner_c_ty} {tmp} = {inner_c};").unwrap();

                            let unwrapped_ty = match &inner_ty {
                                Type::Tuple(elems)
                                    if elems.len() == 2
                                        && matches!(&elems[1], Type::Nullable(e) if **e == Type::Error) =>
                                {
                                    let ret_ty = self.current_return_ty.clone();
                                    let ret_c = c_type_name(&ret_ty)?;
                                    let zero_c = match &ret_ty {
                                        Type::Tuple(r) => c_zero_value(&r[0])?,
                                        _ => "0".to_string(),
                                    };
                                    self.write_indent();
                                    writeln!(self.out, "if ({tmp}.v1.has_value) {{").unwrap();
                                    self.indent += 1;
                                    self.emit_all_releases(None);
                                    self.write_indent();
                                    writeln!(
                                        self.out,
                                        "return ({ret_c}){{ .v0 = {zero_c}, .v1 = {tmp}.v1 }};"
                                    )
                                    .unwrap();
                                    self.indent -= 1;
                                    self.write_indent();
                                    writeln!(self.out, "}}").unwrap();

                                    let val_ty = elems[0].clone();
                                    let decl = format_var_decl(*mutable, &val_ty, name)?;
                                    self.write_indent();
                                    writeln!(self.out, "{decl} = {tmp}.v0;").unwrap();
                                    val_ty
                                }
                                Type::Nullable(unwrapped) => {
                                    let ret_c = c_type_name(&self.current_return_ty)?;
                                    self.write_indent();
                                    writeln!(self.out, "if (!{tmp}.has_value) {{").unwrap();
                                    self.indent += 1;
                                    self.emit_all_releases(None);
                                    self.write_indent();
                                    writeln!(
                                        self.out,
                                        "return ({ret_c}){{ .has_value = false }};"
                                    )
                                    .unwrap();
                                    self.indent -= 1;
                                    self.write_indent();
                                    writeln!(self.out, "}}").unwrap();

                                    let val_ty = (**unwrapped).clone();
                                    let decl = format_var_decl(*mutable, &val_ty, name)?;
                                    self.write_indent();
                                    writeln!(self.out, "{decl} = {tmp}.value;").unwrap();
                                    val_ty
                                }
                                other => {
                                    return Err(CodegenError {
                                        message: format!(
                                            "`?` codegen does not support type `{other}`"
                                        ),
                                    });
                                }
                            };
                            self.track_owned_var(name.clone(), unwrapped_ty.clone());
                            self.define(name.clone(), unwrapped_ty);
                            return Ok(false);
                        }
                        if let ExprKind::Switch { subject, arms } = &value.kind {
                            let inferred = self.infer_expr(value);
                            let final_ty = ty.as_ref().map(resolve_type).unwrap_or(inferred);
                            let base_c = c_type_name(&final_ty)?;
                            self.write_indent();
                            writeln!(self.out, "{base_c} {name};").unwrap();
                            self.emit_switch_stmt(subject, arms, SwitchTarget::AssignVar(name.clone()))?;
                            self.track_owned_var(name.clone(), final_ty.clone());
                            self.define(name.clone(), final_ty);
                            return Ok(false);
                        }
                        let inferred = self.infer_expr(value);
                        let final_ty = ty.as_ref().map(resolve_type).unwrap_or(inferred.clone());
                        let decl = if self.type_has_heap(&final_ty) && final_ty != Type::String {
                            format!("{} {name}", c_type_name(&final_ty)?)
                        } else {
                            format_var_decl(*mutable, &final_ty, name)?
                        };
                        let (raw_val_c, hoisted_temps) =
                            if let ExprKind::Template(parts) = &value.kind {
                                self.emit_template_with_temps(parts)?
                            } else {
                                (self.emit_expr_as(value, Some(&final_ty))?, Vec::new())
                            };
                        let val_c = if self.needs_retain_after_emit_as(value, &inferred, &final_ty) {
                            self.retain_expr_for_type(&final_ty, &raw_val_c)?
                        } else {
                            raw_val_c
                        };
                        self.write_indent();
                        writeln!(self.out, "{decl} = {val_c};").unwrap();
                        for t in hoisted_temps.into_iter().rev() {
                            self.write_indent();
                            writeln!(self.out, "nami_str_release({t});").unwrap();
                        }
                        self.track_owned_var(name.clone(), final_ty.clone());
                        self.define(name.clone(), final_ty);
                    }
                    BindingPattern::Tuple(names) => {
                        let val_ty = self.infer_expr(value);
                        let Type::Tuple(ref elems) = val_ty else {
                            return Err(CodegenError {
                                message: format!(
                                    "cannot destructure non-tuple type `{val_ty}` in C codegen"
                                ),
                            });
                        };
                        let tuple_c_ty = c_type_name(&val_ty)?;
                        let tmp = self.next_tmp("tuple");
                        let val_c = self.emit_expr_as(value, Some(&val_ty))?;
                        self.write_indent();
                        writeln!(self.out, "const {tuple_c_ty} {tmp} = {val_c};").unwrap();

                        for (idx, name) in names.iter().enumerate() {
                            let elem_ty = elems[idx].clone();
                            let decl = if self.type_has_heap(&elem_ty) && elem_ty != Type::String {
                                format!("{} {name}", c_type_name(&elem_ty)?)
                            } else {
                                format_var_decl(*mutable, &elem_ty, name)?
                            };
                            self.write_indent();
                            writeln!(self.out, "{decl} = {tmp}.v{idx};").unwrap();
                            self.track_owned_var(name.clone(), elem_ty.clone());
                            self.define(name.clone(), elem_ty);
                        }
                    }
                }
                Ok(false)
            }
            Stmt::Assign { target, value, .. } => {
                if let ExprKind::Index { object, index } = &target.kind {
                    let obj_c = self.emit_expr(object)?;
                    let idx_c = self.emit_expr(index)?;
                    let val_c = self.emit_expr(value)?;
                    let tmp_idx = self.next_tmp("idx");
                    self.write_indent();
                    writeln!(self.out, "const int64_t {tmp_idx} = {idx_c};").unwrap();
                    self.write_indent();
                    writeln!(
                        self.out,
                        "if ({tmp_idx} < 0 || {tmp_idx} >= {obj_c}.length) {{ fprintf(stderr, \"panic: index out of bounds\\n\"); exit(1); }}"
                    )
                    .unwrap();
                    self.write_indent();
                    writeln!(self.out, "{obj_c}.data[{tmp_idx}] = {val_c};").unwrap();
                    return Ok(false);
                }
                let target_ty = self.infer_expr(target);
                let value_ty = self.infer_expr(value);
                let lhs = self.emit_expr(target)?;
                let raw_rhs = self.emit_expr_as(value, Some(&target_ty))?;
                let needs_release = self.type_has_heap(&target_ty)
                    && (matches!(&target.kind, ExprKind::Member { .. })
                        || matches!(&target.kind, ExprKind::Ident(var_name) if self.is_owned_var(var_name)));
                if needs_release {
                    let rhs = if self.needs_retain_after_emit_as(value, &value_ty, &target_ty) {
                        self.retain_expr_for_type(&target_ty, &raw_rhs)?
                    } else {
                        raw_rhs
                    };
                    let tmp = self.next_tmp("assign");
                    let target_c = c_type_name(&target_ty)?;
                    self.write_indent();
                    writeln!(self.out, "const {target_c} {tmp} = {rhs};").unwrap();
                    if let Some(rel) = self.release_stmt_for_type(&target_ty, &lhs)? {
                        self.write_indent();
                        writeln!(self.out, "{rel}").unwrap();
                    }
                    self.write_indent();
                    writeln!(self.out, "{lhs} = {tmp};").unwrap();
                    return Ok(false);
                }
                self.write_indent();
                writeln!(self.out, "{lhs} = {raw_rhs};").unwrap();
                Ok(false)
            }
            Stmt::Return { value, .. } => {
                if !self.in_main
                    && let Some(expr) = value
                    && let ExprKind::Switch { subject, arms } = &expr.kind
                {
                    self.emit_switch_stmt(subject, arms, SwitchTarget::Return)?;
                    return Ok(true);
                }
                if self.in_main {
                    self.emit_all_releases(None);
                    writeln!(self.out, "#ifdef NAMI_ARC_DEBUG").unwrap();
                    self.write_indent();
                    writeln!(
                        self.out,
                        "fprintf(stderr, \"ARC_LIVE=%\" PRId64 \"\\n\", nami_arc_live);"
                    )
                    .unwrap();
                    writeln!(self.out, "#endif").unwrap();
                    self.write_indent();
                    writeln!(self.out, "return 0;").unwrap();
                } else if let Some(expr) = value {
                    let expected = self.current_return_ty.clone();
                    let val_c = self.emit_expr_as(expr, Some(&expected))?;
                    if self.type_has_heap(&expected) {
                        if let ExprKind::Ident(var_name) = &expr.kind {
                            if self.is_owned_var(var_name) {
                                // Move ownership out to caller without extra retain/release!
                                self.emit_all_releases(Some(var_name));
                                self.write_indent();
                                writeln!(self.out, "return {val_c};").unwrap();
                            } else {
                                let retained = self.retain_expr_for_type(&expected, &val_c)?;
                                self.emit_all_releases(None);
                                self.write_indent();
                                writeln!(self.out, "return {retained};").unwrap();
                            }
                        } else {
                            let tmp = self.next_tmp("ret");
                            let ret_c = c_type_name(&expected)?;
                            let init = if is_borrowed_expr(expr) {
                                self.retain_expr_for_type(&expected, &val_c)?
                            } else {
                                val_c
                            };
                            self.write_indent();
                            writeln!(self.out, "const {ret_c} {tmp} = {init};").unwrap();
                            self.emit_all_releases(None);
                            self.write_indent();
                            writeln!(self.out, "return {tmp};").unwrap();
                        }
                    } else {
                        self.emit_all_releases(None);
                        self.write_indent();
                        writeln!(self.out, "return {val_c};").unwrap();
                    }
                } else {
                    self.emit_all_releases(None);
                    self.write_indent();
                    writeln!(self.out, "return;").unwrap();
                }
                Ok(true)
            }
            Stmt::If {
                condition,
                then_block,
                else_branch,
                ..
            } => {
                let null_check = extract_null_check(condition);
                let cond_c = self.emit_expr(condition)?;
                self.write_indent();
                writeln!(self.out, "if ({cond_c}) {{").unwrap();

                let saved_narrow = self.narrowed_non_null.clone();
                if let Some((ref var, is_eq_null)) = null_check
                    && !is_eq_null
                {
                    self.narrowed_non_null.insert(var.clone());
                }
                self.indent += 1;
                self.push_scope();
                let then_returns = self.emit_block_stmts(then_block)?;
                if !then_returns {
                    self.emit_top_scope_releases();
                }
                self.pop_scope();
                self.indent -= 1;

                self.narrowed_non_null = saved_narrow.clone();
                self.write_indent();
                let else_returns = match else_branch {
                    None => {
                        writeln!(self.out, "}}").unwrap();
                        false
                    }
                    Some(ElseBranch::Block(else_block)) => {
                        if let Some((ref var, is_eq_null)) = null_check
                            && is_eq_null
                        {
                            self.narrowed_non_null.insert(var.clone());
                        }
                        writeln!(self.out, "}} else {{").unwrap();
                        self.indent += 1;
                        self.push_scope();
                        let r = self.emit_block_stmts(else_block)?;
                        if !r {
                            self.emit_top_scope_releases();
                        }
                        self.pop_scope();
                        self.indent -= 1;
                        self.write_indent();
                        writeln!(self.out, "}}").unwrap();
                        r
                    }
                    Some(ElseBranch::If(else_if)) => {
                        if let Some((ref var, is_eq_null)) = null_check
                            && is_eq_null
                        {
                            self.narrowed_non_null.insert(var.clone());
                        }
                        write!(self.out, "}} else ").unwrap();
                        let saved_indent = self.indent;
                        self.indent = 0;
                        let r = self.emit_stmt(else_if)?;
                        self.indent = saved_indent;
                        r
                    }
                };

                self.narrowed_non_null = saved_narrow;
                let then_exits = then_returns || block_always_exits(then_block);
                let else_exits = else_returns
                    || match else_branch {
                        Some(ElseBranch::Block(b)) => block_always_exits(b),
                        Some(ElseBranch::If(s)) => stmt_always_exits(s),
                        None => false,
                    };
                if let Some((var, is_eq_null)) = null_check
                    && ((then_exits && !else_exits && is_eq_null)
                        || (!then_exits && else_exits && !is_eq_null))
                {
                    self.narrowed_non_null.insert(var);
                }

                Ok(then_returns && else_returns)
            }
            Stmt::While {
                condition, body, ..
            } => {
                let cond_c = self.emit_expr(condition)?;
                self.write_indent();
                writeln!(self.out, "while ({cond_c}) {{").unwrap();
                self.indent += 1;
                self.push_scope();
                self.loop_arc_markers.push(self.owned_scopes.len() - 1);
                self.loop_continue_labels.push(None);
                let body_returns = self.emit_block_stmts(body)?;
                if !body_returns {
                    self.emit_top_scope_releases();
                }
                self.loop_continue_labels.pop();
                self.loop_arc_markers.pop();
                self.pop_scope();
                self.indent -= 1;
                self.write_indent();
                writeln!(self.out, "}}").unwrap();
                Ok(false)
            }
            Stmt::ForOf {
                mutable,
                binding,
                iterable,
                body,
                ..
            } => {
                let iter_ty = self.infer_expr(iterable);
                let elem_ty = match iter_ty {
                    Type::Array(inner) => *inner,
                    other => {
                        return Err(CodegenError {
                            message: format!("for..of codegen requires array type, got `{other}`"),
                        });
                    }
                };
                let iter_c = self.emit_expr(iterable)?;
                let idx_tmp = self.next_tmp("i");
                self.write_indent();
                writeln!(
                    self.out,
                    "for (int64_t {idx_tmp} = 0; {idx_tmp} < {iter_c}.length; {idx_tmp}++) {{"
                )
                .unwrap();
                self.indent += 1;
                self.push_scope();
                self.loop_arc_markers.push(self.owned_scopes.len() - 1);
                self.loop_continue_labels.push(None);
                let decl = format_var_decl(*mutable, &elem_ty, binding)?;
                self.write_indent();
                writeln!(self.out, "{decl} = {iter_c}.data[{idx_tmp}];").unwrap();
                self.define(binding.clone(), elem_ty);
                let body_returns = self.emit_block_stmts(body)?;
                if !body_returns {
                    self.emit_top_scope_releases();
                }
                self.loop_continue_labels.pop();
                self.loop_arc_markers.pop();
                self.pop_scope();
                self.indent -= 1;
                self.write_indent();
                writeln!(self.out, "}}").unwrap();
                Ok(false)
            }
            Stmt::ForClassic {
                init,
                condition,
                update,
                body,
                ..
            } => {
                let cont_label = self.next_tmp("cont");
                self.write_indent();
                writeln!(self.out, "{{").unwrap();
                self.indent += 1;
                self.push_scope();
                if let Some(init_stmt) = init {
                    self.emit_stmt(init_stmt)?;
                }
                let cond_c = if let Some(c) = condition {
                    self.emit_expr(c)?
                } else {
                    "true".to_string()
                };
                self.write_indent();
                writeln!(self.out, "while ({cond_c}) {{").unwrap();
                self.indent += 1;
                self.push_scope();
                self.loop_arc_markers.push(self.owned_scopes.len() - 1);
                self.loop_continue_labels.push(Some(cont_label.clone()));
                let body_returns = self.emit_block_stmts(body)?;
                if !body_returns {
                    self.emit_top_scope_releases();
                }
                self.loop_continue_labels.pop();
                self.loop_arc_markers.pop();
                self.pop_scope();
                self.write_indent();
                writeln!(self.out, "{cont_label}: ;").unwrap();
                if let Some(upd_stmt) = update {
                    self.emit_stmt(upd_stmt)?;
                }
                self.indent -= 1;
                self.write_indent();
                writeln!(self.out, "}}").unwrap();
                self.emit_top_scope_releases();
                self.pop_scope();
                self.indent -= 1;
                self.write_indent();
                writeln!(self.out, "}}").unwrap();
                Ok(false)
            }
            Stmt::Break { .. } => {
                self.emit_loop_releases();
                self.write_indent();
                writeln!(self.out, "break;").unwrap();
                Ok(false)
            }
            Stmt::Continue { .. } => {
                self.emit_loop_releases();
                self.write_indent();
                if let Some(Some(label)) = self.loop_continue_labels.last() {
                    writeln!(self.out, "goto {label};").unwrap();
                } else {
                    writeln!(self.out, "continue;").unwrap();
                }
                Ok(false)
            }
            Stmt::Expr(expr) => {
                if let ExprKind::Call { callee, args } = &expr.kind
                    && let ExprKind::Member { object, property } = &callee.kind
                    && property == "forEach"
                    && args.len() == 1
                    && let ExprKind::Arrow { param, body } = &args[0].kind
                    && let Type::Array(elem_ty) = self.infer_expr(object)
                {
                    let obj_c = self.emit_expr(object)?;
                    let idx_tmp = self.next_tmp("i");
                    self.write_indent();
                    writeln!(
                        self.out,
                        "for (int64_t {idx_tmp} = 0; {idx_tmp} < {obj_c}.length; {idx_tmp}++) {{"
                    )
                    .unwrap();
                    self.indent += 1;
                    self.push_scope();
                    let decl = format_var_decl(false, &elem_ty, param)?;
                    self.write_indent();
                    writeln!(self.out, "{decl} = {obj_c}.data[{idx_tmp}];").unwrap();
                    self.define(param.clone(), (*elem_ty).clone());
                    if let ExprKind::Call { callee: bc, args: ba } = &body.kind
                        && let ExprKind::Ident(bn) = &bc.kind
                        && bn == "println"
                        && ba.len() == 1
                    {
                        self.emit_println(&ba[0])?;
                    } else {
                        let bc = self.emit_expr(body)?;
                        self.write_indent();
                        writeln!(self.out, "{bc};").unwrap();
                    }
                    self.pop_scope();
                    self.indent -= 1;
                    self.write_indent();
                    writeln!(self.out, "}}").unwrap();
                    return Ok(false);
                }
                if let ExprKind::Switch { subject, arms } = &expr.kind {
                    self.emit_switch_stmt(subject, arms, SwitchTarget::Discard)?;
                    return Ok(false);
                }
                if let ExprKind::Call { callee, args } = &expr.kind
                    && let ExprKind::Ident(name) = &callee.kind
                    && name == "println"
                {
                    if args.len() != 1 {
                        return Err(CodegenError {
                            message: format!("println expects 1 argument, got {}", args.len()),
                        });
                    }
                    self.emit_println(&args[0])?;
                    return Ok(false);
                }
                let expr_c = self.emit_expr(expr)?;
                self.write_indent();
                writeln!(self.out, "{expr_c};").unwrap();
                Ok(false)
            }
        }
    }

    fn emit_template_with_temps(
        &mut self,
        parts: &[TemplatePart],
    ) -> Result<(String, Vec<String>), CodegenError> {
        let mut fmt_buf = String::new();
        let mut args = Vec::new();
        let mut temps = Vec::new();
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
                            if is_borrowed_expr(inner) || matches!(inner.kind, ExprKind::String(_)) {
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

    fn emit_println(&mut self, arg: &Expr) -> Result<(), CodegenError> {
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
            Type::Bool => {
                writeln!(
                    self.out,
                    "printf(\"%s\\n\", ({arg_c}) ? \"true\" : \"false\");"
                )
                .unwrap()
            }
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

    fn emit_expr_as(&mut self, expr: &Expr, expected: Option<&Type>) -> Result<String, CodegenError> {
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
                                if let Some((_, val_expr)) = entries.iter().find(|(k, _)| k == fname)
                                {
                                    let val_ty = self.infer_expr(val_expr);
                                    let raw_val_c = self.emit_expr_as(val_expr, Some(fty))?;
                                    let val_c = if self.needs_retain_after_emit_as(val_expr, &val_ty, fty) {
                                        self.retain_expr_for_type(fty, &raw_val_c)?
                                    } else {
                                        raw_val_c
                                    };
                                    parts.push(format!(".{fname} = {val_c}"));
                                }
                            }
                            return if parts.is_empty() {
                                Ok(format!("({type_name}){{ .tag = {idx}, .data.v{idx} = {{ ._empty = 0 }} }}"))
                            } else {
                                Ok(format!(
                                    "({type_name}){{ .tag = {idx}, .data.v{idx} = {{ {} }} }}",
                                    parts.join(", ")
                                ))
                            };
                        }
                        let struct_name = type_name;
                        let fields = self.structs.get(struct_name).cloned().ok_or_else(|| CodegenError {
                            message: format!("unknown struct type `{struct_name}`"),
                        })?;
                        let mut parts = Vec::with_capacity(fields.len());
                        for (fname, fty) in &fields {
                            if let Some((_, val_expr)) = entries.iter().find(|(k, _)| k == fname) {
                                let val_ty = self.infer_expr(val_expr);
                                let raw_val_c = self.emit_expr_as(val_expr, Some(fty))?;
                                let val_c = if self.needs_retain_after_emit_as(val_expr, &val_ty, fty) {
                                    self.retain_expr_for_type(fty, &raw_val_c)?
                                } else {
                                    raw_val_c
                                };
                                parts.push(format!(".{fname} = {val_c}"));
                            } else if matches!(fty, Type::Nullable(_)) {
                                let opt_ty = c_type_name(fty)?;
                                parts.push(format!(".{fname} = ({opt_ty}){{ .has_value = false }}"));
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

    fn ensure_iface_vtable(
        &mut self,
        concrete: &str,
        iface_name: &str,
    ) -> Result<(), CodegenError> {
        let key = (concrete.to_string(), iface_name.to_string());
        if !self.iface_vtables_emitted.insert(key) {
            return Ok(());
        }
        let info = self.interfaces.get(iface_name).cloned().ok_or_else(|| CodegenError {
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
            let ret_kw = if m.return_type == Type::Void { "" } else { "return " };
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

    fn emit_expr(&mut self, expr: &Expr) -> Result<String, CodegenError> {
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
                    return Ok(format!(
                        "nami_div_i64({}, {})",
                        self.emit_expr(left)?,
                        self.emit_expr(right)?
                    ));
                }
                if *op == BinaryOp::Mod && lt == Type::Int && rt == Type::Int {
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
                                Type::Int => Ok(format!("nami_format(\"%\" PRId64, {arg_c})")),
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

    fn infer_expr(&self, expr: &Expr) -> Type {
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
            ExprKind::Tuple(elems) => Type::Tuple(elems.iter().map(|e| self.infer_expr(e)).collect()),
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

    fn infer_expr_with_bindings(&self, expr: &Expr, extra: &[(String, Type)]) -> Type {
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

    fn emit_switch_stmt(
        &mut self,
        subject: &Expr,
        arms: &[SwitchArm],
        target: SwitchTarget,
    ) -> Result<(), CodegenError> {
        let subj_ty = self.infer_expr(subject);
        let Type::Named(union_name) = subj_ty else {
            return Err(CodegenError {
                message: format!("switch subject must be a union type, got `{subj_ty}`"),
            });
        };
        let union_info = self.unions.get(&union_name).cloned().ok_or_else(|| CodegenError {
            message: format!("unknown union type `{union_name}`"),
        })?;
        let subj_c = self.emit_expr(subject)?;
        let tmp_subj = self.next_tmp("sw");
        self.write_indent();
        writeln!(self.out, "const {union_name} {tmp_subj} = {subj_c};").unwrap();
        self.write_indent();
        writeln!(self.out, "switch ({tmp_subj}.tag) {{").unwrap();
        self.indent += 1;

        for arm in arms {
            let (idx, variant) = union_info
                .variants
                .iter()
                .enumerate()
                .find(|(_, v)| v.tag_value == arm.tag_value)
                .ok_or_else(|| CodegenError {
                    message: format!("unknown variant in switch on `{union_name}`"),
                })?;

            self.write_indent();
            writeln!(self.out, "case {idx}: {{").unwrap();
            self.indent += 1;
            self.push_scope();
            for b_name in &arm.bindings {
                if let Some((_, fty)) = variant.fields.iter().find(|(n, _)| n == b_name) {
                    let decl = format_var_decl(false, fty, b_name)?;
                    self.write_indent();
                    writeln!(self.out, "{decl} = {tmp_subj}.data.v{idx}.{b_name};").unwrap();
                    self.define(b_name.clone(), fty.clone());
                }
            }
            match &target {
                SwitchTarget::Return => {
                    let ret_ty = self.infer_expr(&arm.body);
                    let val_c = self.emit_expr(&arm.body)?;
                    if ret_ty == Type::String {
                        let tmp = self.next_tmp("swret");
                        let init = if is_borrowed_expr(&arm.body) {
                            format!("nami_str_retain({val_c})")
                        } else {
                            val_c
                        };
                        self.write_indent();
                        writeln!(self.out, "const nami_str_t {tmp} = {init};").unwrap();
                        self.emit_all_releases(None);
                        self.write_indent();
                        writeln!(self.out, "return {tmp};").unwrap();
                    } else {
                        self.emit_all_releases(None);
                        self.write_indent();
                        writeln!(self.out, "return {val_c};").unwrap();
                    }
                }
                SwitchTarget::AssignVar(var_name) => {
                    let arm_ty = self.infer_expr(&arm.body);
                    let raw_c = self.emit_expr(&arm.body)?;
                    let val_c = if arm_ty == Type::String && is_borrowed_expr(&arm.body) {
                        format!("nami_str_retain({raw_c})")
                    } else {
                        raw_c
                    };
                    self.write_indent();
                    writeln!(self.out, "{var_name} = {val_c};").unwrap();
                    self.write_indent();
                    writeln!(self.out, "break;").unwrap();
                }
                SwitchTarget::Discard => {
                    if let ExprKind::Call { callee, args } = &arm.body.kind
                        && let ExprKind::Ident(fn_name) = &callee.kind
                        && fn_name == "println"
                        && args.len() == 1
                    {
                        self.emit_println(&args[0])?;
                    } else {
                        let val_c = self.emit_expr(&arm.body)?;
                        self.write_indent();
                        writeln!(self.out, "{val_c};").unwrap();
                    }
                    self.write_indent();
                    writeln!(self.out, "break;").unwrap();
                }
            }
            self.pop_scope();
            self.indent -= 1;
            self.write_indent();
            writeln!(self.out, "}}").unwrap();
        }

        self.indent -= 1;
        self.write_indent();
        writeln!(self.out, "}}").unwrap();
        Ok(())
    }

    fn write_indent(&mut self) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
        self.owned_scopes.push(Vec::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
        self.owned_scopes.pop();
    }

    fn track_owned_var(&mut self, name: String, ty: Type) {
        if self.type_has_heap(&ty)
            && let Some(scope) = self.owned_scopes.last_mut()
        {
            scope.push((name, ty));
        }
    }

    fn is_owned_var(&self, name: &str) -> bool {
        self.owned_scopes
            .iter()
            .rev()
            .any(|scope| scope.iter().any(|(v, _)| v == name))
    }

    fn emit_top_scope_releases(&mut self) {
        if let Some(vars) = self.owned_scopes.last().cloned() {
            for (v, ty) in vars.iter().rev() {
                if let Ok(Some(stmt)) = self.release_stmt_for_type(ty, v) {
                    self.write_indent();
                    writeln!(self.out, "{stmt}").unwrap();
                }
            }
        }
    }

    fn emit_loop_releases(&mut self) {
        let Some(&marker) = self.loop_arc_markers.last() else {
            return;
        };
        let scopes = self.owned_scopes.clone();
        for scope in scopes[marker..].iter().rev() {
            for (v, ty) in scope.iter().rev() {
                if let Ok(Some(stmt)) = self.release_stmt_for_type(ty, v) {
                    self.write_indent();
                    writeln!(self.out, "{stmt}").unwrap();
                }
            }
        }
    }

    fn emit_all_releases(&mut self, skip_var: Option<&str>) {
        let scopes = self.owned_scopes.clone();
        for scope in scopes.iter().rev() {
            for (v, ty) in scope.iter().rev() {
                if skip_var == Some(v.as_str()) {
                    continue;
                }
                if let Ok(Some(stmt)) = self.release_stmt_for_type(ty, v) {
                    self.write_indent();
                    writeln!(self.out, "{stmt}").unwrap();
                }
            }
        }
    }

    fn define(&mut self, name: String, ty: Type) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name, ty);
        }
    }

    fn lookup(&self, name: &str) -> Option<Type> {
        for scope in self.scopes.iter().rev() {
            if let Some(ty) = scope.get(name) {
                return Some(ty.clone());
            }
        }
        None
    }
}

enum SwitchTarget {
    Return,
    AssignVar(String),
    Discard,
}

fn register_composite_type(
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

fn collect_block_composite_types(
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

fn collect_stmt_composite_types(
    stmt: &Stmt,
    arr_seen: &mut BTreeSet<String>,
    arr_defs: &mut Vec<(String, Type)>,
    map_seen: &mut BTreeSet<String>,
    map_defs: &mut Vec<(String, Type, Type)>,
    opt_structs: &mut BTreeSet<String>,
) -> Result<(), CodegenError> {
    match stmt {
        Stmt::VarDecl { ty: Some(annot), .. } => {
            let resolved = resolve_type(annot);
            register_composite_type(&resolved, arr_seen, arr_defs, map_seen, map_defs, opt_structs)?;
        }
        Stmt::If {
            then_block,
            else_branch,
            ..
        } => {
            collect_block_composite_types(then_block, arr_seen, arr_defs, map_seen, map_defs, opt_structs)?;
            match else_branch {
                Some(ElseBranch::Block(b)) => {
                    collect_block_composite_types(b, arr_seen, arr_defs, map_seen, map_defs, opt_structs)?
                }
                Some(ElseBranch::If(s)) => {
                    collect_stmt_composite_types(s, arr_seen, arr_defs, map_seen, map_defs, opt_structs)?
                }
                None => {}
            }
        }
        Stmt::While { body, .. } | Stmt::ForOf { body, .. } => {
            collect_block_composite_types(body, arr_seen, arr_defs, map_seen, map_defs, opt_structs)?;
        }
        Stmt::ForClassic { init, body, .. } => {
            if let Some(i) = init {
                collect_stmt_composite_types(i, arr_seen, arr_defs, map_seen, map_defs, opt_structs)?;
            }
            collect_block_composite_types(body, arr_seen, arr_defs, map_seen, map_defs, opt_structs)?;
        }
        _ => {}
    }
    Ok(())
}

fn c_type_name(ty: &Type) -> Result<String, CodegenError> {
    match ty {
        Type::Int => Ok("int64_t".to_string()),
        Type::Float => Ok("double".to_string()),
        Type::Bool => Ok("bool".to_string()),
        Type::String => Ok("nami_str_t".to_string()),
        Type::Void => Ok("void".to_string()),
        Type::Error => Ok("nami_error_t".to_string()),
        Type::Named(name) => Ok(name.clone()),
        Type::Array(inner) => Ok(format!("nami_arr_{}_t", c_mangle_part(inner)?)),
        Type::Map(k, v) => Ok(format!(
            "nami_map_{}_{}_t",
            c_mangle_part(k)?,
            c_mangle_part(v)?
        )),
        Type::Weak(inner) => match inner.as_ref() {
            Type::Named(name) => Ok(format!("nami_weak_{name}_t")),
            other => Err(CodegenError {
                message: format!("C codegen does not support weak type `weak {other}?`"),
            }),
        },
        Type::Nullable(inner) => match inner.as_ref() {
            Type::Int => Ok("nami_opt_int_t".to_string()),
            Type::Float => Ok("nami_opt_float_t".to_string()),
            Type::Bool => Ok("nami_opt_bool_t".to_string()),
            Type::String => Ok("nami_opt_string_t".to_string()),
            Type::Error => Ok("nami_opt_error_t".to_string()),
            Type::Named(name) => Ok(format!("nami_opt_{name}_t")),
            Type::Array(_) | Type::Map(_, _) => {
                Ok(format!("nami_opt_{}_t", c_mangle_part(inner)?))
            }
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
        other => Err(CodegenError {
            message: format!("C codegen does not support type `{other}` yet"),
        }),
    }
}

fn c_zero_value(ty: &Type) -> Result<String, CodegenError> {
    match ty {
        Type::Int => Ok("INT64_C(0)".to_string()),
        Type::Float => Ok("0.0".to_string()),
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
        other => Err(CodegenError {
            message: format!("cannot synthesize zero value for `{other}`"),
        }),
    }
}

fn c_mangle_part(ty: &Type) -> Result<String, CodegenError> {
    match ty {
        Type::Int => Ok("int".to_string()),
        Type::Float => Ok("float".to_string()),
        Type::Bool => Ok("bool".to_string()),
        Type::String => Ok("string".to_string()),
        Type::Error => Ok("error".to_string()),
        Type::Named(name) => Ok(name.clone()),
        Type::Weak(inner) => Ok(format!("weak_{}", c_mangle_part(inner)?)),
        Type::Nullable(inner) => Ok(format!("opt_{}", c_mangle_part(inner)?)),
        Type::Array(inner) => Ok(format!("arr_{}", c_mangle_part(inner)?)),
        Type::Map(k, v) => Ok(format!(
            "map_{}_{}",
            c_mangle_part(k)?,
            c_mangle_part(v)?
        )),
        other => Err(CodegenError {
            message: format!("unsupported tuple element type `{other}`"),
        }),
    }
}

fn c_fn_name(name: &str) -> String {
    if matches!(
        name,
        "main"
            | "args"
            | "readFile"
            | "writeFile"
            | "env"
            | "fileExists"
            | "removeFile"
            | "cwd"
            | "parseJSON"
            | "toJSON"
            | "exit"
            | "toInt"
            | "toFloat"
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

fn format_var_decl(mutable: bool, ty: &Type, name: &str) -> Result<String, CodegenError> {
    let base = c_type_name(ty)?;
    if mutable || matches!(ty, Type::Array(_) | Type::Map(_, _)) {
        Ok(format!("{base} {name}"))
    } else {
        Ok(format!("const {base} {name}"))
    }
}

fn is_borrowed_expr(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Ident(_)
        | ExprKind::Member { .. }
        | ExprKind::OptionalMember { .. }
        | ExprKind::Index { .. } => true,
        ExprKind::Call { callee, .. } => {
            if let ExprKind::Member { property, .. } = &callee.kind {
                matches!(property.as_str(), "get" | "at" | "asString" | "first" | "last")
            } else {
                false
            }
        }
        _ => false,
    }
}

fn escape_c_string(s: &str) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;
    use nami_parser::parse;
    use nami_types::check;

    #[test]
    fn emits_c_for_hello_nm() {
        let src = r#"
function add(a: int, b: int): int {
  return a + b
}

function main(): void {
  const sum = add(10, 32)
  println(sum)
}
"#;
        let program = parse(src).unwrap();
        check(&program).unwrap();
        let c = emit_c(&program).unwrap();
        assert!(c.contains("int64_t nami_fn_add(int64_t a, int64_t b);"));
        assert!(c.contains("int main(int _nami_argc, char** _nami_argv) {"));
        assert!(c.contains("const int64_t sum = nami_fn_add(INT64_C(10), INT64_C(32));"));
        assert!(c.contains("printf(\"%\" PRId64 \"\\n\", sum);"));
        assert!(c.contains("return 0;"));
    }

    #[test]
    fn emits_println_for_string_bool_and_float() {
        let src = r#"
function main(): void {
  const msg = "halo\nnami"
  const ok = true
  const pi = 3.14
  println(msg)
  println(ok)
  println(pi)
}
"#;
        let program = parse(src).unwrap();
        check(&program).unwrap();
        let c = emit_c(&program).unwrap();
        assert!(c.contains("const nami_str_t msg = nami_str_lit(\"halo\\nnami\");"));
        assert!(c.contains("printf(\"%s\\n\", (msg).ptr);"));
        assert!(c.contains("printf(\"%s\\n\", (ok) ? \"true\" : \"false\");"));
        assert!(c.contains("printf(\"%g\\n\", pi);"));
    }

    #[test]
    fn emits_nami_format_for_template_strings() {
        let src = r#"
function greeting(name: string): string {
  return `Hello, ${name}!`
}
"#;
        let program = parse(src).unwrap();
        check(&program).unwrap();
        let c = emit_c(&program).unwrap();
        assert!(c.contains("nami_format(\"Hello, %s!\", (name).ptr)"));
    }

    #[test]
    fn emits_go_style_error_handling_and_coalesce() {
        let src = r#"
function parseAge(input: string): [int, Error?] {
  const n = toInt(input)
  if (n == null) {
    return [0, Error("angka tidak valid")]
  }
  return [n, null]
}

function main(): void {
  const [age, err] = parseAge("25")
  if (err != null) {
    println(`Gagal: ${err.message}`)
    return
  }
  println(`Umur: ${age}`)
  const fallback = toInt("abc") ?? 99
  println(fallback)
}
"#;
        let program = parse(src).unwrap();
        check(&program).unwrap();
        let c = emit_c(&program).unwrap();
        assert!(c.contains("typedef struct { int64_t v0; nami_opt_error_t v1; } nami_tuple_int_opt_error_t;"));
        assert!(c.contains("if ((!n.has_value)) {"));
        assert!(c.contains("if ((err.has_value)) {"));
        assert!(c.contains("err.value.message"));
        assert!(c.contains("nami_opt_int_or(toInt(nami_str_lit(\"abc\")), INT64_C(99))"));
    }

    #[test]
    fn emits_conversion_builtins() {
        let src = r#"
function main(): void {
  const i = toInt(3.9)
  const f = toFloat("3.5") ?? 0.0
  const s = toString(i)
  const b = toBool("hi")
  println(`${i} ${f} ${s} ${b}`)
}
"#;
        let program = parse(src).unwrap();
        check(&program).unwrap();
        let c = emit_c(&program).unwrap();
        assert!(c.contains("((int64_t)(3.9))"));
        assert!(c.contains("nami_opt_float_or(toFloat(nami_str_lit(\"3.5\")), 0.0)"));
        assert!(c.contains("nami_format(\"%\" PRId64, i)"));
        assert!(c.contains("((nami_str_lit(\"hi\")).ptr[0] != '\\0')"));
    }

    #[test]
    fn emits_struct_typedef_and_object_literal() {
        let src = r#"
type User = {
  id: int
  name: string
  email?: string
}

function main(): void {
  const u: User = { id: 1, name: "Nami" }
  println(`${u.id}: ${u.name}`)
}
"#;
        let program = parse(src).unwrap();
        check(&program).unwrap();
        let c = emit_c(&program).unwrap();
        assert!(c.contains("struct User_s { int64_t id; nami_str_t name; nami_opt_string_t email; };"));
        assert!(c.contains("(User){ .id = INT64_C(1), .name = nami_str_lit(\"Nami\"), .email = (nami_opt_string_t){ .has_value = false } }"));
    }

    #[test]
    fn emits_extension_methods_value_and_pointer_self() {
        let src = r#"
type User = {
  id!: int
  name: string
}

function User.greeting(self): string {
  return `Hello, ${self.name}`
}

function User.rename(self, next: string): void {
  self.name = next
}

function int.double(self): int {
  return self * 2
}

function main(): void {
  let bob: User = { id: 1, name: "Bob" }
  bob.rename("Robert")
  println(bob.greeting())
  const n = 21
  println(n.double())
}
"#;
        let program = parse(src).unwrap();
        check(&program).unwrap();
        let c = emit_c(&program).unwrap();
        assert!(c.contains("nami_str_t User_greeting(User self)"));
        assert!(c.contains("void User_rename(User* self, nami_str_t next)"));
        assert!(c.contains("nami_str_release(self->name);"));
        assert!(c.contains("self->name = _assign_"));
        assert!(c.contains("User_rename(&bob, nami_str_lit(\"Robert\"));"));
        assert!(c.contains("User_greeting(bob)"));
        assert!(c.contains("int64_t int_double(int64_t self)"));
        assert!(c.contains("int_double(n)"));
    }

    #[test]
    fn emits_discriminated_union_and_switch_c() {
        let src = r#"
type ApiResult =
  | { ok: true, value: string }
  | { ok: false, error: string }

function handle(res: ApiResult): string {
  return switch (res) {
    case { ok: true, value } => `OK: ${value}`,
    case { ok: false, error } => `Error: ${error}`,
  }
}

function main(): void {
  const r: ApiResult = { ok: true, value: "nami" }
  println(handle(r))
}
"#;
        let program = parse(src).unwrap();
        check(&program).unwrap();
        let c = emit_c(&program).unwrap();
        assert!(c.contains("struct ApiResult_s { int tag; union { struct { nami_str_t value; } v0; struct { nami_str_t error; } v1; } data; };"));
        assert!(c.contains("(ApiResult){ .tag = 0, .data.v0 = { .value = nami_str_lit(\"nami\") } }"));
        assert!(c.contains("switch (_sw_0.tag) {"));
    }

    fn run_with_arc_debug(test_name: &str, src: &str) -> (String, String, bool) {
        use std::process::Command;
        let program = parse(src).unwrap();
        check(&program).unwrap();
        let c = emit_c(&program).unwrap();

        let tmp_dir = std::env::temp_dir();
        let stamp = std::process::id();
        let c_path = tmp_dir.join(format!("nami_{test_name}_{stamp}.c"));
        let bin_path = tmp_dir.join(format!("nami_{test_name}_{stamp}"));
        std::fs::write(&c_path, &c).unwrap();

        let status = Command::new("cc")
            .args(["-O2", "-std=c11", "-DNAMI_ARC_DEBUG", "-o"])
            .arg(&bin_path)
            .arg(&c_path)
            .status()
            .expect("cc should compile generated C");
        assert!(status.success(), "cc failed for {test_name}");

        let output = Command::new(&bin_path).output().expect("run binary");
        let _ = std::fs::remove_file(&c_path);
        let _ = std::fs::remove_file(&bin_path);

        (
            String::from_utf8_lossy(&output.stdout).trim().to_string(),
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
            output.status.success(),
        )
    }

    #[test]
    fn arc_strings_have_zero_leaks_under_debug_counter() {
        let src = r#"
function makeGreeting(name: string, n: int): string {
  let msg = `Hello, ${name} #${n}`
  msg = `${msg}!`
  return msg
}

function main(): void {
  let last = ""
  for (let i = 0; i < 1000; i = i + 1) {
    const g = makeGreeting("Nami", i)
    const copy = g
    last = copy
  }
  println(last)
}
"#;
        let (stdout, stderr, ok) = run_with_arc_debug("arc_strings", src);
        assert!(ok);
        assert_eq!(stdout, "Hello, Nami #999!");
        assert_eq!(stderr, "ARC_LIVE=0", "memory leak detected: {stderr}");
    }

    #[test]
    fn arc_string_array_join_concat_and_loop_break_continue_have_zero_leaks() {
        let src = r#"
function main(): void {
  let items: string[] = []
  for (let i = 0; i < 20; i = i + 1) {
    const tag = "item-" + toString(i)
    if (i % 2 == 0) {
      continue
    }
    if (i > 9) {
      break
    }
    items.push(tag)
  }
  const joined = items.join(", ")
  println(joined)
  items.clear()
}
"#;
        let (stdout, stderr, ok) = run_with_arc_debug("arc_arrays_loop", src);
        assert!(ok);
        assert_eq!(stdout, "item-1, item-3, item-5, item-7, item-9");
        assert_eq!(stderr, "ARC_LIVE=0", "memory leak detected: {stderr}");
    }

    #[test]
    fn arc_nested_structs_unions_arrays_and_maps_have_zero_leaks() {
        let src = r#"
type Profile = {
  name: string,
  tags: string[],
  scores: Map<string, int>
}

type Event =
  | { kind: "note", text: string, nums: int[] }
  | { kind: "empty" }

function makeProfile(name: string): Profile {
  let tags: string[] = []
  tags.push("lang")
  tags.push("arc")
  let scores: Map<string, int> = {}
  scores.set("safety", 100)
  return { name: name, tags: tags, scores: scores }
}

function main(): void {
  const p = makeProfile("nami")
  let people: Profile[] = []
  people.push(p)
  let groups: Map<string, string[]> = {}
  let g1: string[] = []
  g1.push("a")
  g1.push("b")
  groups.set("core", g1)
  const fetched = groups.get("core")
  if (fetched != null) {
    println(fetched.length)
  }
  for (let i = 0; i < 5; i = i + 1) {
    const ev: Event = { kind: "note", text: "ev-" + toString(i), nums: [1, 2, 3] }
    switch (ev) {
      case { kind: "note", text, nums } => println(text),
      case { kind: "empty" } => println("empty"),
    }
  }
  println(people.length)
}
"#;
        let (stdout, stderr, ok) = run_with_arc_debug("arc_nested_all", src);
        assert!(ok, "stderr: {stderr}");
        assert_eq!(stdout, "2\nev-0\nev-1\nev-2\nev-3\nev-4\n1");
        assert_eq!(stderr, "ARC_LIVE=0", "memory leak detected: {stderr}");
    }

    #[test]
    fn arc_ref_type_cycle_and_weak_expiration_have_zero_leaks() {
        let src = r#"
ref type Node = {
  name: string,
  child?: Node,
  parent?: weak Node
}

function makeTempName(id: int): string {
  return "node-" + toString(id)
}

function main(): void {
  let savedWeak: weak Node? = null
  if (true) {
    let root: Node = { name: makeTempName(1) }
    let leaf: Node = { name: makeTempName(2), parent: root }
    root.child = leaf
    savedWeak = leaf
    println(leaf.parent?.name ?? "gone")
    const up: Node? = leaf.parent
    if (up != null) {
      println(up.name)
    }
    if (savedWeak != null) {
      println(savedWeak.name)
    }
  }
  println(savedWeak?.name ?? "expired")
  if (savedWeak == null) {
    println("weak is dead")
  }
  const deadLoad: Node? = savedWeak
  if (deadLoad == null) {
    println("upgrade returned null")
  }
  let a: Node = { name: "a" }
  let b: Node = { name: "b" }
  a.child = b
  a.child = null
  println(a.name)
}
"#;
        let (stdout, stderr, ok) = run_with_arc_debug("arc_ref_weak", src);
        assert!(ok, "stderr: {stderr}");
        assert_eq!(
            stdout,
            "node-1\nnode-1\nnode-2\nexpired\nweak is dead\nupgrade returned null\na"
        );
        assert_eq!(stderr, "ARC_LIVE=0", "memory leak detected: {stderr}");
    }

    #[test]
    fn json_parse_stringify_and_errors_have_zero_leaks() {
        let src = r#"
function main(): void {
  const [doc, err] = parseJSON("{\"name\":\"Nami\",\"ok\":true,\"pi\":3.5,\"empty\":null,\"tags\":[\"fast\",\"safe\"],\"esc\":\"a\\nb\\t\\\"c\\\"\"}")
  if (err != null) {
    println(err.message)
    exit(1)
  }
  const name = doc.get("name")
  if (name != null) {
    println(name.asString() ?? "none")
  }
  const ok = doc.get("ok")
  if (ok != null) {
    println(ok.asBool() ?? false)
  }
  const pi = doc.get("pi")
  if (pi != null) {
    println(pi.asFloat() ?? 0.0)
  }
  const empty = doc.get("empty")
  if (empty != null) {
    println(empty.isNull())
  }
  const tags = doc.get("tags")
  if (tags != null) {
    println(tags.length)
    const t1 = tags.at(1)
    if (t1 != null) {
      println(t1.asString() ?? "none")
    }
  }
  println(toJSON(doc))

  const [bad, badErr] = parseJSON("{\"broken\": [1, 2, }")
  if (badErr != null) {
    println(badErr.message)
  } else {
    println(toJSON(bad))
  }

  const [trail, trailErr] = parseJSON("123 extra")
  if (trailErr != null) {
    println(trailErr.message)
  } else {
    println(toJSON(trail))
  }
}
"#;
        let (stdout, stderr, ok) = run_with_arc_debug("json_stdlib", src);
        assert!(ok, "stderr: {stderr}");
        let lines: Vec<&str> = stdout.lines().collect();
        assert_eq!(lines[0], "Nami");
        assert_eq!(lines[1], "true");
        assert_eq!(lines[2], "3.5");
        assert_eq!(lines[3], "true");
        assert_eq!(lines[4], "2");
        assert_eq!(lines[5], "safe");
        assert_eq!(
            lines[6],
            "{\"name\":\"Nami\",\"ok\":true,\"pi\":3.5,\"empty\":null,\"tags\":[\"fast\",\"safe\"],\"esc\":\"a\\nb\\t\\\"c\\\"\"}"
        );
        assert_eq!(lines[7], "unexpected character in JSON input");
        assert_eq!(lines[8], "trailing characters after JSON value");
        assert_eq!(stderr, "ARC_LIVE=0", "memory leak detected: {stderr}");
    }

    #[test]
    fn os_helpers_have_zero_leaks() {
        let src = r#"
function main(): void {
  const path = "/tmp/nami_os_helper_test_file.txt"
  const [ok, werr] = writeFile(path, "hi")
  if (werr != null) {
    println(werr.message)
    exit(1)
  }
  println(ok)
  println(fileExists(path))
  const [rok, rerr] = removeFile(path)
  if (rerr != null) {
    println(rerr.message)
    exit(1)
  }
  println(rok)
  println(fileExists(path))
  const missing = env("NAMI_DEFINITELY_UNSET_ENV_VAR_999")
  println(missing ?? "unset")
  const [dir, derr] = cwd()
  if (derr != null) {
    println(derr.message)
    exit(1)
  }
  println(dir.length > 0)
}
"#;
        let (stdout, stderr, ok) = run_with_arc_debug("os_helpers", src);
        assert!(ok, "stderr: {stderr}");
        assert_eq!(stdout, "true\ntrue\ntrue\nfalse\nunset\ntrue");
        assert_eq!(stderr, "ARC_LIVE=0", "memory leak detected: {stderr}");
    }

    #[test]
    fn division_by_zero_panics_cleanly() {
        let src = r#"
function safeDiv(a: int, b: int): int {
  return a / b
}

function main(): void {
  println(safeDiv(10, 0))
}
"#;
        let (_stdout, stderr, ok) = run_with_arc_debug("div_zero", src);
        assert!(!ok, "expected non-zero exit on division by zero");
        assert!(
            stderr.contains("panic: division by zero"),
            "unexpected stderr: {stderr}"
        );
    }

    #[test]
    fn emits_arrays_bounds_check_and_for_loops() {
        let src = r#"
function main(): void {
  const nums: int[] = [10, 20, 30]
  for (const n of nums) {
    println(n)
  }
  for (let i = 0; i < nums.length; i = i + 1) {
    println(nums[i])
  }
}
"#;
        let program = parse(src).unwrap();
        check(&program).unwrap();
        let c = emit_c(&program).unwrap();
        assert!(c.contains("struct nami_arr_int_t_s { int64_t* data; int64_t length; int64_t cap; bool heap; };"));
        assert!(c.contains("nami_arr_int_t_get(nums, i)"));
        assert!(c.contains("for (int64_t _i_0 = 0; _i_0 < nums.length; _i_0++)"));
    }
}
