use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use nami_lexer::Span;
use nami_parser::ast::{Item, Program};
use nami_parser::parse;
use nami_types::{check, monomorphize, resolve_type};

use crate::fmt::format_source;

pub fn run_lsp_server() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = io::BufReader::new(stdin.lock());
    let mut writer = stdout.lock();
    let mut docs: HashMap<String, String> = HashMap::new();
    let mut shutdown_requested = false;

    while let Some(body) = read_message(&mut reader) {
        let Ok(msg) = json_parse(&body) else {
            continue;
        };
        let method = msg.get_str("method").unwrap_or("");
        let id = msg.get("id").cloned();

        match method {
            "initialize" => {
                if let Some(req_id) = id {
                    let resp = format!(
                        r#"{{"jsonrpc":"2.0","id":{},"result":{{"capabilities":{{"textDocumentSync":1,"documentFormattingProvider":true,"hoverProvider":true,"definitionProvider":true,"completionProvider":{{"triggerCharacters":[".","/","\""]}}}},"serverInfo":{{"name":"nami-lsp","version":"{}"}}}}}}"#,
                        id_to_json(&req_id),
                        env!("CARGO_PKG_VERSION")
                    );
                    write_message(&mut writer, &resp);
                }
            }
            "initialized" => {}
            "shutdown" => {
                shutdown_requested = true;
                if let Some(req_id) = id {
                    let resp = format!(
                        r#"{{"jsonrpc":"2.0","id":{},"result":null}}"#,
                        id_to_json(&req_id)
                    );
                    write_message(&mut writer, &resp);
                }
            }
            "exit" => {
                if shutdown_requested {
                    return;
                }
                std::process::exit(1);
            }
            "textDocument/didOpen" => {
                if let Some(td) = msg.get("params").and_then(|p| p.get("textDocument"))
                    && let (Some(uri), Some(text)) = (td.get_str("uri"), td.get_str("text"))
                {
                    docs.insert(uri.to_string(), text.to_string());
                    publish_diagnostics(&mut writer, uri, text, &docs);
                }
            }
            "textDocument/didChange" => {
                if let Some(params) = msg.get("params")
                    && let Some(uri) = params.get("textDocument").and_then(|t| t.get_str("uri"))
                    && let Some(changes) = params.get("contentChanges").and_then(|c| c.as_array())
                    && let Some(last) = changes.last()
                    && let Some(text) = last.get_str("text")
                {
                    docs.insert(uri.to_string(), text.to_string());
                    publish_diagnostics(&mut writer, uri, text, &docs);
                }
            }
            "textDocument/didSave" => {
                if let Some(uri) = msg
                    .get("params")
                    .and_then(|p| p.get("textDocument"))
                    .and_then(|t| t.get_str("uri"))
                    && let Some(text) = docs.get(uri)
                {
                    publish_diagnostics(&mut writer, uri, text, &docs);
                }
            }
            "textDocument/didClose" => {
                if let Some(uri) = msg
                    .get("params")
                    .and_then(|p| p.get("textDocument"))
                    .and_then(|t| t.get_str("uri"))
                {
                    docs.remove(uri);
                    let notif = format!(
                        r#"{{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{{"uri":{},"diagnostics":[]}}}}"#,
                        json_str(uri)
                    );
                    write_message(&mut writer, &notif);
                }
            }
            "textDocument/formatting" => {
                if let Some(req_id) = id {
                    let uri = msg
                        .get("params")
                        .and_then(|p| p.get("textDocument"))
                        .and_then(|t| t.get_str("uri"));
                    let result = if let Some(uri) = uri
                        && let Some(src) = docs.get(uri)
                    {
                        let formatted = format_source(src);
                        if formatted == *src {
                            "[]".to_string()
                        } else {
                            let end_line = src.lines().count();
                            let end_char = src.lines().last().map(|l| l.len()).unwrap_or(0);
                            format!(
                                r#"[{{"range":{{"start":{{"line":0,"character":0}},"end":{{"line":{end_line},"character":{end_char}}}}},"newText":{}}}]"#,
                                json_str(&formatted)
                            )
                        }
                    } else {
                        "[]".to_string()
                    };
                    let resp = format!(
                        r#"{{"jsonrpc":"2.0","id":{},"result":{result}}}"#,
                        id_to_json(&req_id)
                    );
                    write_message(&mut writer, &resp);
                }
            }
            "textDocument/hover" => {
                if let Some(req_id) = id {
                    let hover = (|| {
                        let params = msg.get("params")?;
                        let uri = params.get("textDocument")?.get_str("uri")?;
                        let pos = params.get("position")?;
                        let line = pos.get_num("line")? as usize;
                        let character = pos.get_num("character")? as usize;
                        let src = docs.get(uri)?;
                        let word = word_at_position(src, line, character)?;
                        hover_info_for(src, &word)
                    })();
                    let result = match hover {
                        Some(md) => format!(
                            r#"{{"contents":{{"kind":"markdown","value":{}}}}}"#,
                            json_str(&md)
                        ),
                        None => "null".to_string(),
                    };
                    let resp = format!(
                        r#"{{"jsonrpc":"2.0","id":{},"result":{result}}}"#,
                        id_to_json(&req_id)
                    );
                    write_message(&mut writer, &resp);
                }
            }
            "textDocument/completion" => {
                if let Some(req_id) = id {
                    let items = (|| {
                        let params = msg.get("params")?;
                        let uri = params.get("textDocument")?.get_str("uri")?;
                        let pos = params.get("position")?;
                        let line = pos.get_num("line")? as usize;
                        let character = pos.get_num("character")? as usize;
                        let src = docs.get(uri)?;
                        Some(completion_items_json(src, line, character))
                    })()
                    .unwrap_or_else(|| "[]".to_string());
                    let resp = format!(
                        r#"{{"jsonrpc":"2.0","id":{},"result":{items}}}"#,
                        id_to_json(&req_id)
                    );
                    write_message(&mut writer, &resp);
                }
            }
            "textDocument/definition" => {
                if let Some(req_id) = id {
                    let result = (|| {
                        let params = msg.get("params")?;
                        let uri = params.get("textDocument")?.get_str("uri")?;
                        let pos = params.get("position")?;
                        let line = pos.get_num("line")? as usize;
                        let character = pos.get_num("character")? as usize;
                        let src = docs.get(uri)?;
                        let word = word_at_position(src, line, character)?;
                        let span = definition_span_for(src, &word)?;
                        let dline = span.line.saturating_sub(1);
                        let dcol = span.col.saturating_sub(1);
                        let dlen = if span.end > span.start {
                            span.end - span.start
                        } else {
                            word.len()
                        };
                        Some(format!(
                            r#"{{"uri":{},"range":{{"start":{{"line":{dline},"character":{dcol}}},"end":{{"line":{dline},"character":{}}}}}}}"#,
                            json_str(uri),
                            dcol + dlen
                        ))
                    })()
                    .unwrap_or_else(|| "null".to_string());
                    let resp = format!(
                        r#"{{"jsonrpc":"2.0","id":{},"result":{result}}}"#,
                        id_to_json(&req_id)
                    );
                    write_message(&mut writer, &resp);
                }
            }
            _ => {
                if let Some(req_id) = id {
                    let resp = format!(
                        r#"{{"jsonrpc":"2.0","id":{},"result":null}}"#,
                        id_to_json(&req_id)
                    );
                    write_message(&mut writer, &resp);
                }
            }
        }
    }
}

