use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs, process};

use nami_codegen_c::emit_c;
use nami_lexer::Lexer;
use nami_parser::parse;
use nami_types::check;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        eprintln!("Usage: nami <lex|parse|check|emit-c|build|run> <file.nm> [-o <output>]");
        process::exit(1);
    }

    let cmd = args[1].as_str();
    let path = Path::new(&args[2]);
    let src = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(err) => {
            eprintln!("Error reading {}: {}", path.display(), err);
            process::exit(1);
        }
    };

    match cmd {
        "lex" => {
            let tokens = Lexer::new(&src).tokenize();
            for tok in tokens {
                println!("{:?}", tok);
            }
        }
        "parse" => match parse(&src) {
            Ok(program) => println!("{:#?}", program),
            Err(err) => {
                eprintln!("{}", err);
                process::exit(1);
            }
        },
        "check" => {
            let _ = compile_to_ast_and_check(&src);
            println!("OK: {} passed type check", path.display());
        }
        "emit-c" => {
            let c_code = compile_to_c(&src);
            print!("{}", c_code);
        }
        "build" => {
            let out_path = if args.len() >= 5 && args[3] == "-o" {
                PathBuf::from(&args[4])
            } else {
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("nami_out");
                PathBuf::from(stem)
            };
            let c_code = compile_to_c(&src);
            build_native(&c_code, &out_path);
            println!("Built native binary: {}", out_path.display());
        }
        "run" => {
            let c_code = compile_to_c(&src);
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("nami_out");
            let tmp_bin = env::temp_dir().join(format!("nami_run_{}_{}", process::id(), stem));
            build_native(&c_code, &tmp_bin);
            let status = match Command::new(&tmp_bin).status() {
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
        other => {
            eprintln!(
                "Unknown command `{}`. Expected `lex`, `parse`, `check`, `emit-c`, `build`, or `run`.",
                other
            );
            process::exit(1);
        }
    }
}

fn compile_to_ast_and_check(src: &str) -> nami_parser::ast::Program {
    let program = match parse(src) {
        Ok(program) => program,
        Err(err) => {
            eprintln!("{}", err);
            process::exit(1);
        }
    };
    if let Err(errors) = check(&program) {
        for err in errors {
            eprintln!("{}", err);
        }
        process::exit(1);
    }
    program
}

fn compile_to_c(src: &str) -> String {
    let program = compile_to_ast_and_check(src);
    match emit_c(&program) {
        Ok(c) => c,
        Err(err) => {
            eprintln!("{}", err);
            process::exit(1);
        }
    }
}

fn build_native(c_code: &str, out_path: &Path) {
    let tmp_c = env::temp_dir().join(format!("nami_build_{}.c", process::id()));
    if let Err(err) = fs::write(&tmp_c, c_code) {
        eprintln!("Error writing temp C file {}: {}", tmp_c.display(), err);
        process::exit(1);
    }

    let status = Command::new("cc")
        .args(["-O2", "-std=c11", "-o"])
        .arg(out_path)
        .arg(&tmp_c)
        .status();

    let _ = fs::remove_file(&tmp_c);

    match status {
        Ok(s) if s.success() => {}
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
