//! Интеграционные тесты бинаря `mptc`.

use std::process::Command;

fn mptc() -> Command {
    Command::new(env!("CARGO_BIN_EXE_mptc"))
}

#[test]
fn version_flag_prints_name_and_version() {
    let out = mptc().arg("--version").output().expect("run mptc");
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).expect("utf-8 stdout");
    assert_eq!(
        stdout.trim_end(),
        format!("mptc {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn unknown_argument_fails_with_message() {
    let out = mptc().arg("--frobnicate").output().expect("run mptc");
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8(out.stderr).expect("utf-8 stderr");
    assert!(
        stderr.contains("unknown argument '--frobnicate'"),
        "stderr: {stderr}"
    );
}

#[cfg(unix)]
#[test]
fn non_utf8_argument_fails_with_usage_error_instead_of_panic() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let out = mptc()
        .arg(OsStr::from_bytes(b"\xff"))
        .output()
        .expect("run mptc");
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8(out.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("unknown argument"), "stderr: {stderr}");
}

#[test]
fn schema_writes_all_files_and_removes_stale_ones() {
    let dir = std::env::temp_dir().join(format!("mptc-schema-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    std::fs::write(dir.join("old.schema.json"), "{}").expect("write stale");
    std::fs::write(dir.join("README.md"), "keep").expect("write foreign");

    let out = mptc()
        .args(["schema", "--out"])
        .arg(&dir)
        .output()
        .expect("run mptc");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    assert!(
        !dir.join("old.schema.json").exists(),
        "stale schema removed"
    );
    assert!(dir.join("README.md").exists(), "foreign file kept");
    let course = std::fs::read_to_string(dir.join("course.schema.json")).expect("course schema");
    assert!(course.ends_with("}\n"));
    let value: serde_json::Value = serde_json::from_str(&course).expect("valid JSON");
    assert_eq!(value["title"], "CourseSource");
    let _ = std::fs::remove_dir_all(&dir);
}