fn read_message(reader: &mut impl BufRead) -> Option<String> {
    let mut content_len: Option<usize> = None;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).ok()?;
        if n == 0 {
            return None;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some(rest) = trimmed.strip_prefix("Content-Length:") {
            content_len = rest.trim().parse::<usize>().ok();
        }
    }
    let len = content_len?;
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf).ok()?;
    String::from_utf8(buf).ok()
}

fn write_message(writer: &mut impl Write, body: &str) {
    let _ = write!(writer, "Content-Length: {}\r\n\r\n{}", body.len(), body);
    let _ = writer.flush();
}

struct LspModuleLoader<'a> {
    open_docs: HashMap<PathBuf, &'a str>,
    loaded: HashSet<PathBuf>,
    visiting: HashSet<PathBuf>,
    merged_items: Vec<Item>,
    item_sources: Vec<PathBuf>,
    sources: HashMap<PathBuf, String>,
    exports: HashMap<PathBuf, HashMap<String, bool>>,
    root_canon: PathBuf,
    root_diags: Vec<(Span, String)>,
}

impl<'a> LspModuleLoader<'a> {
    fn new(root_canon: PathBuf, docs: &'a HashMap<String, String>) -> Self {
        let mut open_docs = HashMap::new();
        for (u, text) in docs {
            if let Some(p) = uri_to_path(u) {
                let canon = fs::canonicalize(&p).unwrap_or(p);
                open_docs.insert(canon, text.as_str());
            }
        }
        Self {
            open_docs,
            loaded: HashSet::new(),
            visiting: HashSet::new(),
            merged_items: Vec::new(),
            item_sources: Vec::new(),
            sources: HashMap::new(),
            exports: HashMap::new(),
            root_canon,
            root_diags: Vec::new(),
        }
    }

    fn resolve_module_path(from_file: &Path, import_path: &str) -> Option<PathBuf> {
        let base_dir = from_file.parent()?;
        let candidate = base_dir.join(import_path);
        let mut tries = vec![candidate.clone()];
        if candidate.extension().is_none() {
            tries.push(candidate.with_extension("nm"));
        }
        for t in tries {
            if t.is_file() {
                return Some(fs::canonicalize(&t).unwrap_or(t));
            }
        }
        None
    }

