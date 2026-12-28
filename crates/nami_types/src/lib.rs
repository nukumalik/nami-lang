pub mod check_expr;
mod check_stmt;
pub mod comptime;
mod generics;
mod helpers;
pub mod stdlib;
#[cfg(test)]
mod tests;

pub use generics::monomorphize;
use helpers::*;
pub use helpers::{
    block_always_exits, extract_null_check, infer_mutating_methods, resolve_type,
    stmt_always_exits, type_key,
};

use std::collections::{HashMap, HashSet};
use std::fmt;

use nami_lexer::Span;
use nami_parser::ast::{
    BinaryOp, BindingPattern, Block, ElseBranch, Expr, ExprKind, FunctionDecl, Item, Program, Stmt,
    SwitchPattern, TagValue, TemplatePart, TypeExpr, TypeKind, UnaryOp,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatKind {
    FixedFloat {
        width: Option<usize>,
        precision: usize,
        zero_pad: bool,
    },
    IntDec {
        width: Option<usize>,
        zero_pad: bool,
    },
    IntHex {
        upper: bool,
        width: Option<usize>,
        zero_pad: bool,
    },
    IntOct {
        width: Option<usize>,
        zero_pad: bool,
    },
    IntBin {
        width: Option<usize>,
        zero_pad: bool,
    },
}

/// Parses and validates a template string format specifier (without leading `:`).
/// Rejects whitespace, signs, alignment flags, empty precision, zero width,
/// and widths/precisions above 64.
pub fn parse_format_spec(spec: &str) -> Result<FormatKind, String> {
    if spec.is_empty() {
        return Err("empty format specifier".to_string());
    }
    if spec.chars().any(|c| c.is_whitespace()) {
        return Err(format!(
            "whitespace is not allowed in format specifier `{spec}`"
        ));
    }
    let bytes = spec.as_bytes();
    let ty_ch = *bytes.last().unwrap() as char;
    let body = &spec[..spec.len() - 1];

    if ty_ch == 'f' {
        let mut zero_pad = false;
        let (width_str, prec_str) = if let Some((w, p)) = body.split_once('.') {
            (w, p)
        } else {
            return Err(format!(
                "float format specifier `{spec}` must include precision (e.g. `.2f` or `08.2f`)"
            ));
        };
        if prec_str.is_empty() || !prec_str.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format!(
                "invalid precision in format specifier `{spec}` (expected digits before `f`)"
            ));
        }
        let precision: usize = prec_str
            .parse()
            .map_err(|_| format!("precision out of range in `{spec}`"))?;
        if precision > 64 {
            return Err(format!(
                "precision `{precision}` exceeds maximum of 64 in `{spec}`"
            ));
        }
        let width = if width_str.is_empty() {
            None
        } else {
            if !width_str.bytes().all(|b| b.is_ascii_digit()) {
                return Err(format!("invalid width in format specifier `{spec}`"));
            }
            if width_str.starts_with('0') {
                zero_pad = true;
            }
            let w: usize = width_str
                .parse()
                .map_err(|_| format!("width out of range in `{spec}`"))?;
            if w == 0 || w > 64 {
                return Err(format!("width `{w}` must be between 1 and 64 in `{spec}`"));
            }
            Some(w)
        };
        return Ok(FormatKind::FixedFloat {
            width,
            precision,
            zero_pad,
        });
    }

    if matches!(ty_ch, 'd' | 'x' | 'X' | 'o' | 'b') {
        let (width, zero_pad) = if body.is_empty() {
            (None, false)
        } else {
            if !body.bytes().all(|b| b.is_ascii_digit()) {
                return Err(format!("invalid integer format specifier `{spec}`"));
            }
            let zp = body.starts_with('0');
            let w: usize = body
                .parse()
                .map_err(|_| format!("width out of range in `{spec}`"))?;
            if w == 0 || w > 64 {
                return Err(format!("width `{w}` must be between 1 and 64 in `{spec}`"));
            }
            (Some(w), zp)
        };
        return Ok(match ty_ch {
            'd' => FormatKind::IntDec { width, zero_pad },
            'x' => FormatKind::IntHex {
                upper: false,
                width,
                zero_pad,
            },
            'X' => FormatKind::IntHex {
                upper: true,
                width,
                zero_pad,
            },
            'o' => FormatKind::IntOct { width, zero_pad },
            'b' => FormatKind::IntBin { width, zero_pad },
            _ => unreachable!(),
        });
    }

    Err(format!(
        "unsupported format specifier `{spec}` (supported: `f`, `d`, `x`, `X`, `o`, `b`)"
    ))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Type {
    Int,
    I32,
    U8,
    U32,
    U64,
    Float,
    F32,
    Bool,
    String,
    Void,
    Ptr,
    Error,
    Null,
    Named(String),
    Nullable(Box<Type>),
    Weak(Box<Type>),
    Array(Box<Type>),
    Map(Box<Type>, Box<Type>),
    Promise(Box<Type>),
    Tuple(Vec<Type>),
    Fn(Vec<Type>, Box<Type>),
    /// Used internally for builtins like `println` that accept any single value.
    AnyBuiltin,
    Unknown,
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Type::Int => write!(f, "int"),
            Type::I32 => write!(f, "i32"),
            Type::U8 => write!(f, "u8"),
            Type::U32 => write!(f, "u32"),
            Type::U64 => write!(f, "u64"),
            Type::Float => write!(f, "float"),
            Type::F32 => write!(f, "f32"),
            Type::Bool => write!(f, "bool"),
            Type::String => write!(f, "string"),
            Type::Void => write!(f, "void"),
            Type::Ptr => write!(f, "ptr"),
            Type::Error => write!(f, "Error"),
            Type::Null => write!(f, "null"),
            Type::Named(name) => write!(f, "{name}"),
            Type::Nullable(inner) => write!(f, "{inner}?"),
            Type::Weak(inner) => write!(f, "weak {inner}?"),
            Type::Array(inner) => write!(f, "{inner}[]"),
            Type::Map(k, v) => write!(f, "Map<{k}, {v}>"),
            Type::Promise(inner) => write!(f, "Promise<{inner}>"),
            Type::Tuple(elems) => {
                let parts: Vec<String> = elems.iter().map(ToString::to_string).collect();
                write!(f, "[{}]", parts.join(", "))
            }
            Type::Fn(params, ret) => {
                let parts: Vec<String> = params.iter().map(ToString::to_string).collect();
                write!(f, "({}) => {ret}", parts.join(", "))
            }
            Type::AnyBuiltin => write!(f, "any"),
            Type::Unknown => write!(f, "<unknown>"),
        }
    }
}

