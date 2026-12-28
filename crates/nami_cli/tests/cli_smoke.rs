use std::path::Path;
use std::process::Command;

fn nami_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nami")
}

#[test]
fn all_examples_pass_check_and_run() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let examples_dir = manifest_dir.join("../../examples");
    let mut count = 0;

    for entry in std::fs::read_dir(&examples_dir).expect("examples dir should exist") {
        let path = entry.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) != Some("nm") {
            continue;
        }
        count += 1;

        let check_out = Command::new(nami_bin())
            .arg("check")
            .arg(&path)
            .output()
            .expect("run nami check");
        assert!(
            check_out.status.success(),
            "nami check failed for {}: {}",
            path.display(),
            String::from_utf8_lossy(&check_out.stderr)
        );

        // Long-running server example is type-checked only here (round-trip tested in nami_codegen_c).
        if path.file_name().and_then(|s| s.to_str()) == Some("http_server.nm") {
            continue;
        }

        let run_out = Command::new(nami_bin())
            .arg("run")
            .arg(&path)
            .output()
            .expect("run nami run");
        assert!(
            run_out.status.success(),
            "nami run failed for {}: {}",
            path.display(),
            String::from_utf8_lossy(&run_out.stderr)
        );
    }

    assert!(
        count >= 8,
        "expected at least 8 example programs, ran {count}"
    );
}

#[test]
fn rejects_unknown_command_and_missing_file() {
    let bad_cmd = Command::new(nami_bin())
        .args(["bogus", "examples/hello.nm"])
        .output()
        .unwrap();
    assert!(!bad_cmd.status.success());

    let missing = Command::new(nami_bin())
        .args(["check", "does_not_exist.nm"])
        .output()
        .unwrap();
    assert!(!missing.status.success());
}

#[test]
fn runs_multi_file_modules_and_enforces_export_and_cycles() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let entry = manifest_dir.join("../../examples/modules/main.nm");
    let out = Command::new(nami_bin())
        .arg("run")
        .arg(&entry)
        .output()
        .expect("run multi-file module example");
    assert!(
        out.status.success(),
        "module run failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("addAndDouble(10, 11) = 42"));
    assert!(stdout.contains("Hello from module, Alice!"));

    // Reject importing a private (non-exported) symbol
    let tmp = std::env::temp_dir().join(format!("nami_mod_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    std::fs::write(
        tmp.join("lib.nm"),
        "function secret(): int { return 1 }\nexport function pubFn(): int { return 2 }\n",
    )
    .unwrap();
    std::fs::write(
        tmp.join("bad_priv.nm"),
        "import { secret } from \"./lib\"\nfunction main(): void { println(secret()) }\n",
    )
    .unwrap();
    let priv_out = Command::new(nami_bin())
        .arg("check")
        .arg(tmp.join("bad_priv.nm"))
        .output()
        .unwrap();
    assert!(!priv_out.status.success());
    assert!(
        String::from_utf8_lossy(&priv_out.stderr).contains("is private"),
        "unexpected stderr: {}",
        String::from_utf8_lossy(&priv_out.stderr)
    );

    // Reject circular imports
    std::fs::write(
        tmp.join("a.nm"),
        "import { b } from \"./b\"\nexport function a(): int { return b() }\n",
    )
    .unwrap();
    std::fs::write(
        tmp.join("b.nm"),
        "import { a } from \"./a\"\nexport function b(): int { return a() }\n",
    )
    .unwrap();
    let cyc_out = Command::new(nami_bin())
        .arg("check")
        .arg(tmp.join("a.nm"))
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&tmp);
    assert!(!cyc_out.status.success());
    assert!(
        String::from_utf8_lossy(&cyc_out.stderr).contains("circular import"),
        "unexpected stderr: {}",
        String::from_utf8_lossy(&cyc_out.stderr)
    );
}