    fn read_file(&self, canon: &Path) -> Option<String> {
        if let Some(text) = self.open_docs.get(canon) {
            return Some((*text).to_string());
        }
        fs::read_to_string(canon).ok()
    }

    fn load(&mut self, path: &Path) -> Result<(), String> {
        let canon = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if self.loaded.contains(&canon) {
            return Ok(());
        }
        if !self.visiting.insert(canon.clone()) {
            if canon == self.root_canon {
                self.root_diags.push((
                    Span {
                        start: 0,
                        end: 0,
                        line: 1,
                        col: 1,
                    },
                    format!("circular import detected involving `{}`", canon.display()),
                ));
            }
            return Ok(());
        }
        let Some(src) = self.read_file(&canon) else {
            self.visiting.remove(&canon);
            return Err(format!("could not read module `{}`", canon.display()));
        };
        let is_root = canon == self.root_canon;
        self.sources.insert(canon.clone(), src.clone());

        let program = match parse(&src) {
            Ok(p) => p,
            Err(e) => {
                self.visiting.remove(&canon);
                if is_root {
                    self.root_diags.push((e.span, e.message));
                }
                return Ok(());
            }
        };

        let mut decls = HashMap::new();
        for item in &program.items {
            match item {
                Item::Function(f) if f.receiver.is_none() => {
                    decls.insert(f.name.clone(), f.exported);
                }
                Item::TypeDecl(t) => {
                    decls.insert(t.name.clone(), t.exported);
                }
                Item::UnionDecl(u) => {
                    decls.insert(u.name.clone(), u.exported);
                }
                Item::InterfaceDecl(i) => {
                    decls.insert(i.name.clone(), i.exported);
                }
                _ => {}
            }
        }
        self.exports.insert(canon.clone(), decls);

        for item in &program.items {
            if let Item::Import(imp) = item {
                if nami_types::stdlib::is_std_module(&imp.path) {
                    if let Some(std_mod) = nami_types::stdlib::resolve_std_module(&imp.path) {
                        for name in &imp.names {
                            let exported = std_mod.functions.iter().any(|(n, _)| *n == name.as_str())
                                || std_mod.types.iter().any(|t| t.name == name.as_str());
                            if !exported && is_root {
                                self.root_diags.push((
                                    imp.span,
                                    format!("module `{}` does not export `{name}`", imp.path),
                                ));
                            }
                        }
                    } else if is_root {
                        self.root_diags.push((
                            imp.span,
                            format!("unknown standard library module `{}`", imp.path),
                        ));
                    }
                    continue;
                }
                let Some(target_path) = Self::resolve_module_path(&canon, &imp.path) else {
                    if is_root {
                        self.root_diags.push((
                            imp.span,
                            format!("module `{}` not found", imp.path),
                        ));
                    }
                    continue;
                };
                let _ = self.load(&target_path);
                if is_root
                    && let Some(target_decls) = self.exports.get(&target_path)
                {
                    for name in &imp.names {
                        match target_decls.get(name) {
                            Some(true) => {}
                            Some(false) => {
                                self.root_diags.push((
                                    imp.span,
                                    format!(
                                        "symbol `{name}` in `{}` is private (add `export` to import it)",
                                        imp.path
                                    ),
                                ));
                            }
                            None => {
                                self.root_diags.push((
                                    imp.span,
                                    format!("module `{}` does not export `{name}`", imp.path),
                                ));
                            }
                        }
                    }
                }
            }
        }

        for item in program.items {
            match item {
                Item::Import(ref imp) if nami_types::stdlib::is_std_module(&imp.path) => {
                    self.merged_items.push(item);
                    self.item_sources.push(canon.clone());
                }
                Item::Import(_) => {}
                _ => {
                    self.merged_items.push(item);
                    self.item_sources.push(canon.clone());
                }
            }
        }

        self.visiting.remove(&canon);
        self.loaded.insert(canon);
        Ok(())
    }
}

fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let raw = uri.strip_prefix("file://")?;
    let mut out = Vec::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                out.push((hi * 16 + lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).ok().map(PathBuf::from)
}

