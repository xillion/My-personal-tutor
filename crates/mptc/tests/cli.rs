#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Интеграционные тесты бинаря `mptc`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

#[cfg(unix)]
use mpt_core::model::{
    Block, CompiledExam, CompiledLesson, CompiledLexicon, Inline, LexiconEntry, Manifest,
};
#[cfg(unix)]
use mpt_core::package::{content_hash, sha256_tag};
#[cfg(unix)]
use std::collections::BTreeMap;
#[cfg(unix)]
use std::io::Read;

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
        ("bad-zero-denominator", "quiz.zero_denominator"),
        ("bad-numeric-form", "quiz.reduced_without_fraction"),
        ("bad-numeric-nan", "yaml.invalid"),
        ("bad-pass-ratio-nan", "value.not_finite"),
        ("bad-pass-ratio", "exam.pass_ratio"),
        ("bad-pool", "exam.pool_no_match"),
        ("bad-pick", "exam.pick_out_of_range"),
        ("bad-timings", "timings.unknown_tid"),
        ("bad-timings-inf", "value.not_finite"),
        ("bad-recorded-audio", "reading.recorded_audio"),
        ("bad-tts-voice", "tts.unknown_voice"),
        ("bad-tts-lang", "tts.voice_lang_mismatch"),
        ("bad-tts-rate", "tts.invalid_rate"),
        ("bad-prompt-silent", "tts.prompt_audio_silent"),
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
fn warn_no_voice_reports_single_warning() {
    let out = run_fixture("warn-no-voice", true);
    assert_eq!(out.status.code(), Some(0));
    let value: Value = serde_json::from_slice(&out.stdout).expect("valid JSON report");
    let diagnostics = value["diagnostics"].as_array().expect("diagnostics array");
    assert_eq!(diagnostics.len(), 1, "{value}");
    assert_eq!(diagnostics[0]["code"], "tts.no_voice");
    assert_eq!(diagnostics[0]["severity"], "warning");
    assert_eq!(value["summary"]["warnings"], 1);
    let message = diagnostics[0]["message"].as_str().expect("message");
    assert!(message.contains("`en`"), "message: {message}");
    assert!(message.contains("2 item(s)"), "message: {message}");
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

#[cfg(unix)]
#[test]
fn media_transcodes_then_reuses_the_cache() {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    let dir = std::env::temp_dir().join(format!("mptc-cli-media-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("audio")).expect("create course dirs");
    std::fs::write(dir.join("audio/story.wav"), b"wav-bytes").expect("write wav");
    std::fs::write(dir.join("logo.svg"), b"<svg/>").expect("write svg");

    let ffmpeg = dir.join("fake-ffmpeg.sh");
    std::fs::write(
        &ffmpeg,
        "#!/bin/sh\n\
         if [ \"$1\" = \"-version\" ]; then exit 0; fi\n\
         input=\nlast=\nprev=\n\
         for arg in \"$@\"; do\n\
         \x20 if [ \"$prev\" = \"-i\" ]; then input=\"$arg\"; fi\n\
         \x20 prev=\"$arg\"\n\
         \x20 last=\"$arg\"\n\
         done\n\
         printf 'fake:' > \"$last\"\n\
         cat \"$input\" >> \"$last\"\n",
    )
    .expect("write fake ffmpeg");
    let ffprobe = dir.join("fake-ffprobe.sh");
    std::fs::write(&ffprobe, "#!/bin/sh\nprintf '12.5\\n'\n").expect("write fake ffprobe");
    for script in [&ffmpeg, &ffprobe] {
        let mut permissions = std::fs::metadata(script)
            .expect("script metadata")
            .permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(script, permissions).expect("chmod script");
    }

    let run = |binary: &Path, probe: &Path| -> Output {
        mptc()
            .arg("media")
            .arg(&dir)
            .env("MPTC_FFMPEG", binary)
            .env("MPTC_FFPROBE", probe)
            .output()
            .expect("run mptc")
    };

    let first = run(&ffmpeg, &ffprobe);
    assert_eq!(
        first.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&first.stderr)
    );
    let stdout = String::from_utf8(first.stdout).expect("utf-8 stdout");
    assert_eq!(stdout.lines().count(), 2, "stdout: {stdout}");
    assert!(stdout.contains("audio/story.wav -> media/"), "{stdout}");
    assert!(stdout.contains("(12.50 s)"), "{stdout}");
    assert!(stdout.contains("logo.svg -> media/"), "{stdout}");
    assert_eq!(
        String::from_utf8(first.stderr).expect("utf-8 stderr"),
        "mptc: 2 files, 2 transcoded, 0 cached, 0 errors\n"
    );

    let second = run(&ffmpeg, &ffprobe);
    assert_eq!(
        second.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&second.stderr)
    );
    let stdout = String::from_utf8(second.stdout).expect("utf-8 stdout");
    assert_eq!(stdout.lines().count(), 2, "stdout: {stdout}");
    assert!(
        stdout.lines().all(|line| line.ends_with(" [cached]")),
        "stdout: {stdout}"
    );
    assert_eq!(
        String::from_utf8(second.stderr).expect("utf-8 stderr"),
        "mptc: 2 files, 0 transcoded, 2 cached, 0 errors\n"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn media_without_directory_is_usage_error() {
    let out = mptc().arg("media").output().expect("run mptc");
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8(out.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("mptc media <dir>"), "stderr: {stderr}");
}

/// Рекурсивная копия каталога.
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("create dir");
    for entry in std::fs::read_dir(from).expect("read fixture dir") {
        let entry = entry.expect("fixture entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("fixture type").is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).expect("copy fixture file");
        }
    }
}

/// Копия фикстуры во временный каталог: тесты `tts` не пишут кэш в репозиторий.
fn copy_fixture(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mptc-cli-tts-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    copy_dir(&Path::new(FIXTURES).join(name), &dir);
    dir
}

#[test]
fn tts_reports_missing_python() {
    let dir = copy_fixture("good-minimal");
    let out = mptc()
        .arg("tts")
        .arg(&dir)
        .env("MPTC_PYTHON", "/nonexistent/python")
        .output()
        .expect("run mptc");
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("python not found"), "stderr: {stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tts_prints_check_errors_for_invalid_course() {
    let dir = copy_fixture("bad-answer-range");
    let out = mptc().arg("tts").arg(&dir).output().expect("run mptc");
    assert_eq!(out.status.code(), Some(1));
    let stdout = String::from_utf8(out.stdout).expect("utf-8 stdout");
    assert!(
        stdout.contains("quiz.answer_out_of_range"),
        "stdout: {stdout}"
    );
    let stderr = String::from_utf8(out.stderr).expect("utf-8 stderr");
    assert!(stderr.starts_with("mptc: "), "stderr: {stderr}");
    assert!(stderr.contains("errors"), "stderr: {stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn say_rejects_unknown_voice_and_incomplete_flags() {
    let dir = std::env::temp_dir().join(format!("mptc-cli-say-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");

    let out = mptc()
        .args(["tts", "--say", "hi", "--voice", "xx", "-o"])
        .arg(dir.join("a"))
        .current_dir(&dir)
        .output()
        .expect("run mptc");
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("unknown voice `xx`"), "stderr: {stderr}");

    let out = mptc()
        .args(["tts", "--say", "hi"])
        .current_dir(&dir)
        .output()
        .expect("run mptc");
    assert_eq!(out.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Временный каталог сборки пакета (курс, инструменты и результаты — рядом).
#[cfg(unix)]
fn build_work_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mptc-cli-build-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create build work dir");
    dir
}

/// Фейковые ffmpeg/ffprobe: ffmpeg дописывает `fake:` к содержимому входа, ffprobe даёт 1.25 с.
#[cfg(unix)]
fn fake_media_tools(dir: &Path) -> (PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt as _;

    let ffmpeg = dir.join("fake-ffmpeg.sh");
    std::fs::write(
        &ffmpeg,
        "#!/bin/sh\n\
         if [ \"$1\" = \"-version\" ]; then exit 0; fi\n\
         input=\nlast=\nprev=\n\
         for arg in \"$@\"; do\n\
         \x20 if [ \"$prev\" = \"-i\" ]; then input=\"$arg\"; fi\n\
         \x20 prev=\"$arg\"\n\
         \x20 last=\"$arg\"\n\
         done\n\
         printf 'fake:' > \"$last\"\n\
         cat \"$input\" >> \"$last\"\n",
    )
    .expect("write fake ffmpeg");
    let ffprobe = dir.join("fake-ffprobe.sh");
    std::fs::write(
        &ffprobe,
        "#!/bin/sh\nif [ \"$1\" = \"-version\" ]; then exit 0; fi\nprintf '1.25\\n'\n",
    )
    .expect("write fake ffprobe");
    for script in [&ffmpeg, &ffprobe] {
        let mut permissions = std::fs::metadata(script)
            .expect("script metadata")
            .permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(script, permissions).expect("chmod script");
    }
    (ffmpeg, ffprobe)
}

/// Запускает `mptc build <course> -o <out>` с фейковыми инструментами.
#[cfg(unix)]
fn run_build(course: &Path, out: &Path, epoch: &str, tools: &(PathBuf, PathBuf)) -> Output {
    mptc()
        .arg("build")
        .arg(course)
        .arg("-o")
        .arg(out)
        .env("MPTC_FFMPEG", &tools.0)
        .env("MPTC_FFPROBE", &tools.1)
        .env("SOURCE_DATE_EPOCH", epoch)
        .output()
        .expect("run mptc")
}

/// Все записи zip: имя → байты.
#[cfg(unix)]
fn zip_entries(path: &Path) -> BTreeMap<String, Vec<u8>> {
    let file = std::fs::File::open(path).expect("open zip");
    let mut archive = zip::ZipArchive::new(file).expect("read zip");
    let mut entries = BTreeMap::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).expect("zip entry");
        let name = entry.name().expect("entry name").into_owned();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).expect("read entry");
        entries.insert(name, bytes);
    }
    entries
}

#[cfg(unix)]
fn lesson_media_refs(lesson: &CompiledLesson, out: &mut BTreeSet<String>) {
    fn collect_block(block: &Block, out: &mut BTreeSet<String>) {
        match block {
            Block::Heading { inlines, .. } | Block::Paragraph { inlines } => {
                inlines_media(inlines, out);
            }
            Block::List { items, .. } => {
                for item in items {
                    for block in item {
                        collect_block(block, out);
                    }
                }
            }
            Block::Table { head, rows, .. } => {
                for cell in head {
                    inlines_media(cell, out);
                }
                for row in rows {
                    for cell in row {
                        inlines_media(cell, out);
                    }
                }
            }
            Block::Image { src, .. } => {
                out.insert(src.clone());
            }
            Block::Reading {
                audio, sentences, ..
            } => {
                if let Some(audio) = audio {
                    out.insert(audio.src.clone());
                }
                for sentence in sentences {
                    inlines_media(&sentence.inlines, out);
                }
            }
            Block::Theory { blocks } | Block::Callout { blocks, .. } => {
                for block in blocks {
                    collect_block(block, out);
                }
            }
            Block::MathBlock { .. } | Block::Practice { .. } => {}
        }
    }

    fn inlines_media(inlines: &[Inline], out: &mut BTreeSet<String>) {
        for inline in inlines {
            match inline {
                Inline::Image { src, .. } => {
                    out.insert(src.clone());
                }
                Inline::Span { children, .. } | Inline::Link { children, .. } => {
                    inlines_media(children, out);
                }
                _ => {}
            }
        }
    }

    for block in &lesson.blocks {
        collect_block(block, out);
    }
}

#[cfg(unix)]
fn lexicon_media_refs(lexicon: &CompiledLexicon, out: &mut BTreeSet<String>) {
    for entry in &lexicon.entries {
        let (audio, image) = match entry {
            LexiconEntry::Word(word) => (word.audio.as_deref(), word.image.as_deref()),
            LexiconEntry::Phrase(phrase) => (phrase.audio.as_deref(), phrase.image.as_deref()),
            LexiconEntry::Term(term) => (None, term.image.as_deref()),
            _ => (None, None),
        };
        if let Some(audio) = audio {
            out.insert(audio.to_owned());
        }
        if let Some(image) = image {
            out.insert(image.to_owned());
        }
    }
}

#[cfg(unix)]
#[test]
fn build_is_byte_identical_on_warm_cache() {
    let work = build_work_dir("deterministic");
    let course = work.join("course");
    copy_dir(&Path::new(FIXTURES).join("build-sample"), &course);
    let tools = fake_media_tools(&work);
    let first_out = work.join("first.mpt");
    let second_out = work.join("second.mpt");

    let first = run_build(&course, &first_out, "1795000000", &tools);
    assert_eq!(
        first.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&first.stderr)
    );
    let second = run_build(&course, &second_out, "1795000000", &tools);
    assert_eq!(
        second.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&second.stderr)
    );

    assert_eq!(
        std::fs::read(&first_out).expect("first package"),
        std::fs::read(&second_out).expect("second package"),
        "two builds with a warm cache must be byte-identical"
    );

    let file = std::fs::File::open(&first_out).expect("open package");
    let mut archive = zip::ZipArchive::new(file).expect("read package");
    {
        let entry = archive.by_index(0).expect("first entry");
        assert_eq!(entry.name().expect("name").as_ref(), "manifest.json");
    }
    for index in 0..archive.len() {
        let entry = archive.by_index(index).expect("zip entry");
        assert_eq!(
            entry.last_modified(),
            Some(zip::DateTime::default()),
            "{}",
            entry.name().expect("name")
        );
    }

    let _ = std::fs::remove_dir_all(&work);
}

