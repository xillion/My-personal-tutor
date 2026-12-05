#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Интеграционные тесты репозитория курсов: публичный API `Db::courses()`, статусы,
//! отчёты об установке и удалении. Сырой SQL к `vocab_entries`/`cards`/`lesson_progress` — в
//! `#[cfg(test)] mod tests` внутри `courses.rs` (публичного API этих таблиц пока нет).

use std::collections::BTreeMap;

use mpt_core::clock::FixedClock;
use mpt_core::model::{
    CompiledLexicon, CompilerInfo, CourseStatus, FormulaEntry, LessonRef, LexiconEntry, Manifest,
    TermEntry,
};
use mpt_storage::{CourseInstall, Db, InstallReport, StorageError};

const COURSE_ID: &str = "dev.rnd-center.sample-math";

fn lt(value: &str) -> BTreeMap<String, String> {
    BTreeMap::from([("ru".to_owned(), value.to_owned())])
}

fn manifest(id: &str, version: &str, lessons: &[&str], content_hash: &str) -> Manifest {
    Manifest {
        format_version: 1,
        id: id.to_owned(),
        version: version.to_owned(),
        title: lt("Математика"),
        subject: "math".to_owned(),
        content_lang: "ru".to_owned(),
        ui_lang: "ru".to_owned(),
        age: [8, 11],
        authors: Vec::new(),
        license: "CC-BY-4.0".to_owned(),
        tts_voices: Vec::new(),
        lessons: lessons
            .iter()
            .map(|lesson| LessonRef {
                id: (*lesson).to_owned(),
                title: lt(lesson),
                file: format!("lessons/{lesson}.json"),
            })
            .collect(),
        exams: Vec::new(),
        compiler: CompilerInfo {
            name: "mptc".to_owned(),
            version: "0.1.0".to_owned(),
        },
        min_app_version: "0.1.0".to_owned(),
        built_at: "2026-12-04T10:54:32Z".to_owned(),
        files: BTreeMap::new(),
        content_hash: content_hash.to_owned(),
        signature: None,
    }
}

fn term(id: &str) -> LexiconEntry {
    LexiconEntry::Term(TermEntry {
        id: id.to_owned(),
        headword: lt(id),
        symbol: None,
        unit: None,
        definition: lt("определение"),
        image: None,
        aliases: Vec::new(),
        cards: None,
    })
}

fn formula(id: &str) -> LexiconEntry {
    LexiconEntry::Formula(FormulaEntry {
        id: id.to_owned(),
        headword: lt(id),
        latex: "\\frac{a}{b}".to_owned(),
        parts: BTreeMap::new(),
        definition: Some(lt("формула")),
        aliases: Vec::new(),
        cards: None,
    })
}

fn lexicon(entries: Vec<LexiconEntry>) -> CompiledLexicon {
    CompiledLexicon {
        entries,
        rules: Vec::new(),
    }
}

fn base_manifest() -> Manifest {
    manifest(COURSE_ID, "0.1.0", &["fractions", "compare"], "sha256:v1")
}

fn base_lexicon() -> CompiledLexicon {
    lexicon(vec![term("whole"), term("part")])
}

fn install_path(course_id: &str) -> String {
    format!("/data/courses/{course_id}/0.1.0-abc123abc123")
}

fn install(
    db: &Db,
    clock: &FixedClock,
    manifest: &Manifest,
    lexicon: &CompiledLexicon,
) -> InstallReport {
    let path = install_path(&manifest.id);
    db.courses()
        .install(
            &CourseInstall {
                manifest,
                lexicon,
                install_path: &path,
            },
            clock,
        )
        .expect("install course")
}

#[test]
fn first_install_reports_new_course_and_round_trips_manifest() {
    let db = Db::open_in_memory().expect("open db");
    let clock = FixedClock::new(1_000);
    let manifest = manifest(COURSE_ID, "0.1.0", &["fractions", "compare"], "sha256:v1");
    let lexicon = lexicon(vec![term("whole"), formula("fraction-notation")]);

    let report = install(&db, &clock, &manifest, &lexicon);

    assert_eq!(report.previous, None);
    assert_eq!(report.course.manifest, manifest);
    assert_eq!(report.course.install_path, install_path(COURSE_ID));
    assert_eq!(report.course.status, CourseStatus::Installed);
    assert_eq!(report.course.installed_at_ms, 1_000);
    assert_eq!(report.course.updated_at_ms, 1_000);
    assert_eq!(report.retired_items, 0);
    assert_eq!(report.retired_lessons, 0);
    assert_eq!(report.aliased_items, 0);

    let stored = db
        .courses()
        .get(COURSE_ID)
        .expect("get course")
        .expect("course exists");
    assert_eq!(stored, report.course);
    assert_eq!(db.courses().list().expect("list"), vec![report.course]);
}

#[test]
fn repeat_install_keeps_installed_at_and_zero_counters() {
    let db = Db::open_in_memory().expect("open db");
    let clock = FixedClock::new(1_000);
    let manifest = base_manifest();
    let lexicon = base_lexicon();
    let first = install(&db, &clock, &manifest, &lexicon);

    clock.set(2_000);
    let second = install(&db, &clock, &manifest, &lexicon);

    assert_eq!(second.previous, Some(first.course));
    assert_eq!(second.retired_items, 0);
    assert_eq!(second.retired_lessons, 0);
    assert_eq!(second.aliased_items, 0);
    assert_eq!(second.course.installed_at_ms, 1_000);
    assert_eq!(second.course.updated_at_ms, 2_000);
    assert_eq!(db.courses().list().expect("list"), vec![second.course]);
}

