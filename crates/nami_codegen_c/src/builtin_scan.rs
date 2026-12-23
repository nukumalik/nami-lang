use std::collections::{HashMap, HashSet};

use nami_parser::ast::{Block, ElseBranch, Expr, ExprKind, Item, Program, Stmt};
use nami_types::stdlib::is_std_module;

#[derive(Default)]
pub struct UsedBuiltins {
    pub read_file: bool,
    pub write_file: bool,
    pub io_extra: bool,
    pub fs_extra: bool,
    pub path: bool,
    pub strings_utf8: bool,
    pub math: bool,
    pub time: bool,
    pub args: bool,
    pub split: bool,
    pub json: bool,
    pub env: bool,
    pub file_exists: bool,
    pub remove_file: bool,
    pub cwd: bool,
    pub http: bool,
    pub http_client_ex: bool,
    pub http_server: bool,
    pub crypto: bool,
    pub regex: bool,
    pub cli: bool,
    pub cli_parse_flags: bool,
    pub uses_async: bool,
    pub fmt_spec: bool,
    /// Maps imported stdlib symbol name -> owning `std/*` module path (excluding locally defined functions).
    pub imported_std: HashMap<String, String>,
}

impl UsedBuiltins {
    pub fn needs_posix(&self) -> bool {
        self.read_file
            || self.cwd
            || self.fs_extra
            || self.time
            || self.http
            || self.http_client_ex
            || self.http_server
            || self.regex
            || self.uses_async
    }

    pub fn is_std_fn(&self, name: &str, module: &str) -> bool {
        self.imported_std.get(name).map(String::as_str) == Some(module)
    }
}

pub fn collect_used_builtins(program: &Program) -> UsedBuiltins {
    let mut used = UsedBuiltins::default();

    // Pass 1: collect locally defined free functions and imported `std/*` symbols (C4).
    let mut local_functions = HashSet::new();
    for item in &program.items {
        if let Item::Function(func) = item
            && func.receiver.is_none()
        {
            local_functions.insert(func.name.clone());
        }
    }
    for item in &program.items {
        if let Item::Import(imp) = item
            && is_std_module(&imp.path)
        {
            for name in &imp.names {
                if !local_functions.contains(name) {
                    used.imported_std.insert(name.clone(), imp.path.clone());
                }
            }
        }
    }

    // Also activate JSON/HTTP supporting types if their type or functions were imported.
    if used.is_std_fn("JsonValue", "std/json")
        || used.is_std_fn("parseJSON", "std/json")
        || used.is_std_fn("toJSON", "std/json")
        || used.is_std_fn("decodeJSON", "std/json")
        || used.is_std_fn("encodeJSON", "std/json")
    {
        used.json = true;
    }

    // Pass 2: scan bodies for actual calls to verified `std/*` symbols and string methods.
    for item in &program.items {
        match item {
            Item::Function(func) => {
                if func.is_async {
                    used.uses_async = true;
                }
                scan_block(&func.body, &mut used);
            }
            Item::TestDecl(td) => scan_block(&td.body, &mut used),
            _ => {}
        }
    }
    used
}

fn scan_block(block: &Block, used: &mut UsedBuiltins) {
    for stmt in &block.stmts {
        scan_stmt(stmt, used);
    }
}

fn scan_stmt(stmt: &Stmt, used: &mut UsedBuiltins) {
    match stmt {
        Stmt::VarDecl { value, .. } => scan_expr(value, used),
        Stmt::Assign { target, value, .. } => {
            scan_expr(target, used);
            scan_expr(value, used);
        }
        Stmt::Return { value, .. } => {
            if let Some(v) = value {
                scan_expr(v, used);
            }
        }
        Stmt::Expr(expr) => scan_expr(expr, used),
        Stmt::If {
            condition,
            then_block,
            else_branch,
            ..
        } => {
            scan_expr(condition, used);
            scan_block(then_block, used);
            match else_branch {
                Some(ElseBranch::Block(b)) => scan_block(b, used),
                Some(ElseBranch::If(s)) => scan_stmt(s, used),
                None => {}
            }
        }
        Stmt::While {
            condition, body, ..
        } => {
            scan_expr(condition, used);
            scan_block(body, used);
        }
        Stmt::ForOf { iterable, body, .. } => {
            scan_expr(iterable, used);
            scan_block(body, used);
        }
        Stmt::ForClassic {
            init,
            condition,
            update,
            body,
            ..
        } => {
            if let Some(i) = init {
                scan_stmt(i, used);
            }
            if let Some(c) = condition {
                scan_expr(c, used);
            }
            if let Some(u) = update {
                scan_stmt(u, used);
            }
            scan_block(body, used);
        }
        Stmt::Break { .. } | Stmt::Continue { .. } => {}
    }
}

