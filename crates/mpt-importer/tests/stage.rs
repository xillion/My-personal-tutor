#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use mpt_core::model::CourseStatus;
use mpt_core::package::sha256_tag;
use mpt_importer::{
    EntryIssue, ImportError, ImportPhase, ImportProgress, IntegrityIssue, LimitKind, Limits,
    StagedPackage, UpgradeKind, check_app_version, check_upgrade, stage_package,
};
use serde_json::json;
use support::{
    PackageBuilder, TempDir, WriteOrder, duplicate_first_central_entry, exam_json, fixture,
    force_compression_method, force_encryption_flag, installed, lesson_json, manifest,
};
use zip::CompressionMethod;

fn stage_file(path: &Path, dir: &TempDir, limits: &Limits) -> Result<StagedPackage, ImportError> {
    stage_package(path, &dir.layout(), limits, "0.1.0-alpha.1", &mut |_| {})
}

fn stage(
    builder: &PackageBuilder,
    dir: &TempDir,
    limits: &Limits,
) -> Result<StagedPackage, ImportError> {
    let path = dir.path().join("course.mpt");
    builder.write_to(&path);
    stage_file(&path, dir, limits)
}

fn stage_bytes(bytes: &[u8], dir: &TempDir, limits: &Limits) -> Result<StagedPackage, ImportError> {
    let path = dir.path().join("package.mpt");
    fs::write(&path, bytes).expect("write package");
    stage_file(&path, dir, limits)
}

fn stage_err(builder: &PackageBuilder, dir: &TempDir, limits: &Limits) -> ImportError {
    let err = stage(builder, dir, limits).expect_err("expected import error");
    assert_staging_empty(dir);
    err
}

fn stage_bytes_err(bytes: &[u8], dir: &TempDir, limits: &Limits) -> ImportError {
    let err = stage_bytes(bytes, dir, limits).expect_err("expected import error");
    assert_staging_empty(dir);
    err
}

fn assert_staging_empty(dir: &TempDir) {
    let staging = dir.layout().staging_dir().to_path_buf();
    match fs::read_dir(&staging) {
        Ok(mut entries) => assert!(
            entries.next().is_none(),
            "staging dir must be empty after an error"
        ),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => panic!("read staging dir: {err}"),
    }
}

fn unsafe_issue(err: ImportError) -> (String, EntryIssue) {
    match err {
        ImportError::UnsafeEntry { path, issue } => (path, issue),
        other => panic!("expected UnsafeEntry, got {other:?}"),
    }
}

fn integrity_issue(err: ImportError) -> (String, IntegrityIssue) {
    match err {
        ImportError::Integrity { path, issue } => (path, issue),
        other => panic!("expected Integrity, got {other:?}"),
    }
}

fn bad_manifest(err: ImportError) -> String {
    match err {
        ImportError::BadManifest(detail) => detail,
        other => panic!("expected BadManifest, got {other:?}"),
    }
}

fn bad_content(err: ImportError) -> (String, String) {
    match err {
        ImportError::BadContent { path, detail } => (path, detail),
        other => panic!("expected BadContent, got {other:?}"),
    }
}

fn limit_kind(err: ImportError) -> (LimitKind, u64, u64) {
    match err {
        ImportError::LimitExceeded { limit, actual, max } => (limit, actual, max),
        other => panic!("expected LimitExceeded, got {other:?}"),
    }
}

fn override_files(
    builder: &mut PackageBuilder,
    change: impl FnOnce(&mut BTreeMap<String, String>),
) {
    let mut files = builder.computed_files();
    change(&mut files);
    builder.files_override(files);
}

fn staging_files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn visit(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).expect("read staging") {
            let entry = entry.expect("read entry");
            let path = entry.path();
            if path.is_dir() {
                visit(root, &path, out);
            } else {
                let relative = path
                    .strip_prefix(root)
                    .expect("relative")
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(relative, fs::read(&path).expect("read staged file"));
            }
        }
    }
    let mut files = BTreeMap::new();
    visit(root, root, &mut files);
    files
}