impl Type {
    pub fn is_nullable(&self) -> bool {
        matches!(self, Type::Nullable(_) | Type::Weak(_) | Type::Null)
    }

    pub fn unwrap_nullable(&self) -> Type {
        match self {
            Type::Nullable(inner) | Type::Weak(inner) => (**inner).clone(),
            other => other.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeError {
    pub message: String,
    pub span: Span,
    pub item_index: Option<usize>,
}

impl fmt::Display for TypeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Type error at {}:{}: {}",
            self.span.line, self.span.col, self.message
        )
    }
}

impl std::error::Error for TypeError {}

#[derive(Debug, Clone)]
pub struct FnSig {
    pub params: Vec<Type>,
    pub return_type: Type,
}

#[derive(Debug, Clone)]
pub struct StructFieldInfo {
    pub name: String,
    pub ty: Type,
    pub immutable: bool,
}

#[derive(Debug, Clone)]
pub struct MethodSig {
    pub params: Vec<Type>, // excludes receiver `self`
    pub return_type: Type,
    pub is_mutating: bool,
}

#[derive(Debug, Clone)]
struct Binding {
    ty: Type,
    mutable: bool,
    /// If set, this binding came from `[val, err]` destructuring where `err` is `Error?`.
    /// Accessing this binding is forbidden until the named `err` binding is narrowed to `null`.
    guarded_by_err: Option<String>,
    /// Tracks whether a nullable binding is currently narrowed to non-null or null.
    narrowed_non_null: bool,
}