fn publish_diagnostics(
    writer: &mut impl Write,
    uri: &str,
    src: &str,
    docs: &HashMap<String, String>,
) {
    let mut diags: Vec<String> = Vec::new();
    if let Some(file_path) = uri_to_path(uri)
        && file_path.exists()
    {
        let root_canon = fs::canonicalize(&file_path).unwrap_or(file_path);
        let mut loader = LspModuleLoader::new(root_canon.clone(), docs);
        let _ = loader.load(&root_canon);
        for (span, msg) in loader.root_diags {
            diags.push(diag_to_json(span, &msg, src));
        }
        let raw_program = Program {
            items: loader.merged_items,
        };
        if !raw_program.items.is_empty() {
            let check_res = if has_generics(&raw_program) {
                monomorphize(&raw_program).and_then(|p| check(&p))
            } else {
                check(&raw_program)
            };
            if let Err(errs) = check_res {
                for err in errs {
                    let belongs_to_root = err
                        .item_index
                        .and_then(|i| loader.item_sources.get(i))
                        .map(|p| p == &root_canon)
                        .unwrap_or(true);
                    if belongs_to_root {
                        diags.push(diag_to_json(err.span, &err.message, src));
                    }
                }
            }
        }
    } else {
        match parse(src) {
            Err(err) => {
                diags.push(diag_to_json(err.span, &err.message, src));
            }
            Ok(program) => {
                let check_res = if has_generics(&program) {
                    monomorphize(&program).and_then(|p| check(&p))
                } else {
                    check(&program)
                };
                if let Err(errs) = check_res {
                    for err in errs {
                        diags.push(diag_to_json(err.span, &err.message, src));
                    }
                }
            }
        }
    }
    let notif = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{{"uri":{},"diagnostics":[{}]}}}}"#,
        json_str(uri),
        diags.join(",")
    );
    write_message(writer, &notif);
}

fn has_generics(program: &Program) -> bool {
    program.items.iter().any(|it| match it {
        Item::Function(f) => !f.type_params.is_empty(),
        Item::TypeDecl(t) => !t.type_params.is_empty(),
        _ => false,
    })
}

fn diag_to_json(span: Span, message: &str, src: &str) -> String {
    let line = span.line.saturating_sub(1);
    let start_col = span.col.saturating_sub(1);
    let line_len = src.lines().nth(line).map(|l| l.len()).unwrap_or(0);
    let span_len = if span.end > span.start {
        span.end - span.start
    } else {
        1
    };
    let end_col = (start_col + span_len).min(line_len.max(start_col + 1));
    format!(
        r#"{{"range":{{"start":{{"line":{line},"character":{start_col}}},"end":{{"line":{line},"character":{end_col}}}}},"severity":1,"source":"nami","message":{}}}"#,
        json_str(message)
    )
}

fn word_at_position(src: &str, line: usize, character: usize) -> Option<String> {
    let line_text = src.lines().nth(line)?;
    let chars: Vec<char> = line_text.chars().collect();
    if chars.is_empty() {
        return None;
    }
    let is_ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut idx = character.min(chars.len().saturating_sub(1));
    if !is_ident(chars[idx]) && idx > 0 && is_ident(chars[idx - 1]) {
        idx -= 1;
    }
    if !is_ident(chars[idx]) {
        return None;
    }
    let mut start = idx;
    while start > 0 && is_ident(chars[start - 1]) {
        start -= 1;
    }
    let mut end = idx + 1;
    while end < chars.len() && is_ident(chars[end]) {
        end += 1;
    }
    Some(chars[start..end].iter().collect())
}