#[cfg(unix)]
#[test]
fn build_manifest_lists_hashes_of_all_files() {
    let work = build_work_dir("manifest");
    let course = work.join("course");
    copy_dir(&Path::new(FIXTURES).join("build-sample"), &course);
    let tools = fake_media_tools(&work);
    let out = work.join("course.mpt");

    let output = run_build(&course, &out, "1795000000", &tools);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let entries = zip_entries(&out);
    let manifest: Manifest =
        serde_json::from_slice(entries.get("manifest.json").expect("manifest"))
            .expect("parse manifest");

    assert_eq!(manifest.format_version, mpt_core::model::FORMAT_VERSION);
    assert_eq!(manifest.id, "org.example.build");
    assert_eq!(manifest.built_at, "2026-11-18T11:06:40Z");
    assert_eq!(manifest.tts_voices.len(), 0);
    assert_eq!(manifest.signature, None);
    assert_eq!(
        manifest.compiler.version,
        env!("CARGO_PKG_VERSION"),
        "compiler version"
    );
    assert_eq!(entries.len(), manifest.files.len() + 1);

    for (path, hash) in &manifest.files {
        let bytes = entries
            .get(path)
            .unwrap_or_else(|| panic!("missing `{path}`"));
        assert_eq!(hash, &sha256_tag(bytes), "{path}");
    }
    assert_eq!(manifest.content_hash, content_hash(&manifest.files));

    let mut media = BTreeSet::new();
    for lesson_ref in &manifest.lessons {
        let lesson: CompiledLesson =
            serde_json::from_slice(entries.get(&lesson_ref.file).expect("lesson file"))
                .expect("parse lesson");
        assert_eq!(lesson.id, lesson_ref.id);
        assert!(
            !lesson.quiz.is_empty(),
            "{}: quiz is needed by Rust",
            lesson.id
        );
        lesson_media_refs(&lesson, &mut media);
    }
    for exam_ref in &manifest.exams {
        let exam: CompiledExam =
            serde_json::from_slice(entries.get(&exam_ref.file).expect("exam file"))
                .expect("parse exam");
        assert_eq!(exam.id, exam_ref.id);
        assert_eq!(exam.kind, exam_ref.kind);
    }
    let lexicon: CompiledLexicon =
        serde_json::from_slice(entries.get("lexicon.json").expect("lexicon"))
            .expect("parse lexicon");
    lexicon_media_refs(&lexicon, &mut media);
    assert!(!media.is_empty(), "fixture must reference media");
    for path in &media {
        assert!(
            entries.contains_key(path),
            "media reference `{path}` must be in the package"
        );
    }

    let _ = std::fs::remove_dir_all(&work);
}