#[test]
fn update_retires_missing_item_and_lesson_counts() {
    let db = Db::open_in_memory().expect("open db");
    let clock = FixedClock::new(1_000);
    let manifest_v1 = base_manifest();
    let lexicon_v1 = base_lexicon();
    install(&db, &clock, &manifest_v1, &lexicon_v1);

    clock.set(2_000);
    let manifest_v2 = manifest(COURSE_ID, "0.2.0", &["compare"], "sha256:v2");
    let lexicon_v2 = lexicon(vec![term("part")]);
    let report = install(&db, &clock, &manifest_v2, &lexicon_v2);

    assert_eq!(
        report
            .previous
            .as_ref()
            .map(|course| course.manifest.version.as_str()),
        Some("0.1.0")
    );
    assert_eq!(report.course.manifest.version, "0.2.0");
    assert_eq!(report.retired_items, 1);
    assert_eq!(report.retired_lessons, 1);
    assert_eq!(report.aliased_items, 0);
    assert_eq!(report.course.installed_at_ms, 1_000);
    assert_eq!(report.course.updated_at_ms, 2_000);
}

#[test]
fn remove_marks_course_removed_and_hides_it_from_list() {
    let db = Db::open_in_memory().expect("open db");
    let clock = FixedClock::new(1_000);
    let manifest = base_manifest();
    let lexicon = base_lexicon();
    let installed = install(&db, &clock, &manifest, &lexicon);

    clock.set(2_000);
    let removed = db
        .courses()
        .remove(COURSE_ID, &clock)
        .expect("remove course");
    assert_eq!(removed, installed.course);
    assert_eq!(removed.status, CourseStatus::Installed);
    assert_eq!(removed.install_path, install_path(COURSE_ID));

    let stored = db
        .courses()
        .get(COURSE_ID)
        .expect("get course")
        .expect("course row");
    assert_eq!(stored.status, CourseStatus::Removed);
    assert_eq!(stored.installed_at_ms, 1_000);
    assert_eq!(stored.updated_at_ms, 2_000);
    assert_eq!(stored.install_path, install_path(COURSE_ID));
    assert!(db.courses().list().expect("list").is_empty());
}

#[test]
fn second_remove_returns_not_found() {
    let db = Db::open_in_memory().expect("open db");
    let clock = FixedClock::new(1_000);
    let manifest = base_manifest();
    let lexicon = base_lexicon();
    install(&db, &clock, &manifest, &lexicon);

    clock.set(2_000);
    db.courses()
        .remove(COURSE_ID, &clock)
        .expect("first remove");
    let error = db
        .courses()
        .remove(COURSE_ID, &clock)
        .expect_err("second remove must fail");
    assert!(matches!(
        error,
        StorageError::NotFound {
            entity: "course",
            ref id,
        } if id == COURSE_ID
    ));
}

#[test]
fn reinstall_after_remove_preserves_installed_at() {
    let db = Db::open_in_memory().expect("open db");
    let clock = FixedClock::new(1_000);
    let manifest = base_manifest();
    let lexicon = base_lexicon();
    install(&db, &clock, &manifest, &lexicon);

    clock.set(2_000);
    db.courses()
        .remove(COURSE_ID, &clock)
        .expect("remove course");

    clock.set(3_000);
    let report = install(&db, &clock, &manifest, &lexicon);
    assert_eq!(
        report.previous.as_ref().map(|course| course.status),
        Some(CourseStatus::Removed)
    );
    assert_eq!(report.course.status, CourseStatus::Installed);
    assert_eq!(report.course.installed_at_ms, 1_000);
    assert_eq!(report.course.updated_at_ms, 3_000);
    assert_eq!(report.retired_items, 0);
    assert_eq!(report.retired_lessons, 0);
    assert_eq!(db.courses().list().expect("list").len(), 1);
}

#[test]
fn list_orders_by_installed_at_then_id() {
    let db = Db::open_in_memory().expect("open db");
    let clock = FixedClock::new(100);
    let lexicon = base_lexicon();

    let z = manifest("dev.rnd-center.z", "0.1.0", &["l"], "sha256:z");
    let a = manifest("dev.rnd-center.a", "0.1.0", &["l"], "sha256:a");
    install(&db, &clock, &z, &lexicon);
    install(&db, &clock, &a, &lexicon);

    clock.set(50);
    let m = manifest("dev.rnd-center.m", "0.1.0", &["l"], "sha256:m");
    install(&db, &clock, &m, &lexicon);

    let ids: Vec<String> = db
        .courses()
        .list()
        .expect("list")
        .into_iter()
        .map(|course| course.manifest.id)
        .collect();
    assert_eq!(
        ids,
        vec![
            "dev.rnd-center.m".to_owned(),
            "dev.rnd-center.a".to_owned(),
            "dev.rnd-center.z".to_owned(),
        ]
    );
}

#[test]
fn get_missing_course_returns_none() {
    let db = Db::open_in_memory().expect("open db");
    assert_eq!(
        db.courses().get("dev.rnd-center.missing").expect("get"),
        None
    );
}