#[derive(Debug, Clone)]
struct Scope {
    bindings: HashMap<String, Binding>,
}

#[derive(Debug, Clone)]
pub struct UnionVariantInfo {
    pub tag_value: TagValue,
    pub fields: Vec<(String, Type)>,
}

#[derive(Debug, Clone)]
pub struct UnionInfo {
    pub tag_field: String,
    pub variants: Vec<UnionVariantInfo>,
}

#[derive(Debug, Clone)]
pub struct InterfaceMethodInfo {
    pub name: String,
    pub params: Vec<Type>, // excludes `self`
    pub return_type: Type,
}

#[derive(Debug, Clone)]
pub struct InterfaceInfo {
    pub fields: Vec<(String, Type)>,
    pub methods: Vec<InterfaceMethodInfo>,
}

pub struct TypeChecker {
    structs: HashMap<String, Vec<StructFieldInfo>>,
    ref_types: HashSet<String>,
    unions: HashMap<String, UnionInfo>,
    interfaces: HashMap<String, InterfaceInfo>,
    functions: HashMap<String, FnSig>,
    imported_std_origins: HashMap<String, String>,
    std_namespaces: HashMap<String, String>,
    methods: HashMap<(String, String), MethodSig>,
    scopes: Vec<Scope>,
    current_return: Type,
    in_async: bool,
    loop_depth: usize,
    view_params: HashSet<String>,
    current_item: Option<usize>,
    pub errors: Vec<TypeError>,
}

#[derive(Debug, Clone)]
pub struct TypedProgram {
    pub structs: HashMap<String, Vec<StructFieldInfo>>,
    pub ref_types: HashSet<String>,
    pub unions: HashMap<String, UnionInfo>,
    pub interfaces: HashMap<String, InterfaceInfo>,
    pub functions: HashMap<String, FnSig>,
    pub methods: HashMap<(String, String), MethodSig>,
    pub mutating_methods: HashSet<(String, String)>,
}

pub fn check_typed(program: &Program) -> Result<TypedProgram, Vec<TypeError>> {
    let mut checker = TypeChecker::new();
    let mutating_methods = infer_mutating_methods(program);
    checker.check_program(program);
    if checker.errors.is_empty() {
        Ok(TypedProgram {
            structs: checker.structs,
            ref_types: checker.ref_types,
            unions: checker.unions,
            interfaces: checker.interfaces,
            functions: checker.functions,
            methods: checker.methods,
            mutating_methods,
        })
    } else {
        Err(checker.errors)
    }
}

pub fn check(program: &Program) -> Result<(), Vec<TypeError>> {
    check_typed(program).map(|_| ())
}

impl Default for TypeChecker {
    fn default() -> Self {
        Self::new()
    }
}

impl TypeChecker {
    pub fn new() -> Self {
        let mut functions = HashMap::new();
        // Only built-in Error constructor stays global; stdlib symbols come from `std/*`.
        functions.insert(
            "Error".to_string(),
            FnSig {
                params: vec![Type::String],
                return_type: Type::Error,
            },
        );

        Self {
            structs: HashMap::new(),
            ref_types: HashSet::new(),
            unions: HashMap::new(),
            interfaces: HashMap::new(),
            functions,
            imported_std_origins: HashMap::new(),
            std_namespaces: HashMap::new(),
            methods: HashMap::new(),
            scopes: Vec::new(),
            current_return: Type::Void,
            in_async: false,
            loop_depth: 0,
            view_params: HashSet::new(),
            current_item: None,
            errors: Vec::new(),
        }
    }