#[cfg(unix)]
#[test]
fn build_rejects_invalid_course() {
    let work = build_work_dir("invalid");
    let course = work.join("course");
    copy_dir(&Path::new(FIXTURES).join("bad-yaml"), &course);
    let out = work.join("course.mpt");

    let output = mptc()
        .arg("build")
        .arg(&course)
        .arg("-o")
        .arg(&out)
        .output()
        .expect("run mptc");
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("yaml.invalid"),
        "stdout: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(!out.exists(), "no package on invalid course");

    let _ = std::fs::remove_dir_all(&work);
}

#[cfg(unix)]
#[test]
fn build_rejects_bad_source_date_epoch() {
    let work = build_work_dir("epoch");
    let course = work.join("course");
    copy_dir(&Path::new(FIXTURES).join("build-sample"), &course);
    let tools = fake_media_tools(&work);
    let out = work.join("course.mpt");

    for epoch in ["abc", "-5"] {
        let output = run_build(&course, &out, epoch, &tools);
        assert_eq!(output.status.code(), Some(1), "epoch `{epoch}`");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("mptc: invalid SOURCE_DATE_EPOCH"),
            "epoch `{epoch}`: {stderr}"
        );
        assert!(!out.exists(), "no package for epoch `{epoch}`");
    }

    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn build_without_dir_is_usage_error() {
    let out = mptc().arg("build").output().expect("run mptc");
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8(out.stderr).expect("utf-8 stderr");
    assert!(
        stderr.contains("mptc build <dir> [-o <file>]"),
        "stderr: {stderr}"
    );

    let out = mptc().args(["build", "a", "b"]).output().expect("run mptc");
    assert_eq!(out.status.code(), Some(2));

    let out = mptc()
        .args(["build", "a", "-o"])
        .output()
        .expect("run mptc");
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8(out.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("-o requires a value"), "stderr: {stderr}");
}