#[test]
fn stages_sample_en_package() {
    let dir = TempDir::new();
    let package = stage_file(&fixture("sample-en.mpt"), &dir, &Limits::default())
        .expect("sample-en must stage");
    assert_eq!(package.manifest().id, "dev.rnd-center.sample-en");
    assert_eq!(package.manifest().lessons.len(), 2);
    assert_eq!(package.manifest().exams.len(), 1);
    assert_eq!(package.lexicon().entries.len(), 40);

    let staged = staging_files(package.staging_dir());
    assert_eq!(staged.len(), 47 - 1);
    assert_eq!(
        staged.keys().cloned().collect::<Vec<_>>(),
        package.manifest().files.keys().cloned().collect::<Vec<_>>()
    );
    for (path, hash) in &package.manifest().files {
        assert_eq!(sha256_tag(staged.get(path).expect("staged file")), *hash);
    }
    let size: u64 = staged.values().map(|bytes| bytes.len() as u64).sum();
    assert_eq!(package.unpacked_bytes(), size);
    assert!(!package.staging_dir().join("manifest.json").exists());
}

#[test]
fn stages_sample_math_package() {
    let dir = TempDir::new();
    let package = stage_file(&fixture("sample-math.mpt"), &dir, &Limits::default())
        .expect("sample-math must stage");
    assert_eq!(package.manifest().id, "dev.rnd-center.sample-math");
    assert_eq!(package.manifest().lessons.len(), 1);
    assert_eq!(package.lexicon().entries.len(), 6);
    let staged = staging_files(package.staging_dir());
    assert_eq!(staged.len(), 3);
    for (path, hash) in &package.manifest().files {
        assert_eq!(sha256_tag(staged.get(path).expect("staged file")), *hash);
    }
}

#[test]
fn stages_sample_en_under_two_seconds() {
    let dir = TempDir::new();
    let started = Instant::now();
    stage_file(&fixture("sample-en.mpt"), &dir, &Limits::default()).expect("staged");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "staging sample-en took {:?}",
        started.elapsed()
    );
}

#[test]
fn reports_monotone_progress_with_final_extracting_and_verifying_counts() {
    let dir = TempDir::new();
    let mut events: Vec<ImportProgress> = Vec::new();
    stage_package(
        &fixture("sample-en.mpt"),
        &dir.layout(),
        &Limits::default(),
        "0.1.0-alpha.1",
        &mut |progress| events.push(progress),
    )
    .expect("sample-en must stage");

    assert_eq!(
        events.first().expect("progress").phase,
        ImportPhase::Checking
    );
    assert_eq!(events.first().expect("progress").done, 0);
    let checking = events
        .iter()
        .filter(|progress| progress.phase == ImportPhase::Checking)
        .count();
    assert_eq!(checking, 1);

    let extracting: Vec<_> = events
        .iter()
        .filter(|progress| progress.phase == ImportPhase::Extracting)
        .collect();
    assert!(extracting.len() >= 2);
    assert!(
        extracting
            .windows(2)
            .all(|pair| pair[0].done <= pair[1].done)
    );
    assert!(
        extracting
            .iter()
            .all(|progress| progress.done <= progress.total)
    );
    let last = extracting.last().expect("extracting progress");
    assert_eq!(last.done, last.total);
    assert!(last.total > 0);

    let verifying: Vec<_> = events
        .iter()
        .filter(|progress| progress.phase == ImportPhase::Verifying)
        .collect();
    assert_eq!(verifying.len(), 4);
    assert!(
        verifying
            .windows(2)
            .all(|pair| pair[0].done <= pair[1].done)
    );
    assert_eq!(verifying.last().expect("verifying").done, 4);
    assert_eq!(verifying.last().expect("verifying").total, 4);

    let phases: Vec<_> = events.iter().map(|progress| progress.phase).collect();
    let mut expected = Vec::new();
    for phase in [
        ImportPhase::Checking,
        ImportPhase::Extracting,
        ImportPhase::Verifying,
    ] {
        expected.extend(phases.iter().filter(|value| **value == phase).copied());
    }
    assert_eq!(phases, expected);
}

