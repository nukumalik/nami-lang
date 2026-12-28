use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs, process};

mod c_import;
mod diagnostics;
mod fmt;
mod lsp;
mod pkg;
mod replay;
mod sha256;

use diagnostics::format_diagnostic;
use nami_codegen_c::{
    collect_link_libs, emit_c, emit_c_tests, program_uses_async, program_uses_crypto,
    program_uses_http,
};
use nami_lexer::Lexer;
use nami_parser::ast::{Item, Program};
use nami_parser::parse;
use nami_types::{check, monomorphize};

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!(
            "Usage: nami <lex|parse|check|emit-c|build|run|test|fmt|init|add|install|lsp|--version> [file.nm|dir] [-o <output>|--release|--strip|--check]"
        );
        process::exit(1);
    }

    let cmd = args[1].as_str();
    if cmd == "--version" || cmd == "-V" || cmd == "version" {
        println!("nami {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if cmd == "replay" {
        if let Err(err) = replay::cmd_replay(&args[2..]) {
            eprintln!("error: {err}");
            process::exit(1);
        }
        return;
    }
    if cmd == "lsp" {
        lsp::run_lsp_server();
        return;
    }
    if cmd == "add" {
        if let Err(err) = pkg::cmd_add(Path::new("."), &args[2..]) {
            eprintln!("error: {err}");
            process::exit(1);
        }
        return;
    }
    if cmd == "install" {
        let dir = if args.len() >= 3 && !args[2].starts_with('-') {
            Path::new(&args[2])
        } else {
            Path::new(".")
        };
        if let Err(err) = pkg::cmd_install(dir) {
            eprintln!("error: {err}");
            process::exit(1);
        }
        return;
    }
    let (explicit_path, rest_args) = if args.len() >= 3 && !args[2].starts_with('-') {
        (Some(PathBuf::from(&args[2])), &args[3..])
    } else {
        (None, &args[2..])
    };
    let path_buf = match explicit_path {
        Some(p) => p,
        None if matches!(cmd, "test" | "fmt" | "init") => PathBuf::from("."),
        None if matches!(cmd, "check" | "emit-c" | "build" | "run") => resolve_default_entry(),
        None => {
            eprintln!("Usage: nami {cmd} <file.nm>");
            process::exit(1);
        }
    };
    let path = path_buf.as_path();

    match cmd {
        "lex" => {
            let src = read_source(path);
            let tokens = Lexer::new(&src).tokenize();
            for tok in tokens {
                println!("{:?}", tok);
            }
        }
        "parse" => {
            let src = read_source(path);
            match parse(&src) {
                Ok(program) => println!("{:#?}", program),
                Err(err) => {
                    eprint!(
                        "{}",
                        format_diagnostic("parse", path, &src, err.span, &err.message)
                    );
                    process::exit(1);
                }
            }
        }
        "check" => {
            let _ = load_and_check(path);
            println!("OK: {} passed type check", path.display());
        }
        "emit-c" => {
            let (c_code, _) = compile_to_c(path);
            print!("{}", c_code);
        }
        "build" => {
            let mut out_path: Option<PathBuf> = None;
            let mut extra_cc_flags: Vec<String> = Vec::new();
            let mut release = false;
            let mut strip = false;
            let mut i = 0;
            while i < rest_args.len() {
                match rest_args[i].as_str() {
                    "-o" if i + 1 < rest_args.len() => {
                        out_path = Some(PathBuf::from(&rest_args[i + 1]));
                        i += 2;
                    }
                    "-I" if i + 1 < rest_args.len() => {
                        extra_cc_flags.push(format!("-I{}", rest_args[i + 1]));
                        i += 2;
                    }
                    "-L" if i + 1 < rest_args.len() => {
                        extra_cc_flags.push(format!("-L{}", rest_args[i + 1]));
                        i += 2;
                    }
                    "--release" => {
                        release = true;
                        i += 1;
                    }
                    "--strip" => {
                        strip = true;
                        i += 1;
                    }
                    _ => i += 1,
                }
            }
            let out_path = out_path.unwrap_or_else(|| {
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("nami_out");
                if cfg!(windows) {
                    PathBuf::from(format!("{stem}.exe"))
                } else {
                    PathBuf::from(stem)
                }
            });
            let (c_code, mut libs, rt_units) = compile_to_c_for_build(path);
            let (mut m_flags, m_libs) = pkg::collect_manifest_cc_flags(path);
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                m_flags.push(format!("-I{}", parent.display()));
            }
            extra_cc_flags.extend(m_flags);
            for l in m_libs {
                if !libs.contains(&l) {
                    libs.push(l);
                }
            }
            let extra_objs = ensure_runtime_cache_archive(&rt_units);
            build_native(
                &c_code,
                &out_path,
                &libs,
                &extra_cc_flags,
                &extra_objs,
                release,
                strip,
            );
            println!("Built native binary: {}", out_path.display());
        }
        "run" => {
            let (c_code, mut libs, rt_units) = compile_to_c_for_build(path);
            let extra_objs = ensure_runtime_cache_archive(&rt_units);
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("nami_out");
            let tmp_bin = reserve_temp_path(
                &format!("nami_run_{stem}"),
                if cfg!(windows) { ".exe" } else { "" },
            );
            let (flag_args, pass_args): (&[String], &[String]) =
                if let Some(pos) = rest_args.iter().position(|a| a == "--") {
                    (&rest_args[..pos], &rest_args[pos + 1..])
                } else {
                    (&[], rest_args)
                };
            let mut extra_cc_flags: Vec<String> = Vec::new();
            let mut release = false;
            let mut strip = false;
            let mut i = 0;
            while i < flag_args.len() {
                match flag_args[i].as_str() {
                    "-I" if i + 1 < flag_args.len() => {
                        extra_cc_flags.push(format!("-I{}", flag_args[i + 1]));
                        i += 2;
                    }
                    "-L" if i + 1 < flag_args.len() => {
                        extra_cc_flags.push(format!("-L{}", flag_args[i + 1]));
                        i += 2;
                    }
                    "--release" => {
                        release = true;
                        i += 1;
                    }
                    "--strip" => {
                        strip = true;
                        i += 1;
                    }
                    _ => i += 1,
                }
            }
            let (mut m_flags, m_libs) = pkg::collect_manifest_cc_flags(path);
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                m_flags.push(format!("-I{}", parent.display()));
            }
            extra_cc_flags.extend(m_flags);
            for l in m_libs {
                if !libs.contains(&l) {
                    libs.push(l);
                }
            }
            build_native(
                &c_code,
                &tmp_bin,
                &libs,
                &extra_cc_flags,
                &extra_objs,
                release,
                strip,
            );
            let status = match Command::new(&tmp_bin).args(pass_args).status() {
                Ok(s) => s,
                Err(err) => {
                    let _ = fs::remove_file(&tmp_bin);
                    eprintln!("Error executing {}: {}", tmp_bin.display(), err);
                    process::exit(1);
                }
            };
            let _ = fs::remove_file(&tmp_bin);
            process::exit(status.code().unwrap_or(1));
        }
        "test" => {
            let mut files = Vec::new();
            if path.is_dir() {
                if let Ok(entries) = fs::read_dir(path) {
                    for entry in entries.flatten() {
                        let p = entry.path();
                        if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("nm") {
                            files.push(p);
                        }
                    }
                }
                files.sort();
            } else {
                files.push(path.to_path_buf());
            }
            let mut ran_any = false;
            let mut any_failed = false;
            for f in &files {
                let program = load_and_check(f);
                let has_tests = program
                    .items
                    .iter()
                    .any(|it| matches!(it, Item::TestDecl(_)));
                if !has_tests {
                    if !path.is_dir() {
                        println!("No `test` blocks found in {}", f.display());
                    }
                    continue;
                }
                ran_any = true;
                println!("=== Testing {} ===", f.display());
                let c_code = match emit_c_tests(&program) {
                    Ok(c) => c,
                    Err(err) => {
                        eprintln!("{}", err);
                        process::exit(1);
                    }
                };
                let stem = f
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("nami_test");
                let mut libs = collect_link_libs(&program);
                if program_uses_async(&program) && cfg!(unix) {
                    libs.push("pthread".to_string());
                }
                if program_uses_http(&program) && cfg!(windows) {
                    libs.push("ws2_32".to_string());
                }
                if program_uses_crypto(&program) && cfg!(windows) {
                    libs.push("bcrypt".to_string());
                }
                let (mut test_flags, test_m_libs) = pkg::collect_manifest_cc_flags(f);
                if let Some(parent) = f.parent()
                    && !parent.as_os_str().is_empty()
                {
                    test_flags.push(format!("-I{}", parent.display()));
                }
                for l in test_m_libs {
                    if !libs.contains(&l) {
                        libs.push(l);
                    }
                }
                let tmp_bin = reserve_temp_path(
                    &format!("nami_test_{stem}"),
                    if cfg!(windows) { ".exe" } else { "" },
                );
                build_native(&c_code, &tmp_bin, &libs, &test_flags, &[], false, false);
                let status = Command::new(&tmp_bin).status();
                let _ = fs::remove_file(&tmp_bin);
                match status {
                    Ok(s) if s.success() => {}
                    _ => any_failed = true,
                }
            }
            if !ran_any && path.is_dir() {
                println!("No `test` blocks found in {}", path.display());
            }
            if any_failed {
                process::exit(1);
            }
        }
        "fmt" => {
            let check_only = rest_args.iter().any(|a| a == "--check");
            let mut files = Vec::new();
            if path.is_dir() {
                collect_nm_files(path, &mut files);
                files.sort();
            } else {
                files.push(path.to_path_buf());
            }
            let mut unformatted = 0usize;
            for f in &files {
                let src = read_source(f);
                let formatted = fmt::format_source(&src);
                if formatted != src {
                    if check_only {
                        eprintln!("Would reformat: {}", f.display());
                        unformatted += 1;
                    } else if let Err(err) = fs::write(f, formatted) {
                        eprintln!("Error writing {}: {}", f.display(), err);
                        process::exit(1);
                    } else {
                        println!("Formatted {}", f.display());
                    }
                }
            }
            if check_only && unformatted > 0 {
                process::exit(1);
            }
        }
        "init" => {
            if let Err(err) = fs::create_dir_all(path) {
                eprintln!("Error creating directory {}: {}", path.display(), err);
                process::exit(1);
            }
            let proj_name = path
                .canonicalize()
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .unwrap_or_else(|| "nami-app".to_string());
            let files: [(&str, String); 4] = [
                ("nami.toml", pkg::default_manifest_toml(&proj_name)),
                (
                    "main.nm",
                    format!(
                        "import {{ println }} from \"std/io\"\n\nfunction greet(name: string): string {{\n  return `Hello, ${{name}}!`\n}}\n\nfunction main(): void {{\n  println(greet(\"{proj_name}\"))\n}}\n\ntest \"greet works\" {{\n  assertEq(greet(\"Nami\"), \"Hello, Nami!\")\n}}\n"
                    ),
                ),
                (".gitignore", "/target\n.nami/\n*.out\n".to_string()),
                (
                    "README.md",
                    format!(
                        "# {proj_name}\n\n```bash\nnami run\nnami test\nnami fmt --check\n```\n"
                    ),
                ),
            ];
            for (name, content) in files {
                let target = path.join(name);
                if target.exists() {
                    println!("Skipped existing {}", target.display());
                    continue;
                }
                if let Err(err) = fs::write(&target, content) {
                    eprintln!("Error writing {}: {}", target.display(), err);
                    process::exit(1);
                }
                println!("Created {}", target.display());
            }
        }
        other => {
            eprintln!(
                "Unknown command `{}`. Expected `lex`, `parse`, `check`, `emit-c`, `build`, `run`, `test`, `fmt`, or `init`.",
                other
            );
            process::exit(1);
        }
    }
}

