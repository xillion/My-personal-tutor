#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Интеграционные тесты бинаря `mptc`.

use std::collections::BTreeSet;
use std::process::{Command, Output};

use serde_json::Value;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");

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

/// Запускает `mptc check <fixture> [--json]`.
fn run_fixture(name: &str, json: bool) -> Output {
    let mut cmd = mptc();
    cmd.arg("check").arg(format!("{FIXTURES}/{name}"));
    if json {
        cmd.arg("--json");
    }
    cmd.output().expect("run mptc")
}

fn json_report(name: &str) -> Value {
    let out = run_fixture(name, true);
    serde_json::from_slice(&out.stdout).expect("valid JSON report")
}

#[test]
fn bad_fixtures_have_expected_error_codes() {
    let cases = [
        ("bad-yaml", "yaml.invalid"),
        ("bad-format-version", "course.format_version"),
        ("bad-missing-lesson", "course.missing_file"),
        ("bad-path", "path.invalid"),
        ("bad-duplicate-id", "id.duplicate"),
        ("bad-id", "id.invalid"),
        ("bad-lang", "lang.invalid"),
        ("bad-ui-lang", "i18n.missing_ui_lang"),
        ("bad-unknown-target", "ref.unknown_entry"),
        ("bad-markup-ref", "markup.unknown_entry"),
        ("bad-markup", "markup.unsupported"),
        ("bad-missing-media", "media.missing"),
        ("bad-media-format", "media.unsupported_format"),
        ("bad-answer-range", "quiz.answer_out_of_range"),
        ("bad-tolerance", "quiz.negative_tolerance"),
        ("bad-numeric-nan", "yaml.invalid"),
        ("bad-pass-ratio-nan", "value.not_finite"),
        ("bad-pass-ratio", "exam.pass_ratio"),
        ("bad-pool", "exam.pool_no_match"),
        ("bad-pick", "exam.pick_out_of_range"),
        ("bad-timings", "timings.unknown_tid"),
        ("bad-timings-inf", "value.not_finite"),
    ];

    for (name, expected) in cases {
        let out = run_fixture(name, true);
        assert_eq!(out.status.code(), Some(1), "{name}");
        let value: Value = serde_json::from_slice(&out.stdout).expect("valid JSON report");
        let errors = value["summary"]["errors"].as_u64().expect("errors count");
        assert!(errors >= 1, "{name}: {value}");
        let codes: BTreeSet<&str> = value["diagnostics"]
            .as_array()
            .expect("diagnostics array")
            .iter()
            .filter(|d| d["severity"] == "error")
            .filter_map(|d| d["code"].as_str())
            .collect();
        assert_eq!(codes, BTreeSet::from([expected]), "{name}");
    }
}

#[test]
fn good_minimal_is_clean_in_human_and_json_modes() {
    let human = run_fixture("good-minimal", false);
    assert_eq!(human.status.code(), Some(0));
    assert!(human.stdout.is_empty(), "stdout: {:?}", human.stdout);
    assert_eq!(
        String::from_utf8(human.stderr).expect("utf-8 stderr"),
        "mptc: 0 errors, 0 warnings\n"
    );

    let json = run_fixture("good-minimal", true);
    assert_eq!(json.status.code(), Some(0));
    assert!(json.stderr.is_empty(), "stderr: {:?}", json.stderr);
    let value: Value = serde_json::from_slice(&json.stdout).expect("valid JSON report");
    let diagnostics = value["diagnostics"].as_array().expect("diagnostics array");
    assert!(diagnostics.is_empty(), "diagnostics: {value}");
}

#[test]
fn warn_unused_reports_single_warning() {
    let out = run_fixture("warn-unused", true);
    assert_eq!(out.status.code(), Some(0));
    let value: Value = serde_json::from_slice(&out.stdout).expect("valid JSON report");
    let diagnostics = value["diagnostics"].as_array().expect("diagnostics array");
    assert_eq!(diagnostics.len(), 1, "{value}");
    assert_eq!(diagnostics[0]["code"], "lexicon.unused_entry");
    assert_eq!(diagnostics[0]["severity"], "warning");
    assert_eq!(value["summary"]["warnings"], 1);
}

#[test]
fn bad_answer_range_human_output_has_position_and_message() {
    let out = run_fixture("bad-answer-range", false);
    assert_eq!(out.status.code(), Some(1));
    let stdout = String::from_utf8(out.stdout).expect("utf-8 stdout");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 1, "stdout: {stdout}");
    let prefix = format!("{FIXTURES}/bad-answer-range/lessons/01-knight/quiz.yaml:1:");
    assert!(lines[0].starts_with(&prefix), "line: {}", lines[0]);
    assert!(
        lines[0].contains(
            ": error: quiz.answer_out_of_range: answer index 5 is out of range, there are 2 options"
        ),
        "line: {}",
        lines[0]
    );
    let stderr = String::from_utf8(out.stderr).expect("utf-8 stderr");
    assert_eq!(stderr, "mptc: 1 errors, 0 warnings\n");
}

#[test]
fn json_report_has_documented_keys() {
    let value = json_report("bad-answer-range");
    let keys: BTreeSet<&str> = value
        .as_object()
        .expect("object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        BTreeSet::from(["format", "root", "summary", "diagnostics"])
    );
    let summary_keys: BTreeSet<&str> = value["summary"]
        .as_object()
        .expect("summary object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(summary_keys, BTreeSet::from(["errors", "warnings"]));
    let diagnostic = &value["diagnostics"][0];
    let diagnostic_keys: BTreeSet<&str> = diagnostic
        .as_object()
        .expect("diagnostic object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        diagnostic_keys,
        BTreeSet::from(["file", "line", "col", "severity", "code", "message"])
    );
    assert_eq!(
        value["root"],
        format!("{FIXTURES}/bad-answer-range"),
        "root"
    );
}

#[test]
fn missing_directory_is_cli_error() {
    let out = mptc()
        .args(["check", "/no/such/dir", "--json"])
        .output()
        .expect("run mptc");
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty(), "stdout: {:?}", out.stdout);
    let stderr = String::from_utf8(out.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("not a directory"), "stderr: {stderr}");
}
