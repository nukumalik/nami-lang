use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs, process};

mod diagnostics;
mod fmt;
mod lsp;
mod pkg;

use diagnostics::format_diagnostic;
use nami_codegen_c::{collect_link_libs, emit_c, emit_c_tests, program_uses_async};
use nami_lexer::Lexer;
use nami_parser::ast::{Item, Program};
use nami_parser::parse;
use nami_types::{check, monomorphize};

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!(
            "Usage: nami <lex|parse|check|emit-c|build|run|test|fmt|init|add|install|lsp> [file.nm|dir] [-o <output>|--release|--strip|--check]"
        );
        process::exit(1);
    }

    let cmd = args[1].as_str();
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
                PathBuf::from(stem)
            });
            let (c_code, mut libs, json_c) = compile_to_c_for_build(path);
            let (m_flags, m_libs) = pkg::collect_manifest_cc_flags(path);
            extra_cc_flags.extend(m_flags);
            for l in m_libs {
                if !libs.contains(&l) {
                    libs.push(l);
                }
            }
            let extra_objs = ensure_json_cache_obj(json_c.as_deref());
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
            let (c_code, mut libs, json_c) = compile_to_c_for_build(path);
            let extra_objs = ensure_json_cache_obj(json_c.as_deref());
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("nami_out");
            let tmp_bin = reserve_temp_path(&format!("nami_run_{stem}"), "");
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
            let (m_flags, m_libs) = pkg::collect_manifest_cc_flags(path);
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
                let tmp_bin = reserve_temp_path(&format!("nami_test_{stem}"), "");
                build_native(&c_code, &tmp_bin, &libs, &[], &[], false, false);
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
                (
                    "nami.toml",
                    pkg::default_manifest_toml(&proj_name),
                ),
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

        // Append virtual `std/*` imports and non-import items in dependency-first order
        for item in program.items {
            match &item {
                Item::Import(imp) if nami_types::stdlib::is_std_module(&imp.path) => {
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

fn compile_to_c_for_build(path: &Path) -> (String, Vec<String>, Option<String>) {
    let program = load_and_check(path);
    let mut libs = collect_link_libs(&program);
    if program_uses_async(&program) && cfg!(unix) {
        libs.push("pthread".to_string());
    }
    match nami_codegen_c::emit_c_with_json_cache(&program) {
        Ok((c, json_c)) => (c, libs, json_c),
        Err(err) => {
            eprintln!("{}", err);
            process::exit(1);
        }
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn ensure_json_cache_obj(json_c: Option<&str>) -> Vec<PathBuf> {
    let Some(src) = json_c else {
        return Vec::new();
    };
    let cache_base = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(env::temp_dir);
    let cache_dir = cache_base.join("nami");
    if fs::create_dir_all(&cache_dir).is_err() {
        return Vec::new();
    }
    let hash = fnv1a_64(src.as_bytes());
    let obj_path = cache_dir.join(format!("json_rt_{hash:016x}.o"));
    if obj_path.exists() {
        return vec![obj_path];
    }
    let tmp_c = reserve_temp_path("nami_json_rt", ".c");
    let tmp_o = cache_dir.join(format!("json_rt_{hash:016x}.{}.tmp.o", process::id()));
    if fs::write(&tmp_c, src).is_err() {
        let _ = fs::remove_file(&tmp_c);
        return Vec::new();
    }
    let status = Command::new("cc")
        .args(["-O2", "-std=c11", "-c", "-o"])
        .arg(&tmp_o)
        .arg(&tmp_c)
        .status();
    let _ = fs::remove_file(&tmp_c);
    match status {
        Ok(s) if s.success() => {
            if fs::rename(&tmp_o, &obj_path).is_err() {
                let _ = fs::remove_file(&tmp_o);
                if !obj_path.exists() {
                    return Vec::new();
                }
            }
            vec![obj_path]
        }
        _ => {
            let _ = fs::remove_file(&tmp_o);
            Vec::new()
        }
    }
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
    let tmp_c = reserve_temp_path("nami_build", ".c");
    match OpenOptions::new().write(true).truncate(true).open(&tmp_c) {
        Ok(mut f) => {
            if let Err(err) = f.write_all(c_code.as_bytes()) {
                let _ = fs::remove_file(&tmp_c);
                eprintln!("Error writing temp C file {}: {}", tmp_c.display(), err);
                process::exit(1);
            }
        }
        Err(err) => {
            let _ = fs::remove_file(&tmp_c);
            eprintln!("Error opening temp C file {}: {}", tmp_c.display(), err);
            process::exit(1);
        }
    }

    let mut cmd = Command::new("cc");
    if release {
        cmd.args(["-O2", "-DNDEBUG", "-std=c11", "-o"]);
    } else {
        cmd.args(["-O0", "-g", "-std=c11", "-o"]);
    }
    cmd.arg(out_path).arg(&tmp_c);
    for obj in extra_objs {
        cmd.arg(obj);
    }
    for flag in extra_flags {
        cmd.arg(flag);
    }
    for lib in link_libs {
        cmd.arg(format!("-l{lib}"));
    }
    #[cfg(unix)]
    cmd.arg("-lm");
    let status = cmd.status();

    let _ = fs::remove_file(&tmp_c);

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
            eprintln!("C compiler exited with status {}", s);
            process::exit(1);
        }
        Err(err) => {
            eprintln!("Failed to invoke `cc`: {}", err);
            process::exit(1);
        }
    }
}