    fn register_std_type(&mut self, td: &stdlib::StdTypeDef) {
        if !self.structs.contains_key(td.name) {
            self.structs.insert(td.name.to_string(), td.fields.clone());
            if td.is_ref {
                self.ref_types.insert(td.name.to_string());
            }
            for (mname, msig) in &td.methods {
                self.methods
                    .insert((td.name.to_string(), (*mname).to_string()), msig.clone());
            }
        }
    }

    fn register_std_import(&mut self, imp: &nami_parser::ast::ImportDecl) {
        let Some(module) = stdlib::resolve_std_module(&imp.path) else {
            self.error(
                format!("unknown standard library module `{}`", imp.path),
                imp.span,
            );
            return;
        };
        if let Some(ref ns) = imp.namespace {
            if let Some(prev_mod) = self.std_namespaces.get(ns)
                && prev_mod != module.path
            {
                self.error(
                    format!(
                        "namespace `{ns}` already imported from `{prev_mod}`, cannot rebind to `{}`",
                        module.path
                    ),
                    imp.span,
                );
                return;
            }
            self.std_namespaces
                .insert(ns.clone(), module.path.to_string());
            for td in &module.types {
                self.register_std_type(td);
            }
            return;
        }
        for name in &imp.names {
            if let Some((_, sig)) = module.functions.iter().find(|(n, _)| *n == name.as_str()) {
                if let Some(prev_mod) = self.imported_std_origins.get(name) {
                    if prev_mod == module.path {
                        continue;
                    }
                    self.error(
                        format!(
                            "symbol `{name}` imported from both `{prev_mod}` and `{}`",
                            module.path
                        ),
                        imp.span,
                    );
                    continue;
                }
                if self.functions.contains_key(name) {
                    self.error(format!("duplicate function declaration `{name}`"), imp.span);
                    continue;
                }
                self.functions.insert(name.clone(), sig.clone());
                self.imported_std_origins
                    .insert(name.clone(), module.path.to_string());
                // Ensure supporting std types are available when functions referencing them are imported
                if matches!(name.as_str(), "parse" | "stringify") && module.path == "std/json" {
                    self.register_std_type(&stdlib::json_value_type_def());
                } else if matches!(
                    name.as_str(),
                    "serve"
                        | "serveOn"
                        | "serveWithOptions"
                        | "text"
                        | "json"
                        | "html"
                        | "bytes"
                        | "redirect"
                        | "status"
                ) && module.path == "std/http"
                {
                    self.register_std_type(&stdlib::http_header_type_def());
                    self.register_std_type(&stdlib::http_request_type_def());
                    self.register_std_type(&stdlib::http_response_type_def());
                    self.register_std_type(&stdlib::http_serve_options_type_def());
                } else if name == "request" && module.path == "std/http" {
                    self.register_std_type(&stdlib::http_client_request_type_def());
                    self.register_std_type(&stdlib::http_client_response_type_def());
                } else if name == "formatCookie" && module.path == "std/http" {
                    self.register_std_type(&stdlib::http_cookie_options_type_def());
                } else if name == "parseMultipart" && module.path == "std/http" {
                    self.register_std_type(&stdlib::http_form_part_type_def());
                }
            } else if let Some(td) = module.types.iter().find(|t| {
                t.name == name.as_str()
                    || t.name == stdlib::canonical_std_type_name(module.path, name)
            }) {
                let canon_name = td.name.to_string();
                if let Some(prev_mod) = self.imported_std_origins.get(&canon_name) {
                    if prev_mod == module.path {
                        continue;
                    }
                    self.error(
                        format!(
                            "type `{name}` imported from both `{prev_mod}` and `{}`",
                            module.path
                        ),
                        imp.span,
                    );
                    continue;
                }
                self.register_std_type(td);
                self.imported_std_origins
                    .insert(canon_name, module.path.to_string());
            } else {
                self.error(
                    format!("module `{}` does not export `{name}`", imp.path),
                    imp.span,
                );
            }
        }
    }