#[test]
fn rejects_traversal_names() {
    for name in [
        "../evil.json",
        "lessons/../../x.json",
        "lessons/./a.json",
        "lessons//a.json",
    ] {
        let dir = TempDir::new();
        let mut builder = PackageBuilder::new();
        builder.add_raw_file(name, b"{}");
        let err = stage_err(&builder, &dir, &Limits::default());
        assert_eq!(unsafe_issue(err), (name.to_owned(), EntryIssue::Traversal));
    }
}

#[test]
fn rejects_absolute_backslash_and_invalid_names() {
    for (name, issue) in [
        ("/etc/passwd", EntryIssue::Absolute),
        ("C:/x", EntryIssue::Absolute),
        ("c:x", EntryIssue::Absolute),
        ("lessons\\a.json", EntryIssue::Backslash),
        ("bad name.json", EntryIssue::InvalidName),
        ("media/é.png", EntryIssue::InvalidName),
    ] {
        let dir = TempDir::new();
        let mut builder = PackageBuilder::new();
        builder.add_raw_file(name, b"{}");
        let err = stage_err(&builder, &dir, &Limits::default());
        assert_eq!(unsafe_issue(err), (name.to_owned(), issue));
    }
}

#[test]
fn rejects_symlink_directory_encrypted_and_unsupported_compression() {
    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.add_symlink("media/0123456789abcdef.png", "/etc/passwd");
    let err = stage_err(&builder, &dir, &Limits::default());
    assert_eq!(
        unsafe_issue(err),
        ("media/0123456789abcdef.png".to_owned(), EntryIssue::Symlink)
    );

    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.add_directory("lessons");
    let err = stage_err(&builder, &dir, &Limits::default());
    assert_eq!(
        unsafe_issue(err),
        ("lessons/".to_owned(), EntryIssue::NotRegularFile)
    );

    let dir = TempDir::new();
    let mut bytes = PackageBuilder::new().build();
    force_encryption_flag(&mut bytes);
    let err = stage_bytes_err(&bytes, &dir, &Limits::default());
    assert_eq!(unsafe_issue(err).1, EntryIssue::Encrypted);

    let dir = TempDir::new();
    let mut bytes = PackageBuilder::new().build();
    force_compression_method(&mut bytes, 12);
    let err = stage_bytes_err(&bytes, &dir, &Limits::default());
    assert_eq!(unsafe_issue(err).1, EntryIssue::UnsupportedCompression);
}

#[test]
fn rejects_unexpected_file_and_case_insensitive_duplicate() {
    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.add_raw_file("media/0123456789abcdef.exe", b"x");
    let err = stage_err(&builder, &dir, &Limits::default());
    assert_eq!(
        unsafe_issue(err),
        (
            "media/0123456789abcdef.exe".to_owned(),
            EntryIssue::UnexpectedFile
        )
    );

    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.add_raw_file("Lexicon.json", b"{}");
    let err = stage_err(&builder, &dir, &Limits::default());
    assert_eq!(
        unsafe_issue(err),
        ("Lexicon.json".to_owned(), EntryIssue::Duplicate)
    );
}

#[test]
fn rejects_overlapping_entries() {
    let dir = TempDir::new();
    let bytes = duplicate_first_central_entry(PackageBuilder::new().build());
    let err = stage_bytes_err(&bytes, &dir, &Limits::default());
    assert_eq!(unsafe_issue(err), (String::new(), EntryIssue::Overlapping));
}

#[test]
fn enforces_archive_entry_and_json_limits() {
    let dir = TempDir::new();
    let builder = PackageBuilder::new();
    let path = dir.path().join("course.mpt");
    builder.write_to(&path);
    let size = fs::metadata(&path).expect("metadata").len();
    let limits = Limits {
        max_archive_bytes: size - 1,
        ..Limits::default()
    };
    let err = stage_err(&builder, &dir, &limits);
    assert_eq!(limit_kind(err), (LimitKind::ArchiveSize, size, size - 1));

    let dir = TempDir::new();
    let limits = Limits {
        max_entries: 3,
        ..Limits::default()
    };
    let err = stage_err(&PackageBuilder::new(), &dir, &limits);
    assert_eq!(limit_kind(err).0, LimitKind::EntryCount);

    let dir = TempDir::new();
    let limits = Limits {
        max_entry_bytes: 10,
        ..Limits::default()
    };
    let err = stage_err(&PackageBuilder::new(), &dir, &limits);
    assert_eq!(limit_kind(err).0, LimitKind::EntrySize);

    let dir = TempDir::new();
    let limits = Limits {
        max_json_bytes: 10,
        ..Limits::default()
    };
    let err = stage_err(&PackageBuilder::new(), &dir, &limits);
    assert_eq!(limit_kind(err).0, LimitKind::JsonSize);

    let dir = TempDir::new();
    let limits = Limits {
        max_total_bytes: 100,
        ..Limits::default()
    };
    let err = stage_err(&PackageBuilder::new(), &dir, &limits);
    assert_eq!(limit_kind(err).0, LimitKind::TotalSize);
}