fn scan_expr(expr: &Expr, used: &mut UsedBuiltins) {
    match &expr.kind {
        ExprKind::JsonDecode { arg, .. } => {
            used.json = true;
            scan_expr(arg, used);
        }
        ExprKind::Call { callee, args } => {
            match &callee.kind {
                ExprKind::Ident(name) => {
                    if let Some(origin) = used.imported_std.get(name).cloned() {
                        match (origin.as_str(), name.as_str()) {
                            (
                                "std/io",
                                "print" | "eprint" | "eprintln" | "readLine" | "readAllStdin",
                            ) => {
                                used.io_extra = true;
                            }
                            ("std/fs", "readFile") => used.read_file = true,
                            ("std/fs", "writeFile") => used.write_file = true,
                            ("std/fs", "fileExists") => used.file_exists = true,
                            ("std/fs", "removeFile") => used.remove_file = true,
                            (
                                "std/fs",
                                "appendFile" | "mkdir" | "readDir" | "rename" | "isDir" | "isFile",
                            ) => {
                                used.fs_extra = true;
                            }
                            ("std/fs", "readFileAsync") => used.uses_async = true,
                            (
                                "std/path",
                                "join" | "dirname" | "basename" | "extname" | "normalize"
                                | "isAbsolute",
                            ) => {
                                used.path = true;
                            }
                            ("std/os", "args") => used.args = true,
                            ("std/os", "env") => used.env = true,
                            ("std/os", "cwd") => used.cwd = true,
                            ("std/strings", "fromCodePoint") => used.strings_utf8 = true,
                            ("std/math", _) => used.math = true,
                            ("std/time", "sleepAsync") => used.uses_async = true,
                            (
                                "std/time",
                                "nowMs" | "nowSec" | "monotonicMs" | "sleepMs" | "formatISO"
                                | "formatTime",
                            ) => {
                                used.time = true;
                            }
                            ("std/json", "parseJSON" | "toJSON" | "decodeJSON" | "encodeJSON") => {
                                used.json = true;
                            }
                            ("std/http", "httpGet" | "httpPost") => used.http = true,
                            ("std/http", "httpRequest") => {
                                used.http = true;
                                used.http_client_ex = true;
                            }
                            (
                                "std/http",
                                "serve" | "serveOn" | "textResponse" | "jsonResponse"
                                | "statusResponse",
                            ) => {
                                used.http_server = true;
                            }
                            (
                                "std/crypto",
                                "sha256" | "hmacSha256" | "hexEncode" | "hexDecode"
                                | "base64Encode" | "base64Decode",
                            ) => {
                                used.crypto = true;
                            }
                            (
                                "std/regex",
                                "regexMatch" | "regexFind" | "regexFindAll" | "regexReplace"
                                | "regexReplaceAll" | "regexSplit",
                            ) => {
                                used.regex = true;
                            }
                            ("std/cli", "parseFlags") => {
                                used.cli = true;
                                used.cli_parse_flags = true;
                            }
                            ("std/cli", "getFlag" | "hasFlag" | "positionalArgs") => {
                                used.cli = true;
                            }
                            _ => {}
                        }
                    }
                }
                ExprKind::Member { property, .. } => match property.as_str() {
                    "split" => used.split = true,
                    "charCount" | "chars" | "codePointAt" | "slice" | "indexOf" => {
                        used.strings_utf8 = true;
                    }
                    _ => {}
                },
                _ => {}
            }
            scan_expr(callee, used);
            for arg in args {
                scan_expr(arg, used);
            }
        }
        ExprKind::Template(parts) => {
            for p in parts {
                if let nami_parser::ast::TemplatePart::Expr { expr: e, format } = p {
                    if format.is_some() {
                        used.fmt_spec = true;
                    }
                    scan_expr(e, used);
                }
            }
        }
        ExprKind::Await { expr: inner } => {
            used.uses_async = true;
            scan_expr(inner, used);
        }
        ExprKind::Unary { expr: inner, .. } | ExprKind::Try { expr: inner } => {
            scan_expr(inner, used);
        }
        ExprKind::Binary { left, right, .. } => {
            scan_expr(left, used);
            scan_expr(right, used);
        }
        ExprKind::Member { object, .. } | ExprKind::OptionalMember { object, .. } => {
            scan_expr(object, used);
        }
        ExprKind::Index { object, index } => {
            scan_expr(object, used);
            scan_expr(index, used);
        }
        ExprKind::Tuple(elems) => {
            for e in elems {
                scan_expr(e, used);
            }
        }
        ExprKind::ObjectLit(entries) => {
            for (_, v) in entries {
                scan_expr(v, used);
            }
        }
        ExprKind::Switch { subject, arms } => {
            scan_expr(subject, used);
            for arm in arms {
                scan_expr(&arm.body, used);
            }
        }
        ExprKind::Arrow { body, .. } => scan_expr(body, used),
        ExprKind::Closure { body, .. } => scan_block(body, used),
        ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Bool(_)
        | ExprKind::String(_)
        | ExprKind::Null
        | ExprKind::Ident(_) => {}
    }
}