fn collect_nm_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if p.is_dir() {
            if matches!(name_str.as_ref(), ".git" | "target" | "node_modules") {
                continue;
            }
            collect_nm_files(&p, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some("nm") {
            out.push(p);
        }
    }
}

fn resolve_default_entry() -> PathBuf {
    for candidate in ["main.nm", "src/main.nm"] {
        let p = PathBuf::from(candidate);
        if p.is_file() {
            return p;
        }
    }
    eprintln!(
        "No entry file specified and neither `main.nm` nor `src/main.nm` was found in the current directory."
    );
    process::exit(1);
}

fn read_source(path: &Path) -> String {
    match fs::read_to_string(path) {
        Ok(content) => content,
        Err(err) => {
            eprintln!("Error reading {}: {}", path.display(), err);
            process::exit(1);
        }
    }
}

struct ModuleLoader {
    visiting: HashSet<PathBuf>,
    loaded: HashSet<PathBuf>,
    exports: HashMap<PathBuf, HashMap<String, bool>>, // path -> (symbol_name -> is_exported)
    sources: HashMap<PathBuf, String>,
    merged_items: Vec<Item>,
    item_sources: Vec<PathBuf>,
}

impl ModuleLoader {
    fn new() -> Self {
        Self {
            visiting: HashSet::new(),
            loaded: HashSet::new(),
            exports: HashMap::new(),
            sources: HashMap::new(),
            merged_items: Vec::new(),
            item_sources: Vec::new(),
        }
    }