fn hover_info_for(src: &str, word: &str) -> Option<String> {
    let builtin = match word {
        "println" => Some("function println(value): void"),
        "read" => Some("function read(path: string): [string, Error?]"),
        "write" => Some("function write(path: string, content: string): [bool, Error?]"),
        "args" => Some("function args(): string[]"),
        "exit" => Some("function exit(code: int): void"),
        "env" => Some("function env(name: string): string?"),
        "cwd" => Some("function cwd(): [string, Error?]"),
        "exists" => Some("function exists(path: string): bool"),
        "remove" => Some("function remove(path: string): [bool, Error?]"),
        "parse" => Some("function parse(src: string): [JsonValue, Error?]"),
        "stringify" => Some("function stringify(val: JsonValue): string"),
        "get" => Some("function get(url: string): [string, Error?]"),
        "post" => {
            Some("function post(url: string, body: string, contentType: string): [string, Error?]")
        }
        "sleepAsync" => Some("function sleepAsync(ms: int): Promise<void>"),
        "readAsync" => Some("function readAsync(path: string): Promise<[string, Error?]>"),
        "toInt" => Some("function toInt(value): int?"),
        "toI32" => Some("function toI32(value): i32"),
        "toU8" => Some("function toU8(value): u8"),
        "toFloat" => Some("function toFloat(value): float?"),
        "toF32" => Some("function toF32(value): f32"),
        "toString" => Some("function toString(value): string"),
        "toBool" => Some("function toBool(value): bool"),
        "assert" => Some("function assert(cond: bool, msg?: string): void"),
        "assertEq" => Some("function assertEq(actual: T, expected: T): void"),
        "JsonValue" => Some(
            "builtin ref type JsonValue { length: int, isNull(), asBool(), asInt(), asFloat(), asString(), get(key), at(index) }",
        ),
        _ => None,
    };
    if let Some(sig) = builtin {
        return Some(format!("```nami\n{sig}\n```"));
    }

    let program = parse(src).ok()?;
    for item in &program.items {
        match item {
            Item::Function(f) if f.name == word => {
                let params: Vec<String> = f
                    .params
                    .iter()
                    .map(|p| format!("{}: {}", p.name, resolve_type(&p.ty)))
                    .collect();
                let ret = f
                    .return_type
                    .as_ref()
                    .map(resolve_type)
                    .map(|t| t.to_string())
                    .unwrap_or_else(|| "void".to_string());
                let recv = f
                    .receiver
                    .as_ref()
                    .map(|r| format!("{}.", resolve_type(r)))
                    .unwrap_or_default();
                let kw = if f.is_async {
                    "async function"
                } else {
                    "function"
                };
                return Some(format!(
                    "```nami\n{kw} {recv}{}({}): {ret}\n```",
                    f.name,
                    params.join(", ")
                ));
            }
            Item::ExternBlock(eb) => {
                if let Some(ext) = eb.functions.iter().find(|f| f.name == word) {
                    let params: Vec<String> = ext
                        .params
                        .iter()
                        .map(|p| format!("{}: {}", p.name, resolve_type(&p.ty)))
                        .collect();
                    let ret = ext
                        .return_type
                        .as_ref()
                        .map(resolve_type)
                        .map(|t| t.to_string())
                        .unwrap_or_else(|| "void".to_string());
                    return Some(format!(
                        "```nami\nextern \"C\" function {}({}): {ret}\n```",
                        ext.name,
                        params.join(", ")
                    ));
                }
            }
            Item::TypeDecl(t) if t.name == word => {
                let kw = if t.is_ref { "ref type" } else { "type" };
                let fields: Vec<String> = t
                    .fields
                    .iter()
                    .map(|f| format!("  {}: {}", f.name, resolve_type(&f.ty)))
                    .collect();
                return Some(format!(
                    "```nami\n{kw} {} = {{\n{}\n}}\n```",
                    t.name,
                    fields.join(",\n")
                ));
            }
            Item::InterfaceDecl(i) if i.name == word => {
                return Some(format!("```nami\ninterface {}\n```", i.name));
            }
            Item::UnionDecl(u) if u.name == word => {
                return Some(format!(
                    "```nami\ntype {} (discriminated union)\n```",
                    u.name
                ));
            }
            _ => {}
        }
    }
    None
}