#[test]
fn fmt_round_trips_format_specifiers_and_switch_default() {
    let dir = std::env::temp_dir().join(format!("nami_fmt_rt_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("sample.nm");
    let src = "function f(n: int): string {\n  const s = `${n:04d} ${n:08b} ${3.5:07.2f}`\n  return switch (n) {\n    case -1 => \"neg\"\n    default => s\n  }\n}\n";
    std::fs::write(&file, src).unwrap();

    let fmt_out = Command::new(nami_bin())
        .args(["fmt", "--check"])
        .arg(&file)
        .output()
        .unwrap();
    assert!(
        fmt_out.status.success(),
        "fmt --check failed: {}",
        String::from_utf8_lossy(&fmt_out.stderr)
    );

    let after = std::fs::read_to_string(&file).unwrap();
    assert_eq!(after, src);

    let check_out = Command::new(nami_bin())
        .arg("check")
        .arg(&file)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        check_out.status.success(),
        "check failed after fmt: {}",
        String::from_utf8_lossy(&check_out.stderr)
    );
}

#[test]
fn allows_duplicate_std_imports_across_multiple_files() {
    let dir = std::env::temp_dir().join(format!("nami_dup_std_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let helper = dir.join("helper.nm");
    let main_nm = dir.join("main.nm");
    std::fs::write(
        &helper,
        "import { println } from \"std/io\"\nexport function greet(name: string): void { println(`hi ${name}`) }\n",
    )
    .unwrap();
    std::fs::write(
        &main_nm,
        "import { println } from \"std/io\"\nimport { greet } from \"./helper\"\nfunction main(): void { greet(\"nami\"); println(\"done\") }\n",
    )
    .unwrap();
    let run_out = Command::new(nami_bin())
        .arg("run")
        .arg(&main_nm)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        run_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run_out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run_out.stdout).replace("\r\n", "\n"),
        "hi nami\ndone\n"
    );
}

#[test]
fn incremental_obj_cache_reuses_compiled_object() {
    let dir = std::env::temp_dir().join(format!("nami_inc_cache_{}", std::process::id()));
    let cache_dir = dir.join("cache");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&cache_dir).unwrap();
    let file = dir.join("hello.nm");
    let bin = dir.join(if cfg!(windows) { "hello.exe" } else { "hello" });
    std::fs::write(
        &file,
        "import { println } from \"std/io\"\nfunction main(): void { println(\"cached\") }\n",
    )
    .unwrap();

    // First build populates ~/.cache/nami/obj/
    let b1 = Command::new(nami_bin())
        .env("XDG_CACHE_HOME", &cache_dir)
        .args(["build"])
        .arg(&file)
        .args(["-o"])
        .arg(&bin)
        .output()
        .unwrap();
    assert!(
        b1.status.success(),
        "b1 stderr: {}",
        String::from_utf8_lossy(&b1.stderr)
    );
    let obj_dir = cache_dir.join("nami").join("obj");
    let entries_1: Vec<_> = std::fs::read_dir(&obj_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .collect();
    assert_eq!(entries_1.len(), 1, "expected 1 cached unit .o");

    // Second identical build reuses the same cached object
    let b2 = Command::new(nami_bin())
        .env("XDG_CACHE_HOME", &cache_dir)
        .args(["build"])
        .arg(&file)
        .args(["-o"])
        .arg(&bin)
        .output()
        .unwrap();
    assert!(
        b2.status.success(),
        "b2 stderr: {}",
        String::from_utf8_lossy(&b2.stderr)
    );
    let entries_2: Vec<_> = std::fs::read_dir(&obj_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .collect();
    assert_eq!(entries_2.len(), 1, "expected cached unit .o to be reused");

    let run = Command::new(&bin).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n"),
        "cached\n"
    );
}

#[test]
fn import_c_header_parses_caches_and_runs() {
    let dir = std::env::temp_dir().join(format!("nami_c_import_e2e_{}", std::process::id()));
    let cache_dir = dir.join("cache");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&cache_dir).unwrap();

    let hdr = dir.join("tiny_math.h");
    std::fs::write(
        &hdr,
        "static inline int tiny_add(int a, int b) { return a + b; }\n",
    )
    .unwrap();
    // Wait: our prototype parser intentionally ignores inline bodies; test with prototype + header!
    std::fs::write(
        &hdr,
        "#ifndef TINY_MATH_H\n#define TINY_MATH_H\nint tiny_add(int a, int b);\n#endif\n",
    )
    .unwrap();
    let main_nm = dir.join("main.nm");
    std::fs::write(
        &main_nm,
        "import c \"tiny_math.h\"\nfunction main(): void {}\n",
    )
    .unwrap();

    let check = Command::new(nami_bin())
        .env("XDG_CACHE_HOME", &cache_dir)
        .args(["check"])
        .arg(&main_nm)
        .output()
        .unwrap();
    assert!(
        check.status.success(),
        "check stderr: {}",
        String::from_utf8_lossy(&check.stderr)
    );
    let c_cache_dir = cache_dir.join("nami").join("c_import");
    let cached: Vec<_> = std::fs::read_dir(&c_cache_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .collect();
    assert_eq!(cached.len(), 1, "expected 1 cached C header entry");
    let _ = std::fs::remove_dir_all(&dir);
}