#[test]
fn rejects_compression_ratio_bomb() {
    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.file("media/0123456789abcdef.m4a", vec![0_u8; 50 * 1024 * 1024]);
    builder.method("media/0123456789abcdef.m4a", CompressionMethod::Deflated);
    let limits = Limits {
        max_ratio: 100,
        ratio_threshold_bytes: 1024 * 1024,
        ..Limits::default()
    };
    let err = stage_err(&builder, &dir, &limits);
    let (kind, actual, max) = limit_kind(err);
    assert_eq!((kind, max), (LimitKind::CompressionRatio, 100));
    assert!(actual >= max, "actual ratio {actual} must reach {max}");
}

#[test]
fn rejects_missing_or_invalid_manifest_headers() {
    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.without_manifest();
    let err = stage_err(&builder, &dir, &Limits::default());
    assert_eq!(bad_manifest(err), "missing manifest.json");

    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.raw_manifest(b"{not json");
    assert!(!bad_manifest(stage_err(&builder, &dir, &Limits::default())).is_empty());

    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.manifest()["min_app_version"] = json!("9.0.0");
    let err = stage_err(&builder, &dir, &Limits::default());
    match err {
        ImportError::AppTooOld { required, current } => {
            assert_eq!(required, "9.0.0");
            assert_eq!(current, "0.1.0-alpha.1");
        }
        other => panic!("expected AppTooOld, got {other:?}"),
    }

    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder
        .manifest()
        .as_object_mut()
        .expect("manifest object")
        .remove("min_app_version");
    assert!(
        bad_manifest(stage_err(&builder, &dir, &Limits::default())).contains("min_app_version")
    );
}

#[test]
fn format_version_is_checked_before_strict_manifest_fields() {
    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.manifest()["format_version"] = json!(2);
    builder.manifest()["future"] = json!(1);
    let err = stage_err(&builder, &dir, &Limits::default());
    match err {
        ImportError::UnsupportedFormat { found, min, max } => {
            assert_eq!((found, min, max), (2, 1, 1));
        }
        other => panic!("expected UnsupportedFormat, got {other:?}"),
    }

    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.manifest()["future"] = json!(1);
    assert!(!bad_manifest(stage_err(&builder, &dir, &Limits::default())).is_empty());
}

#[test]
fn rejects_invalid_manifest_fields() {
    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.manifest()["id"] = json!("con.example");
    assert!(bad_manifest(stage_err(&builder, &dir, &Limits::default())).contains("reserved"));

    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.manifest()["lessons"][0]["file"] = json!("lessons/other.json");
    assert!(bad_manifest(stage_err(&builder, &dir, &Limits::default())).contains("lesson"));
    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.manifest()["lessons"] = json!([]);
    assert!(bad_manifest(stage_err(&builder, &dir, &Limits::default())).contains("lessons"));

    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.files_override(BTreeMap::from([(
        "manifest.json".to_owned(),
        sha256_tag(b""),
    )]));
    assert!(bad_manifest(stage_err(&builder, &dir, &Limits::default())).contains("manifest.json"));

    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.remove_file("lexicon.json");
    assert!(bad_manifest(stage_err(&builder, &dir, &Limits::default())).contains("lexicon.json"));

    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    override_files(&mut builder, |files| {
        files.remove("lessons/park.json");
    });
    assert!(bad_manifest(stage_err(&builder, &dir, &Limits::default())).contains("lesson file"));
}