fn completion_items_json(src: &str, line: usize, character: usize) -> String {
    let mut items: Vec<String> = Vec::new();
    let push_item = |out: &mut Vec<String>, label: &str, kind: u8, detail: &str| {
        out.push(format!(
            r#"{{"label":{},"kind":{kind},"detail":{}}}"#,
            json_str(label),
            json_str(detail)
        ));
    };

    let line_text = src.lines().nth(line).unwrap_or("");
    let before = line_text
        .chars()
        .take(character)
        .collect::<String>()
        .trim_end()
        .to_string();
    let is_import_std_ctx = before.contains("from \"std")
        || before.contains("from 'std")
        || before.ends_with("\"std/")
        || before.ends_with("'std/");
    if is_import_std_ctx {
        for (mod_name, detail) in [
            (
                "std/io",
                "Standard I/O (print, println, eprintln, readLine)",
            ),
            ("std/fs", "Filesystem (read, write, mkdir, list)"),
            (
                "std/path",
                "Path helpers (join, dirname, basename, extname)",
            ),
            ("std/os", "Environment & process (args, env, exit, cwd)"),
            ("std/strings", "UTF-8 string utilities (codePointAt, chars)"),
            ("std/math", "Math functions (sqrt, pow, sin, cos, abs)"),
            ("std/time", "Time & sleep (now, format, sleepAsync)"),
            ("std/json", "JSON DOM & direct serde (parse, decode)"),
            ("std/http", "HTTP/1.1 server & client (serve, request)"),
            ("std/crypto", "Hashing & random bytes (sha256, randomBytes)"),
            ("std/regex", "Pure C11 Pike VM regex (match, find)"),
            ("std/cli", "CLI argument & flag parsing (parseFlags)"),
        ] {
            push_item(&mut items, mod_name, 9, detail);
        }
        return format!("[{}]", items.join(","));
    }

    let is_member_ctx = before.ends_with('.');

    if is_member_ctx {
        // Common built-in properties & methods
        for (name, detail) in [
            ("length", "int"),
            ("trim", "(): string"),
            ("toUpper", "(): string"),
            ("toLower", "(): string"),
            ("includes", "(sub: string): bool"),
            ("startsWith", "(prefix: string): bool"),
            ("endsWith", "(suffix: string): bool"),
            ("replace", "(from: string, to: string): string"),
            ("split", "(sep: string): string[]"),
            ("push", "(val: T): void"),
            ("pop", "(): T?"),
            ("isEmpty", "(): bool"),
            ("first", "(): T?"),
            ("last", "(): T?"),
            ("contains", "(val: T): bool"),
            ("indexOf", "(val: T): int?"),
            ("clear", "(): void"),
            ("shift", "(): T?"),
            ("unshift", "(val: T): void"),
            ("reverse", "(): void"),
            ("join", "(sep: string): string"),
            ("map", "(x => expr): U[]"),
            ("filter", "(x => cond): T[]"),
            ("find", "(x => cond): T?"),
            ("forEach", "(x => expr): void"),
            ("set", "(key: K, val: V): void"),
            ("get", "(key: K): V?"),
            ("has", "(key: K): bool"),
            ("delete", "(key: K): bool"),
            ("keys", "(): K[]"),
            ("values", "(): V[]"),
            ("isNull", "(): bool"),
            ("asBool", "(): bool?"),
            ("asInt", "(): int?"),
            ("asFloat", "(): float?"),
            ("asString", "(): string?"),
            ("at", "(index: int): JsonValue?"),
        ] {
            push_item(&mut items, name, 2, detail);
        }
        if let Ok(program) = parse(src) {
            for item in &program.items {
                match item {
                    Item::TypeDecl(t) => {
                        for f in &t.fields {
                            push_item(
                                &mut items,
                                &f.name,
                                5,
                                &format!("{}.{}", t.name, resolve_type(&f.ty)),
                            );
                        }
                    }
                    Item::Function(f) if f.receiver.is_some() => {
                        push_item(&mut items, &f.name, 2, "method");
                    }
                    _ => {}
                }
            }
        }
    } else {
        for kw in [
            "const",
            "let",
            "function",
            "async",
            "await",
            "extern",
            "type",
            "ref",
            "weak",
            "interface",
            "if",
            "else",
            "for",
            "while",
            "break",
            "continue",
            "return",
            "switch",
            "case",
            "default",
            "import",
            "export",
            "from",
            "test",
            "true",
            "false",
            "null",
        ] {
            push_item(&mut items, kw, 14, "keyword");
        }
        for ty in [
            "int",
            "i32",
            "u8",
            "float",
            "f32",
            "bool",
            "string",
            "void",
            "ptr",
            "Error",
            "Map",
            "Promise",
            "JsonValue",
        ] {
            push_item(&mut items, ty, 22, "type");
        }
        for (name, detail) in [
            ("println", "(value): void"),
            ("read", "(path: string): [string, Error?]"),
            ("write", "(path: string, content: string): [bool, Error?]"),
            ("args", "(): string[]"),
            ("exit", "(code: int): void"),
            ("env", "(name: string): string?"),
            ("cwd", "(): [string, Error?]"),
            ("exists", "(path: string): bool"),
            ("remove", "(path: string): [bool, Error?]"),
            ("parse", "(src: string): [JsonValue, Error?]"),
            ("stringify", "(val: JsonValue): string"),
            ("get", "(url: string): [string, Error?]"),
            (
                "post",
                "(url: string, body: string, contentType: string): [string, Error?]",
            ),
            ("sleepAsync", "(ms: int): Promise<void>"),
            ("readAsync", "(path: string): Promise<[string, Error?]>"),
            ("toInt", "(value): int?"),
            ("toI32", "(value): i32"),
            ("toU8", "(value): u8"),
            ("toFloat", "(value): float?"),
            ("toF32", "(value): f32"),
            ("toString", "(value): string"),
            ("toBool", "(value): bool"),
            ("assert", "(cond: bool, msg?: string): void"),
            ("assertEq", "(actual: T, expected: T): void"),
        ] {
            push_item(&mut items, name, 3, detail);
        }
        if let Ok(program) = parse(src) {
            for item in &program.items {
                match item {
                    Item::Function(f) if f.receiver.is_none() => {
                        let d = if f.is_async {
                            "async function"
                        } else {
                            "function"
                        };
                        push_item(&mut items, &f.name, 3, d);
                    }
                    Item::ExternBlock(eb) => {
                        for ext in &eb.functions {
                            push_item(&mut items, &ext.name, 3, "extern \"C\" function");
                        }
                    }
                    Item::TypeDecl(t) => {
                        let d = if t.is_ref { "ref type" } else { "type" };
                        push_item(&mut items, &t.name, 22, d);
                    }
                    Item::UnionDecl(u) => {
                        push_item(&mut items, &u.name, 22, "union");
                    }
                    Item::InterfaceDecl(i) => {
                        push_item(&mut items, &i.name, 8, "interface");
                    }
                    _ => {}
                }
            }
        }
    }

    format!("[{}]", items.join(","))
}

fn definition_span_for(src: &str, word: &str) -> Option<Span> {
    let program = parse(src).ok()?;
    for item in &program.items {
        match item {
            Item::Function(f) if f.name == word => return Some(f.span),
            Item::ExternBlock(eb) => {
                if let Some(ext) = eb.functions.iter().find(|f| f.name == word) {
                    return Some(ext.span);
                }
            }
            Item::TypeDecl(t) if t.name == word => return Some(t.span),
            Item::UnionDecl(u) if u.name == word => return Some(u.span),
            Item::InterfaceDecl(i) if i.name == word => return Some(i.span),
            _ => {}
        }
    }
    None
}