    pub fn check_program(&mut self, program: &Program) {
        let mutating_methods = infer_mutating_methods(program);

        // Pass 1a: register virtual `std/*` imports, struct, interface, and union declarations
        for (idx, item) in program.items.iter().enumerate() {
            self.current_item = Some(idx);
            match item {
                Item::Import(imp) if stdlib::is_std_module(&imp.path) => {
                    self.register_std_import(imp);
                }
                Item::InterfaceDecl(id) => {
                    if self.structs.contains_key(&id.name)
                        || self.unions.contains_key(&id.name)
                        || self.interfaces.contains_key(&id.name)
                    {
                        self.error(format!("duplicate type declaration `{}`", id.name), id.span);
                        continue;
                    }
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
                    self.interfaces
                        .insert(id.name.clone(), InterfaceInfo { fields, methods });
                }
                Item::TypeDecl(td) => {
                    if self.structs.contains_key(&td.name) || self.unions.contains_key(&td.name) {
                        self.error(format!("duplicate type declaration `{}`", td.name), td.span);
                        continue;
                    }
                    let mut fields = Vec::with_capacity(td.fields.len());
                    let mut seen = HashMap::new();
                    for f in &td.fields {
                        if seen.insert(f.name.clone(), ()).is_some() {
                            self.error(
                                format!("duplicate field `{}` in type `{}`", f.name, td.name),
                                f.span,
                            );
                            continue;
                        }
                        let base = resolve_type(&f.ty);
                        let final_ty =
                            if f.optional && !matches!(base, Type::Nullable(_) | Type::Weak(_)) {
                                Type::Nullable(Box::new(base))
                            } else {
                                base
                            };
                        fields.push(StructFieldInfo {
                            name: f.name.clone(),
                            ty: final_ty,
                            immutable: f.immutable,
                        });
                    }
                    if td.is_ref {
                        self.ref_types.insert(td.name.clone());
                    }
                    self.structs.insert(td.name.clone(), fields);
                }
                Item::UnionDecl(ud) => {
                    if self.structs.contains_key(&ud.name) || self.unions.contains_key(&ud.name) {
                        self.error(format!("duplicate type declaration `{}`", ud.name), ud.span);
                        continue;
                    }
                    let Some(first) = ud.variants.first() else {
                        self.error(
                            format!("union `{}` must declare at least one variant", ud.name),
                            ud.span,
                        );
                        continue;
                    };
                    let tag_field = first.tag_field.clone();
                    let mut seen_tags = HashSet::new();
                    let mut variants = Vec::with_capacity(ud.variants.len());
                    for v in &ud.variants {
                        if v.tag_field != tag_field {
                            self.error(
                                format!(
                                    "all variants of union `{}` must share discriminant field `{tag_field}`, found `{}`",
                                    ud.name, v.tag_field
                                ),
                                v.span,
                            );
                            continue;
                        }
                        if !seen_tags.insert(v.tag_value.clone()) {
                            self.error(
                                format!(
                                    "duplicate variant tag `{}` in union `{}`",
                                    format_tag(&v.tag_value),
                                    ud.name
                                ),
                                v.span,
                            );
                            continue;
                        }
                        let fields = v
                            .fields
                            .iter()
                            .map(|(n, ty)| (n.clone(), resolve_type(ty)))
                            .collect();
                        variants.push(UnionVariantInfo {
                            tag_value: v.tag_value.clone(),
                            fields,
                        });
                    }
                    self.unions.insert(
                        ud.name.clone(),
                        UnionInfo {
                            tag_field,
                            variants,
                        },
                    );
                }
                _ => {}
            }
        }

        // Pass 1b: register all top-level functions, extern "C" functions, and extension methods
        for (idx, item) in program.items.iter().enumerate() {
            self.current_item = Some(idx);
            if let Item::ExternBlock(eb) = item {
                for ext in &eb.functions {
                    let params: Vec<Type> =
                        ext.params.iter().map(|p| resolve_type(&p.ty)).collect();
                    for (p, pty) in ext.params.iter().zip(params.iter()) {
                        let valid_param = matches!(
                            pty,
                            Type::Int
                                | Type::I32
                                | Type::U8
                                | Type::U32
                                | Type::U64
                                | Type::Float
                                | Type::F32
                                | Type::Bool
                                | Type::String
                                | Type::Ptr
                        ) || matches!(pty, Type::Nullable(inner) if **inner == Type::Ptr);
                        if !valid_param {
                            self.error(
                                format!(
                                    "extern \"C\" parameter `{}` has unsupported type `{pty}`",
                                    p.name
                                ),
                                p.ty.span,
                            );
                        }
                    }
                    let return_type = ext
                        .return_type
                        .as_ref()
                        .map(resolve_type)
                        .unwrap_or(Type::Void);
                    let valid_ret = matches!(
                        &return_type,
                        Type::Void
                            | Type::Int
                            | Type::I32
                            | Type::U8
                            | Type::Float
                            | Type::F32
                            | Type::Bool
                            | Type::String
                            | Type::Ptr
                    ) || matches!(
                        &return_type,
                        Type::Nullable(inner) if matches!(**inner, Type::Ptr | Type::String)
                    );
                    if !valid_ret {
                        self.error(
                            format!(
                                "extern \"C\" function `{}` has unsupported return type `{return_type}`",
                                ext.name
                            ),
                            ext.return_type
                                .as_ref()
                                .map(|t| t.span)
                                .unwrap_or(ext.span),
                        );
                    }
                    if self.functions.contains_key(&ext.name) {
                        self.error(
                            format!("duplicate function declaration `{}`", ext.name),
                            ext.span,
                        );
                    } else {
                        self.functions.insert(
                            ext.name.clone(),
                            FnSig {
                                params,
                                return_type,
                            },
                        );
                    }
                }
                continue;
            }
            let Item::Function(func) = item else {
                continue;
            };
            let return_type = func
                .return_type
                .as_ref()
                .map(resolve_type)
                .unwrap_or(Type::Void);

            if let Some(recv_expr) = &func.receiver {
                let recv_ty = resolve_type(recv_expr);
                let recv_key = type_key(&recv_ty);
                let params: Vec<Type> = func
                    .params
                    .iter()
                    .skip(1)
                    .map(|p| resolve_type(&p.ty))
                    .collect();
                let key = (recv_key.clone(), func.name.clone());
                if let std::collections::hash_map::Entry::Vacant(e) =
                    self.methods.entry(key.clone())
                {
                    let is_mutating = mutating_methods.contains(&key);
                    e.insert(MethodSig {
                        params,
                        return_type,
                        is_mutating,
                    });
                } else {
                    self.error(
                        format!("duplicate method declaration `{recv_key}.{}`", func.name),
                        func.span,
                    );
                }
            } else {
                let params = func.params.iter().map(|p| resolve_type(&p.ty)).collect();
                if self.functions.contains_key(&func.name) {
                    self.error(
                        format!("duplicate function declaration `{}`", func.name),
                        func.span,
                    );
                } else {
                    self.functions.insert(
                        func.name.clone(),
                        FnSig {
                            params,
                            return_type,
                        },
                    );
                }
            }
        }

        // Pass 1c: validate that every `weak T?` refers to a declared `ref type`
        for (idx, item) in program.items.iter().enumerate() {
            self.current_item = Some(idx);
            match item {
                Item::TypeDecl(td) => {
                    for f in &td.fields {
                        let fty = resolve_type(&f.ty);
                        self.validate_weak_type(&fty, f.ty.span);
                    }
                }
                Item::UnionDecl(ud) => {
                    for v in &ud.variants {
                        for (_, fty_expr) in &v.fields {
                            let fty = resolve_type(fty_expr);
                            self.validate_weak_type(&fty, fty_expr.span);
                        }
                    }
                }
                Item::Function(func) => {
                    for p in &func.params {
                        let pty = resolve_type(&p.ty);
                        self.validate_weak_type(&pty, p.ty.span);
                    }
                    if let Some(rt) = &func.return_type {
                        let rty = resolve_type(rt);
                        self.validate_weak_type(&rty, rt.span);
                    }
                }
                _ => {}
            }
        }

        // Pass 2: type-check function, method, and test bodies
        for (idx, item) in program.items.iter().enumerate() {
            self.current_item = Some(idx);
            match item {
                Item::Function(func) => self.check_function(func),
                Item::TestDecl(td) => {
                    self.current_return = Type::Void;
                    self.push_scope();
                    self.check_block(&td.body);
                    self.pop_scope();
                }
                _ => {}
            }
        }
        self.current_item = None;
    }