#[test]
fn rejects_bad_hash_format_content_hash_mismatch_missing_and_unlisted_files() {
    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    override_files(&mut builder, |files| {
        files.insert("lexicon.json".to_owned(), "sha256:nothex".to_owned());
    });
    assert_eq!(
        integrity_issue(stage_err(&builder, &dir, &Limits::default())),
        ("lexicon.json".to_owned(), IntegrityIssue::BadHashFormat)
    );

    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.content_hash_override(&sha256_tag(b"wrong"));
    assert_eq!(
        integrity_issue(stage_err(&builder, &dir, &Limits::default())),
        (
            "manifest.json".to_owned(),
            IntegrityIssue::ContentHashMismatch
        )
    );

    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    override_files(&mut builder, |files| {
        files.insert(
            "media/0123456789abcdef.png".to_owned(),
            sha256_tag(b"missing"),
        );
    });
    assert_eq!(
        integrity_issue(stage_err(&builder, &dir, &Limits::default())),
        (
            "media/0123456789abcdef.png".to_owned(),
            IntegrityIssue::MissingFile
        )
    );

    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.add_raw_file("lessons/extra.json", br#"{"id":"extra"}"#);
    assert_eq!(
        integrity_issue(stage_err(&builder, &dir, &Limits::default())),
        (
            "lessons/extra.json".to_owned(),
            IntegrityIssue::UnlistedFile
        )
    );
}

#[test]
fn rejects_hash_mismatch_and_cleans_staging() {
    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.tamper_file("lessons/park.json", b"{}");
    assert_eq!(
        integrity_issue(stage_err(&builder, &dir, &Limits::default())),
        ("lessons/park.json".to_owned(), IntegrityIssue::HashMismatch)
    );
}

#[test]
fn rejects_bad_content_and_reference_errors() {
    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.file("lessons/park.json", b"{not json");
    let (path, _) = bad_content(stage_err(&builder, &dir, &Limits::default()));
    assert_eq!(path, "lessons/park.json");

    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.json("lessons/park.json", &lesson_json("other", "q1"));
    let (path, detail) = bad_content(stage_err(&builder, &dir, &Limits::default()));
    assert_eq!(path, "lessons/park.json");
    assert!(detail.contains("does not match"));

    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.json("exams/unit-1.json", &exam_json("other", "park", "q1"));
    let (path, detail) = bad_content(stage_err(&builder, &dir, &Limits::default()));
    assert_eq!(path, "exams/unit-1.json");
    assert!(detail.contains("does not match"));

    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.json(
        "lexicon.json",
        &json!({"entries": [
            {"kind": "word", "id": "park", "lang": "en", "headword": "park",
             "translations": {"ru": ["парк"]}},
            {"kind": "word", "id": "park", "lang": "en", "headword": "park",
             "translations": {"ru": ["парк"]}}
        ]}),
    );
    let (path, detail) = bad_content(stage_err(&builder, &dir, &Limits::default()));
    assert_eq!(path, "lexicon.json");
    assert!(detail.contains("duplicate"));

    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.json(
        "lexicon.json",
        &json!({"entries": [
            {"kind": "word", "id": "park", "lang": "en", "headword": "park",
             "translations": {"ru": ["парк"]}, "aliases": ["park"]}
        ]}),
    );
    let (path, detail) = bad_content(stage_err(&builder, &dir, &Limits::default()));
    assert_eq!(path, "lexicon.json");
    assert!(detail.contains("alias"));
}

#[test]
fn rejects_unknown_exam_references() {
    for exam in [
        exam_json("unit-1", "ghost", "q1"),
        exam_json("unit-1", "park", "ghost"),
    ] {
        let dir = TempDir::new();
        let mut builder = PackageBuilder::new();
        builder.json("exams/unit-1.json", &exam);
        let (path, detail) = bad_content(stage_err(&builder, &dir, &Limits::default()));
        assert_eq!(path, "exams/unit-1.json");
        assert!(detail.contains("unknown"));
    }
}

#[test]
fn rejects_media_reference_missing_from_files() {
    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.json(
        "lessons/park.json",
        &json!({
            "id": "park",
            "title": { "ru": "Парк" },
            "blocks": [{
                "type": "image",
                "src": "media/0123456789abcdef.png",
                "alt": ""
            }]
        }),
    );
    let (path, detail) = bad_content(stage_err(&builder, &dir, &Limits::default()));
    assert_eq!(path, "lessons/park.json");
    assert!(detail.contains("media"));
}

#[test]
fn rejects_unreferenced_lesson_and_exam_files() {
    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.json("lessons/extra.json", &lesson_json("extra", "q2"));
    let (path, detail) = bad_content(stage_err(&builder, &dir, &Limits::default()));
    assert_eq!(path, "lessons/extra.json");
    assert!(detail.contains("unreferenced"));

    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.json("exams/extra.json", &exam_json("extra", "park", "q1"));
    let (path, detail) = bad_content(stage_err(&builder, &dir, &Limits::default()));
    assert_eq!(path, "exams/extra.json");
    assert!(detail.contains("unreferenced"));
}

#[test]
fn rejects_strict_lesson_unknown_fields_and_invalid_entry_ids() {
    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    let mut lesson = lesson_json("park", "q1");
    lesson["future"] = json!(1);
    builder.json("lessons/park.json", &lesson);
    let (path, detail) = bad_content(stage_err(&builder, &dir, &Limits::default()));
    assert_eq!(path, "lessons/park.json");
    assert!(detail.contains("unknown field"));

    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.json(
        "lexicon.json",
        &json!({"entries": [
            {"kind": "word", "id": "Park", "lang": "en", "headword": "park",
             "translations": {"ru": ["парк"]}}
        ]}),
    );
    let (path, detail) = bad_content(stage_err(&builder, &dir, &Limits::default()));
    assert_eq!(path, "lexicon.json");
    assert!(detail.contains("invalid entry id"));
}

#[test]
fn manifest_last_order_is_still_valid() {
    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.order(WriteOrder::ManifestLast);
    assert!(stage(&builder, &dir, &Limits::default()).is_ok());
}

#[test]
fn rejects_invalid_and_repeated_aliases() {
    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.json(
        "lexicon.json",
        &json!({"entries": [
            {"kind": "word", "id": "park", "lang": "en", "headword": "park",
             "translations": {"ru": ["парк"]}, "aliases": ["Bad"]}
        ]}),
    );
    let (path, detail) = bad_content(stage_err(&builder, &dir, &Limits::default()));
    assert_eq!(path, "lexicon.json");
    assert!(detail.contains("invalid alias"));

    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.json(
        "lexicon.json",
        &json!({"entries": [
            {"kind": "word", "id": "park", "lang": "en", "headword": "park",
             "translations": {"ru": ["парк"]}, "aliases": ["old"]},
            {"kind": "word", "id": "tree", "lang": "en", "headword": "tree",
             "translations": {"ru": ["дерево"]}, "aliases": ["old"]}
        ]}),
    );
    let (path, detail) = bad_content(stage_err(&builder, &dir, &Limits::default()));
    assert_eq!(path, "lexicon.json");
    assert!(detail.contains("duplicate alias"));
}

#[test]
fn rejects_duplicate_lesson_ids_and_mismatched_exam_files() {
    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.manifest()["lessons"] = json!([
        {"id": "park", "title": {"ru": "Парк"}, "file": "lessons/park.json"},
        {"id": "park", "title": {"ru": "Парк"}, "file": "lessons/park.json"}
    ]);
    assert!(
        bad_manifest(stage_err(&builder, &dir, &Limits::default())).contains("duplicate lesson")
    );

    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.manifest()["exams"][0]["file"] = json!("exams/other.json");
    assert!(bad_manifest(stage_err(&builder, &dir, &Limits::default())).contains("exam"));
}

#[test]
fn rejects_lexicon_declared_but_missing_from_archive() {
    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.remove_file("lexicon.json");
    override_files(&mut builder, |files| {
        files.insert("lexicon.json".to_owned(), sha256_tag(b"missing"));
    });
    assert_eq!(
        integrity_issue(stage_err(&builder, &dir, &Limits::default())),
        ("lexicon.json".to_owned(), IntegrityIssue::MissingFile)
    );
}

#[test]
fn rejects_invalid_course_id_and_version() {
    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.manifest()["id"] = json!("example");
    assert!(bad_manifest(stage_err(&builder, &dir, &Limits::default())).contains("course id"));

    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.manifest()["version"] = json!("1.0");
    assert!(bad_manifest(stage_err(&builder, &dir, &Limits::default())).contains("version"));
}

#[test]
fn check_app_version_compares_only_core_numbers() {
    assert!(check_app_version("0.1.0", "0.1.0-alpha.1").is_ok());
    assert!(check_app_version("0.1.0-alpha.3", "0.1.0").is_ok());
    assert!(check_app_version("0.1.0", "0.1.0").is_ok());
    match check_app_version("0.2.0", "0.1.9") {
        Err(ImportError::AppTooOld { required, current }) => {
            assert_eq!((required.as_str(), current.as_str()), ("0.2.0", "0.1.9"));
        }
        other => panic!("expected AppTooOld, got {other:?}"),
    }
}

#[test]
fn check_app_version_rejects_invalid_versions() {
    assert!(matches!(
        check_app_version("bad", "0.1.0"),
        Err(ImportError::BadManifest(_))
    ));
    assert!(matches!(
        check_app_version("0.1.0", "bad"),
        Err(ImportError::BadManifest(_))
    ));
}

#[test]
fn check_upgrade_installs_when_absent_or_removed() {
    let incoming = manifest("1.0.0", "sha256:aaaa");
    assert_eq!(
        check_upgrade(None, &incoming).expect("install"),
        UpgradeKind::Install
    );
    let removed = installed("2.0.0", "sha256:bbbb", CourseStatus::Removed);
    assert_eq!(
        check_upgrade(Some(&removed), &incoming).expect("install"),
        UpgradeKind::Install
    );
}

#[test]
fn check_upgrade_unchanged_for_same_content_hash() {
    let installed_course = installed("2.0.0", "sha256:aaaa", CourseStatus::Installed);
    let incoming = manifest("1.0.0", "sha256:aaaa");
    assert_eq!(
        check_upgrade(Some(&installed_course), &incoming).expect("unchanged"),
        UpgradeKind::Unchanged
    );
}

#[test]
fn check_upgrade_detects_downgrade_and_update() {
    let installed_course = installed("1.2.0", "sha256:aaaa", CourseStatus::Installed);
    let incoming = manifest("1.1.0", "sha256:bbbb");
    match check_upgrade(Some(&installed_course), &incoming) {
        Err(ImportError::Downgrade {
            installed,
            incoming,
        }) => {
            assert_eq!((installed.as_str(), incoming.as_str()), ("1.2.0", "1.1.0"));
        }
        other => panic!("expected Downgrade, got {other:?}"),
    }

    let newer = manifest("1.3.0", "sha256:cccc");
    assert_eq!(
        check_upgrade(Some(&installed_course), &newer).expect("update"),
        UpgradeKind::Update
    );
    let rebuild = manifest("1.2.0", "sha256:dddd");
    assert_eq!(
        check_upgrade(Some(&installed_course), &rebuild).expect("rebuild"),
        UpgradeKind::Update
    );
}

#[test]
fn check_upgrade_rejects_invalid_versions() {
    let installed_course = installed("not-semver", "sha256:aaaa", CourseStatus::Installed);
    let incoming = manifest("1.0.0", "sha256:bbbb");
    assert!(matches!(
        check_upgrade(Some(&installed_course), &incoming),
        Err(ImportError::BadManifest(_))
    ));

    let installed_course = installed("1.0.0", "sha256:aaaa", CourseStatus::Installed);
    let incoming = manifest("bad", "sha256:bbbb");
    assert!(matches!(
        check_upgrade(Some(&installed_course), &incoming),
        Err(ImportError::BadManifest(_))
    ));
}

#[test]
fn rejects_lesson_id_that_is_a_reserved_windows_name() {
    let dir = TempDir::new();
    let mut builder = PackageBuilder::new();
    builder.manifest()["lessons"][0]["id"] = serde_json::json!("con");
    builder.manifest()["lessons"][0]["file"] = serde_json::json!("lessons/con.json");
    let detail = bad_manifest(stage_err(&builder, &dir, &Limits::default()));
    assert!(detail.contains("reserved Windows name"), "{detail}");
    assert_staging_empty(&dir);
}