fn id_to_json(v: &JVal) -> String {
    match v {
        JVal::Num(n) => n.to_string(),
        JVal::Str(s) => json_str(s),
        _ => "null".to_string(),
    }
}

fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[derive(Debug, Clone)]
enum JVal {
    Null,
    #[allow(dead_code)]
    Bool(bool),
    Num(i64),
    Str(String),
    Arr(Vec<JVal>),
    Obj(HashMap<String, JVal>),
}

impl JVal {
    fn get(&self, key: &str) -> Option<&JVal> {
        match self {
            JVal::Obj(m) => m.get(key),
            _ => None,
        }
    }
    fn get_str(&self, key: &str) -> Option<&str> {
        match self.get(key) {
            Some(JVal::Str(s)) => Some(s.as_str()),
            _ => None,
        }
    }
    fn get_num(&self, key: &str) -> Option<i64> {
        match self.get(key) {
            Some(JVal::Num(n)) => Some(*n),
            _ => None,
        }
    }
    fn as_array(&self) -> Option<&[JVal]> {
        match self {
            JVal::Arr(a) => Some(a.as_slice()),
            _ => None,
        }
    }
}

fn json_parse(input: &str) -> Result<JVal, ()> {
    let mut p = JParser {
        bytes: input.as_bytes(),
        i: 0,
    };
    p.parse_val()
}

struct JParser<'a> {
    bytes: &'a [u8],
    i: usize,
}

impl<'a> JParser<'a> {
    fn ws(&mut self) {
        while self.i < self.bytes.len()
            && matches!(self.bytes[self.i], b' ' | b'\t' | b'\n' | b'\r')
        {
            self.i += 1;
        }
    }

    fn parse_val(&mut self) -> Result<JVal, ()> {
        self.ws();
        let &b = self.bytes.get(self.i).ok_or(())?;
        match b {
            b'"' => self.parse_str().map(JVal::Str),
            b'{' => self.parse_obj(),
            b'[' => self.parse_arr(),
            b't' => {
                if self.bytes[self.i..].starts_with(b"true") {
                    self.i += 4;
                    Ok(JVal::Bool(true))
                } else {
                    Err(())
                }
            }
            b'f' => {
                if self.bytes[self.i..].starts_with(b"false") {
                    self.i += 5;
                    Ok(JVal::Bool(false))
                } else {
                    Err(())
                }
            }
            b'n' => {
                if self.bytes[self.i..].starts_with(b"null") {
                    self.i += 4;
                    Ok(JVal::Null)
                } else {
                    Err(())
                }
            }
            b'-' | b'0'..=b'9' => self.parse_num(),
            _ => Err(()),
        }
    }

    fn parse_str(&mut self) -> Result<String, ()> {
        if self.bytes.get(self.i) != Some(&b'"') {
            return Err(());
        }
        self.i += 1;
        let mut buf: Vec<u8> = Vec::new();
        while self.i < self.bytes.len() {
            let b = self.bytes[self.i];
            self.i += 1;
            if b == b'"' {
                return String::from_utf8(buf).map_err(|_| ());
            }
            if b == b'\\' {
                let esc = *self.bytes.get(self.i).ok_or(())?;
                self.i += 1;
                match esc {
                    b'"' => buf.push(b'"'),
                    b'\\' => buf.push(b'\\'),
                    b'/' => buf.push(b'/'),
                    b'b' => buf.push(0x08),
                    b'f' => buf.push(0x0C),
                    b'n' => buf.push(b'\n'),
                    b'r' => buf.push(b'\r'),
                    b't' => buf.push(b'\t'),
                    b'u' => {
                        if self.i + 4 > self.bytes.len() {
                            return Err(());
                        }
                        let hex =
                            std::str::from_utf8(&self.bytes[self.i..self.i + 4]).map_err(|_| ())?;
                        let cp = u32::from_str_radix(hex, 16).map_err(|_| ())?;
                        self.i += 4;
                        if let Some(ch) = char::from_u32(cp) {
                            let mut tmp = [0u8; 4];
                            buf.extend_from_slice(ch.encode_utf8(&mut tmp).as_bytes());
                        }
                    }
                    _ => return Err(()),
                }
            } else {
                buf.push(b);
            }
        }
        Err(())
    }

    fn parse_num(&mut self) -> Result<JVal, ()> {
        let start = self.i;
        if self.bytes.get(self.i) == Some(&b'-') {
            self.i += 1;
        }
        while self.i < self.bytes.len()
            && matches!(
                self.bytes[self.i],
                b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-'
            )
        {
            self.i += 1;
        }
        let s = std::str::from_utf8(&self.bytes[start..self.i]).map_err(|_| ())?;
        if let Ok(n) = s.parse::<i64>() {
            Ok(JVal::Num(n))
        } else if let Ok(f) = s.parse::<f64>() {
            Ok(JVal::Num(f as i64))
        } else {
            Err(())
        }
    }