    fn resolve_module_path(from_file: &Path, spec: &str) -> Result<PathBuf, String> {
        let base_dir = from_file.parent().unwrap_or_else(|| Path::new("."));
        let candidate = if spec.ends_with(".nm") {
            base_dir.join(spec)
        } else {
            base_dir.join(format!("{spec}.nm"))
        };
        if let Ok(resolved) = fs::canonicalize(&candidate) {
            return Ok(resolved);
        }
        if let Some(pkg_entry) = pkg::resolve_installed_package(from_file, spec) {
            return Ok(pkg_entry);
        }
        Err(format!(
            "Module error: cannot resolve `{spec}` from `{}`",
            from_file.display()
        ))
    }

    fn load(&mut self, path: &Path) -> Result<(), String> {
        let canon =
            fs::canonicalize(path).map_err(|e| format!("Error reading {}: {e}", path.display()))?;

        if self.loaded.contains(&canon) {
            return Ok(());
        }
        if !self.visiting.insert(canon.clone()) {
            return Err(format!(
                "Module error: circular import detected involving `{}`",
                canon.display()
            ));
        }

        let src = fs::read_to_string(&canon)
            .map_err(|e| format!("Error reading {}: {e}", canon.display()))?;
        self.sources.insert(canon.clone(), src.clone());
        let program = parse(&src)
            .map_err(|e| format_diagnostic("parse", &canon, &src, e.span, &e.message))?;

        // Collect declarations & export visibility for this module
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

        // Recursively load imports first and validate strict `export` visibility
        for item in &program.items {
            if let Item::Import(imp) = item {
                if nami_types::stdlib::is_std_module(&imp.path) {
                    let Some(std_mod) = nami_types::stdlib::resolve_std_module(&imp.path) else {
                        return Err(format_diagnostic(
                            "module",
                            &canon,
                            &src,
                            imp.span,
                            &format!("unknown standard library module `{}`", imp.path),
                        ));
                    };
                    for name in &imp.names {
                        let exported = std_mod.functions.iter().any(|(n, _)| *n == name.as_str())
                            || std_mod.types.iter().any(|t| t.name == name.as_str());
                        if !exported {
                            return Err(format_diagnostic(
                                "module",
                                &canon,
                                &src,
                                imp.span,
                                &format!("module `{}` does not export `{name}`", imp.path),
                            ));
                        }
                    }
                    continue;
                }
                let target_path = Self::resolve_module_path(&canon, &imp.path)?;
                self.load(&target_path)?;
                let target_decls = self
                    .exports
                    .get(&target_path)
                    .expect("loaded module exports registered");
                for name in &imp.names {
                    match target_decls.get(name) {
                        Some(true) => {}
                        Some(false) => {
                            return Err(format_diagnostic(
                                "module",
                                &canon,
                                &src,
                                imp.span,
                                &format!(
                                    "symbol `{name}` in `{}` is private (add `export` to import it)",
                                    imp.path
                                ),
                            ));
                        }
                        None => {
                            return Err(format_diagnostic(
                                "module",
                                &canon,
                                &src,
                                imp.span,
                                &format!("module `{}` does not export `{name}`", imp.path),
                            ));
                        }
                    }
                }
            }
        }

        // Append virtual `std/*` imports, expanded `import c` blocks, and non-import items in dependency-first order
        for item in program.items {
            match item {
                Item::Import(ref imp) if nami_types::stdlib::is_std_module(&imp.path) => {
                    self.merged_items.push(item);
                    self.item_sources.push(canon.clone());
                }
                Item::Import(_) => {}
                Item::ImportC(ic) => {
                    let mut include_dirs = Vec::new();
                    if let Some(parent) = canon.parent() {
                        include_dirs.push(parent.to_path_buf());
                    }
                    let cc = detect_c_compiler();
                    let cc_ver = cc_version_cached(&cc);
                    let parsed =
                        c_import::import_c_header(&ic.header, &include_dirs, &cc, &cc_ver)?;
                    let ext_block =
                        c_import::header_to_extern_block(&ic.header, ic.link, &parsed, ic.span);
                    self.merged_items.push(Item::ExternBlock(ext_block));
                    self.item_sources.push(canon.clone());
                }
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

fn load_and_check(path: &Path) -> Program {
    let mut loader = ModuleLoader::new();
    if let Err(err) = loader.load(path) {
        eprint!("{}", err);
        if !err.ends_with('\n') {
            eprintln!();
        }
        process::exit(1);
    }
    let raw_program = Program {
        items: loader.merged_items,
    };
    let program = match monomorphize(&raw_program) {
        Ok(p) => p,
        Err(errors) => {
            let entry_canon = fs::canonicalize(path).ok();
            for err in errors {
                let err_canon = err
                    .item_index
                    .and_then(|i| loader.item_sources.get(i))
                    .or(entry_canon.as_ref());
                if let Some(canon) = err_canon
                    && let Some(src) = loader.sources.get(canon)
                {
                    let display_path = if entry_canon.as_ref() == Some(canon) {
                        path
                    } else {
                        canon.as_path()
                    };
                    eprint!(
                        "{}",
                        format_diagnostic("type", display_path, src, err.span, &err.message)
                    );
                } else {
                    eprintln!("{}", err);
                }
            }
            process::exit(1);
        }
    };
    if let Err(errors) = check(&program) {
        let entry_canon = fs::canonicalize(path).ok();
        for err in errors {
            let err_canon = err
                .item_index
                .and_then(|i| loader.item_sources.get(i))
                .or(entry_canon.as_ref());
            if let Some(canon) = err_canon
                && let Some(src) = loader.sources.get(canon)
            {
                let display_path = if entry_canon.as_ref() == Some(canon) {
                    path
                } else {
                    canon.as_path()
                };
                eprint!(
                    "{}",
                    format_diagnostic("type", display_path, src, err.span, &err.message)
                );
            } else {
                eprintln!("{}", err);
            }
        }
        process::exit(1);
    }
    program
}

fn compile_to_c(path: &Path) -> (String, Vec<String>) {
    let program = load_and_check(path);
    let mut libs = collect_link_libs(&program);
    if program_uses_async(&program) && cfg!(unix) {
        libs.push("pthread".to_string());
    }
    if program_uses_http(&program) && cfg!(windows) {
        libs.push("ws2_32".to_string());
    }
    if program_uses_crypto(&program) && cfg!(windows) {
        libs.push("bcrypt".to_string());
    }
    match emit_c(&program) {
        Ok(c) => (c, libs),
        Err(err) => {
            eprintln!("{}", err);
            process::exit(1);
        }
    }
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn reserve_temp_path(prefix: &str, ext: &str) -> PathBuf {
    let dir = env::temp_dir();
    let pid = process::id();
    for _ in 0..32 {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = dir.join(format!("{prefix}_{pid}_{nanos:x}_{seq}{ext}"));
        if OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
            .is_ok()
        {
            return candidate;
        }
    }
    eprintln!(
        "Failed to create exclusive temporary file in {}",
        dir.display()
    );
    process::exit(1);
}

fn is_msvc_compiler(cc: &str) -> bool {
    let base = Path::new(cc)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(cc)
        .to_ascii_lowercase();
    matches!(base.as_str(), "cl" | "cl.exe" | "clang-cl" | "clang-cl.exe")
}

fn detect_c_compiler() -> String {
    if let Ok(cc) = env::var("CC") {
        let trimmed = cc.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if cfg!(windows) {
        for cand in ["gcc", "clang", "cc", "cl"] {
            let probe = if is_msvc_compiler(cand) {
                Command::new(cand).arg("/?").output()
            } else {
                Command::new(cand).arg("--version").output()
            };
            if probe.is_ok() {
                return cand.to_string();
            }
        }
        eprintln!(
            "error: no supported C11 compiler found on Windows. Install MinGW-w64 (`gcc`), Clang, or MSVC Build Tools (`cl.exe`) and ensure it is on PATH (or set CC)."
        );
        process::exit(1);
    }
    "cc".to_string()
}

fn translate_flag_for_msvc(flag: &str) -> String {
    if let Some(rest) = flag.strip_prefix("-I") {
        format!("/I{rest}")
    } else if let Some(rest) = flag.strip_prefix("-D") {
        format!("/D{rest}")
    } else {
        flag.to_string()
    }
}

fn msvc_lib_name(lib: &str) -> String {
    if lib.to_ascii_lowercase().ends_with(".lib") {
        lib.to_string()
    } else {
        format!("{lib}.lib")
    }
}

fn compile_to_c_for_build(path: &Path) -> (String, Vec<String>, nami_codegen_c::RuntimeCacheUnits) {
    let program = load_and_check(path);
    let mut libs = collect_link_libs(&program);
    if program_uses_async(&program) && cfg!(unix) {
        libs.push("pthread".to_string());
    }
    if program_uses_http(&program) && cfg!(windows) {
        libs.push("ws2_32".to_string());
    }
    if program_uses_crypto(&program) && cfg!(windows) {
        libs.push("bcrypt".to_string());
    }
    match nami_codegen_c::emit_c_with_runtime_cache(&program) {
        Ok((c, units)) => (c, libs, units),
        Err(err) => {
            eprintln!("{}", err);
            process::exit(1);
        }
    }
}

fn cc_version_cached(cc: &str) -> String {
    static CC_VERSION: OnceLock<String> = OnceLock::new();
    CC_VERSION
        .get_or_init(|| {
            if is_msvc_compiler(cc) {
                Command::new(cc)
                    .output()
                    .ok()
                    .map(|o| {
                        let s = if o.stderr.is_empty() {
                            String::from_utf8_lossy(&o.stdout)
                        } else {
                            String::from_utf8_lossy(&o.stderr)
                        };
                        s.lines().next().unwrap_or("").trim().to_string()
                    })
                    .unwrap_or_default()
            } else {
                Command::new(cc)
                    .arg("--version")
                    .output()
                    .ok()
                    .map(|o| {
                        let s = String::from_utf8_lossy(&o.stdout);
                        s.lines().next().unwrap_or("").trim().to_string()
                    })
                    .unwrap_or_default()
            }
        })
        .clone()
}

fn ensure_runtime_cache_archive(units: &nami_codegen_c::RuntimeCacheUnits) -> Vec<PathBuf> {
    let mut sources: Vec<(&str, &str)> = Vec::new();
    if let Some(src) = units.json_c.as_deref() {
        sources.push(("json_rt.c", src));
    }
    if let Some(src) = units.regex_c.as_deref() {
        sources.push(("regex_rt.c", src));
    }
    if let Some(src) = units.json_serde_c.as_deref() {
        sources.push(("json_serde_rt.c", src));
    }
    if sources.is_empty() {
        return Vec::new();
    }
    let cache_base = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(env::temp_dir);
    let cache_dir = cache_base.join("nami");
    if fs::create_dir_all(&cache_dir).is_err() {
        return Vec::new();
    }
    let cc = detect_c_compiler();
    let msvc = is_msvc_compiler(&cc);
    let cc_ver = cc_version_cached(&cc);
    let build_flags: &[&str] = if msvc {
        &["/nologo", "/O2", "/std:c11"]
    } else {
        &["-O2", "-std=c11"]
    };
    let obj_ext = if msvc { "obj" } else { "o" };
    let archive_ext = if msvc { "lib" } else { "a" };
    let key_inputs: Vec<(&str, &[u8])> = sources
        .iter()
        .map(|(name, src)| (*name, src.as_bytes()))
        .collect();
    let key = sha256::runtime_cache_key(
        &key_inputs,
        env!("CARGO_PKG_VERSION"),
        &cc,
        &cc_ver,
        env::consts::OS,
        env::consts::ARCH,
        build_flags,
    );
    let short_key = &key[..16];
    let archive_path = cache_dir.join(format!("libnami_rt_{short_key}.{archive_ext}"));
    if archive_path.exists() {
        return vec![archive_path];
    }
    let tid = format!("{:?}", std::thread::current().id())
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>();
    let pid = process::id();
    let mut tmp_objs: Vec<PathBuf> = Vec::with_capacity(sources.len());
    for (unit_name, src) in &sources {
        let stem = unit_name.trim_end_matches(".c");
        let tmp_c = reserve_temp_path(&format!("nami_{stem}"), ".c");
        let tmp_o = cache_dir.join(format!("{stem}.{short_key}.{pid}.{tid}.tmp.{obj_ext}"));
        if fs::write(&tmp_c, src).is_err() {
            let _ = fs::remove_file(&tmp_c);
            for o in tmp_objs {
                let _ = fs::remove_file(o);
            }
            return Vec::new();
        }
        let obj_status = if msvc {
            Command::new(&cc)
                .args(build_flags)
                .arg("/c")
                .arg(format!("/Fo:{}", tmp_o.display()))
                .arg(&tmp_c)
                .status()
        } else {
            Command::new(&cc)
                .args(build_flags)
                .args(["-c", "-o"])
                .arg(&tmp_o)
                .arg(&tmp_c)
                .status()
        };
        let _ = fs::remove_file(&tmp_c);
        if !matches!(obj_status, Ok(s) if s.success()) {
            let _ = fs::remove_file(&tmp_o);
            for o in tmp_objs {
                let _ = fs::remove_file(o);
            }
            return Vec::new();
        }
        tmp_objs.push(tmp_o);
    }

    let tmp_a = cache_dir.join(format!(
        "libnami_rt.{short_key}.{pid}.{tid}.tmp.{archive_ext}"
    ));
    let ar_status = if msvc {
        let lib_tool = env::var("AR")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "lib".to_string());
        Command::new(&lib_tool)
            .arg("/nologo")
            .arg(format!("/OUT:{}", tmp_a.display()))
            .args(&tmp_objs)
            .status()
    } else {
        let ar = env::var("AR")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "ar".to_string());
        Command::new(&ar)
            .args(["rcs"])
            .arg(&tmp_a)
            .args(&tmp_objs)
            .status()
    };
    if matches!(ar_status, Ok(s) if s.success()) {
        for o in &tmp_objs {
            let _ = fs::remove_file(o);
        }
        if fs::rename(&tmp_a, &archive_path).is_err() {
            let _ = fs::remove_file(&tmp_a);
            if archive_path.exists() {
                return vec![archive_path];
            }
            return Vec::new();
        }
        return vec![archive_path];
    }
    // Fallback to direct .o/.obj cache if `ar`/`lib` is unavailable on this host.
    let _ = fs::remove_file(&tmp_a);
    let mut final_objs = Vec::with_capacity(tmp_objs.len());
    for ((unit_name, _), tmp_o) in sources.iter().zip(tmp_objs) {
        let stem = unit_name.trim_end_matches(".c");
        let obj_path = cache_dir.join(format!("{stem}_{short_key}.{obj_ext}"));
        if obj_path.exists() {
            let _ = fs::remove_file(&tmp_o);
            final_objs.push(obj_path);
            continue;
        }
        if fs::rename(&tmp_o, &obj_path).is_err() {
            let _ = fs::remove_file(&tmp_o);
            if obj_path.exists() {
                final_objs.push(obj_path);
                continue;
            }
            return Vec::new();
        }
        final_objs.push(obj_path);
    }
    final_objs
}

fn nami_cache_dir() -> Option<PathBuf> {
    if env::var_os("NAMI_NO_CACHE").is_some_and(|v| v == "1") {
        return None;
    }
    let cache_base = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(env::temp_dir);
    let cache_dir = cache_base.join("nami");
    fs::create_dir_all(&cache_dir).ok()?;
    Some(cache_dir)
}

fn compile_unit_obj_cached(
    c_code: &str,
    cc: &str,
    build_flags: &[&str],
    extra_flags: &[String],
) -> Option<PathBuf> {
    let cache_dir = nami_cache_dir()?.join("obj");
    fs::create_dir_all(&cache_dir).ok()?;
    let cc_ver = cc_version_cached(cc);
    let mut flag_list: Vec<&str> = build_flags.to_vec();
    for f in extra_flags {
        flag_list.push(f.as_str());
    }
    let key = sha256::runtime_cache_key(
        &[("unit.c", c_code.as_bytes())],
        env!("CARGO_PKG_VERSION"),
        cc,
        &cc_ver,
        env::consts::OS,
        env::consts::ARCH,
        &flag_list,
    );
    let short_key = &key[..16];
    let obj_ext = if is_msvc_compiler(cc) { "obj" } else { "o" };
    let obj_path = cache_dir.join(format!("unit_{short_key}.{obj_ext}"));
    if obj_path.exists() {
        return Some(obj_path);
    }
    let tid = format!("{:?}", std::thread::current().id())
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>();
    let pid = process::id();
    let tmp_c = reserve_temp_path("nami_unit", ".c");
    let tmp_o = cache_dir.join(format!("unit.{short_key}.{pid}.{tid}.tmp.{obj_ext}"));
    if fs::write(&tmp_c, c_code.as_bytes()).is_err() {
        let _ = fs::remove_file(&tmp_c);
        return None;
    }
    let mut cmd = Command::new(cc);
    if is_msvc_compiler(cc) {
        cmd.args(build_flags);
        for f in extra_flags {
            cmd.arg(translate_flag_for_msvc(f));
        }
        cmd.arg("/c")
            .arg(format!("/Fo:{}", tmp_o.display()))
            .arg(&tmp_c);
    } else {
        cmd.args(build_flags);
        for f in extra_flags {
            cmd.arg(f);
        }
        cmd.args(["-c", "-o"]).arg(&tmp_o).arg(&tmp_c);
    }
    let status = cmd.status();
    let _ = fs::remove_file(&tmp_c);
    if !matches!(status, Ok(s) if s.success()) {
        let _ = fs::remove_file(&tmp_o);
        return None;
    }
    if fs::rename(&tmp_o, &obj_path).is_err() {
        let _ = fs::remove_file(&tmp_o);
        return obj_path.exists().then_some(obj_path);
    }
    Some(obj_path)
}

fn build_native(
    c_code: &str,
    out_path: &Path,
    link_libs: &[String],
    extra_flags: &[String],
    extra_objs: &[PathBuf],
    release: bool,
    strip: bool,
) {
    let cc = detect_c_compiler();
    let msvc = is_msvc_compiler(&cc);
    let build_flags: &[&str] = if msvc {
        if release {
            &["/nologo", "/O2", "/DNDEBUG", "/std:c11"]
        } else {
            &["/nologo", "/Od", "/Zi", "/std:c11"]
        }
    } else if release {
        &["-O2", "-DNDEBUG", "-std=c11"]
    } else {
        &["-O0", "-g", "-std=c11"]
    };

    let cached_obj = compile_unit_obj_cached(c_code, &cc, build_flags, extra_flags);
    let tmp_c = if cached_obj.is_none() {
        let p = reserve_temp_path("nami_build", ".c");
        match OpenOptions::new().write(true).truncate(true).open(&p) {
            Ok(mut f) => {
                if let Err(err) = f.write_all(c_code.as_bytes()) {
                    let _ = fs::remove_file(&p);
                    eprintln!("Error writing temp C file {}: {}", p.display(), err);
                    process::exit(1);
                }
            }
            Err(err) => {
                let _ = fs::remove_file(&p);
                eprintln!("Error opening temp C file {}: {}", p.display(), err);
                process::exit(1);
            }
        }
        Some(p)
    } else {
        None
    };

    let mut cmd = Command::new(&cc);
    if msvc {
        cmd.arg("/nologo");
        if let Some(ref obj) = cached_obj {
            cmd.arg(obj);
        } else {
            cmd.args(build_flags).arg(tmp_c.as_ref().unwrap());
        }
        for obj in extra_objs {
            cmd.arg(obj);
        }
        for flag in extra_flags {
            cmd.arg(translate_flag_for_msvc(flag));
        }
        cmd.arg(format!("/Fe:{}", out_path.display()));
        if !link_libs.is_empty() {
            cmd.arg("/link");
            for lib in link_libs {
                cmd.arg(msvc_lib_name(lib));
            }
        }
    } else {
        if let Some(ref obj) = cached_obj {
            cmd.arg("-o").arg(out_path).arg(obj);
        } else {
            cmd.args(build_flags)
                .arg("-o")
                .arg(out_path)
                .arg(tmp_c.as_ref().unwrap());
        }
        for obj in extra_objs {
            cmd.arg(obj);
        }
        for flag in extra_flags {
            cmd.arg(flag);
        }
        /* Libraries must follow .c/.o inputs for MinGW ld symbol resolution. */
        for lib in link_libs {
            cmd.arg(format!("-l{lib}"));
        }
        #[cfg(unix)]
        cmd.arg("-lm");
    }
    let status = cmd.status();

    if let Some(p) = tmp_c {
        let _ = fs::remove_file(&p);
    }

    match status {
        Ok(s) if s.success() => {
            if strip {
                match Command::new("strip").arg(out_path).status() {
                    Ok(st) if st.success() => {}
                    Ok(st) => {
                        eprintln!("`strip` exited with status {}", st);
                        process::exit(1);
                    }
                    Err(err) => {
                        eprintln!("Failed to invoke `strip`: {}", err);
                        process::exit(1);
                    }
                }
            }
        }
        Ok(s) => {
            eprintln!("C compiler `{cc}` exited with status {s}");
            if cfg!(windows) && cc.to_ascii_lowercase().contains("clang") && !msvc {
                eprintln!(
                    "hint: if using LLVM Clang on Windows, ensure a MinGW target/toolchain is configured or run inside a Visual Studio Developer Prompt with CC=cl.exe."
                );
            }
            process::exit(1);
        }
        Err(err) => {
            eprintln!("Failed to invoke `{cc}`: {err}");
            process::exit(1);
        }
    }
}