    fn check_function(&mut self, func: &FunctionDecl) {
        let (param_types, return_type, is_method) = if let Some(recv_expr) = &func.receiver {
            let recv_ty = resolve_type(recv_expr);
            let recv_key = type_key(&recv_ty);
            let sig = self
                .methods
                .get(&(recv_key, func.name.clone()))
                .cloned()
                .expect("method signature registered in pass 1");
            let mut all_params = Vec::with_capacity(1 + sig.params.len());
            all_params.push(recv_ty);
            all_params.extend(sig.params);
            (all_params, sig.return_type, true)
        } else {
            let sig = self
                .functions
                .get(&func.name)
                .cloned()
                .expect("function signature registered in pass 1");
            (sig.params, sig.return_type, false)
        };

        let effective_return = if func.is_async {
            match return_type {
                Type::Promise(inner) => *inner,
                other => {
                    self.error(
                        format!(
                            "async function `{}` must declare return type `Promise<T>`, found `{other}`",
                            func.name
                        ),
                        func.return_type
                            .as_ref()
                            .map(|t| t.span)
                            .unwrap_or(func.span),
                    );
                    Type::Unknown
                }
            }
        } else {
            return_type
        };

        let prev_in_async = self.in_async;
        let prev_view_params = std::mem::take(&mut self.view_params);
        self.in_async = func.is_async;
        self.current_return = effective_return;
        self.push_scope();

        for (idx, (param, ty)) in func.params.iter().zip(param_types).enumerate() {
            if param.is_view {
                let allowed =
                    ty == Type::String || matches!(&ty, Type::Array(inner) if **inner == Type::U8);
                if !allowed {
                    self.error(
                        format!(
                            "`view` is only supported for `string` and `u8[]` parameters in v1.2, found `{ty}`"
                        ),
                        param.span,
                    );
                }
                self.view_params.insert(param.name.clone());
            }
            // Inside a method, `self` mutability is auto-inferred from the body
            // (field-level `id!` immutability is still strictly enforced!).
            let mutable = is_method && idx == 0 && param.name == "self";
            self.define(
                param.name.clone(),
                Binding {
                    ty,
                    mutable,
                    guarded_by_err: None,
                    narrowed_non_null: false,
                },
            );
        }

        let always_returns = self.check_block(&func.body);
        self.view_params = prev_view_params;
        if self.current_return != Type::Void
            && self.current_return != Type::Unknown
            && !always_returns
        {
            let display_name = if let Some(recv) = &func.receiver {
                format!("{}.{}", type_key(&resolve_type(recv)), func.name)
            } else {
                func.name.clone()
            };
            self.error(
                format!(
                    "function `{display_name}` declares return type `{}` but not all paths return a value",
                    self.current_return
                ),
                func.span,
            );
        }

        self.pop_scope();
        self.in_async = prev_in_async;
    }
}
