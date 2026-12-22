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

    assert!(count >= 8, "expected at least 8 example programs, ran {count}");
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