    fn parse_arr(&mut self) -> Result<JVal, ()> {
        self.i += 1;
        let mut out = Vec::new();
        self.ws();
        if self.bytes.get(self.i) == Some(&b']') {
            self.i += 1;
            return Ok(JVal::Arr(out));
        }
        loop {
            out.push(self.parse_val()?);
            self.ws();
            match self.bytes.get(self.i) {
                Some(b',') => self.i += 1,
                Some(b']') => {
                    self.i += 1;
                    return Ok(JVal::Arr(out));
                }
                _ => return Err(()),
            }
        }
    }

    fn parse_obj(&mut self) -> Result<JVal, ()> {
        self.i += 1;
        let mut map = HashMap::new();
        self.ws();
        if self.bytes.get(self.i) == Some(&b'}') {
            self.i += 1;
            return Ok(JVal::Obj(map));
        }
        loop {
            self.ws();
            let key = self.parse_str()?;
            self.ws();
            if self.bytes.get(self.i) != Some(&b':') {
                return Err(());
            }
            self.i += 1;
            let val = self.parse_val()?;
            map.insert(key, val);
            self.ws();
            match self.bytes.get(self.i) {
                Some(b',') => self.i += 1,
                Some(b'}') => {
                    self.i += 1;
                    return Ok(JVal::Obj(map));
                }
                _ => return Err(()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_json_rpc_and_computes_hover() {
        let src = "function add(a: int, b: int): int {\n  return a + b\n}\n";
        assert_eq!(word_at_position(src, 0, 10).as_deref(), Some("add"));
        let hover = hover_info_for(src, "add").unwrap();
        assert!(hover.contains("function add(a: int, b: int): int"));
        let builtin = hover_info_for(src, "parse").unwrap();
        assert!(builtin.contains("parse(src: string): [JsonValue, Error?]"));

        let parsed = json_parse(r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#).unwrap();
        assert_eq!(parsed.get_str("method"), Some("initialize"));
        assert_eq!(parsed.get_num("id"), Some(1));
    }

    #[test]
    fn formats_lsp_diagnostic_range() {
        let src = "const x: int = \"hi\"\n";
        let span = Span {
            line: 1,
            col: 16,
            start: 15,
            end: 19,
        };
        let j = diag_to_json(span, "type mismatch", src);
        assert!(j.contains(r#""line":0,"character":15"#));
        assert!(j.contains(r#""message":"type mismatch""#));
    }

    #[test]
    fn computes_completions_and_definitions() {
        let src = "function helper(): int {\n  return 1\n}\nref type Node = { value: int }\nfunction main(): void {\n  const x = helper()\n}\n";
        let top = completion_items_json(src, 5, 2);
        assert!(top.contains(r#""label":"helper""#));
        assert!(top.contains(r#""label":"Node""#));
        assert!(top.contains(r#""label":"parse""#));

        let member = completion_items_json("  foo.", 0, 6);
        assert!(member.contains(r#""label":"push""#));
        assert!(member.contains(r#""label":"asString""#));

        let span = definition_span_for(src, "helper").unwrap();
        assert_eq!(span.line, 1);
        let nspan = definition_span_for(src, "Node").unwrap();
        assert_eq!(nspan.line, 4);

        let v03 = "extern \"C\" {\n  header: \"math.h\"\n  link: \"m\"\n  function sqrt(x: float): float\n}\nasync function runJob(): Promise<void> {\n  await sleepAsync(1)\n}\n";
        let v03_comp = completion_items_json(v03, 6, 2);
        assert!(v03_comp.contains(r#""label":"sqrt""#));
        assert!(v03_comp.contains(r#""label":"sleepAsync""#));
        assert!(v03_comp.contains(r#""label":"get""#));
        assert!(v03_comp.contains(r#""label":"default""#));
        assert!(v03_comp.contains(r#""label":"Promise""#));
        assert!(v03_comp.contains(r#""label":"ptr""#));
        assert!(
            hover_info_for(v03, "sqrt")
                .unwrap()
                .contains("extern \"C\" function sqrt")
        );
        assert!(
            hover_info_for(v03, "runJob")
                .unwrap()
                .contains("async function runJob")
        );
        assert_eq!(definition_span_for(v03, "sqrt").unwrap().line, 4);

        let std_comp = completion_items_json(r#"import { println } from "std/"#, 0, 29);
        assert!(std_comp.contains(r#""label":"std/io""#));
        assert!(std_comp.contains(r#""label":"std/regex""#));
        assert!(std_comp.contains(r#""label":"std/http""#));
    }
}
