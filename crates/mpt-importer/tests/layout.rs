#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use mpt_importer::{
    ActivatedInstall, CourseLayout, ImportError, Limits, StagedPackage, SweepReport,
    remove_install_dir, stage_package, sweep,
};
use support::{TempDir, fixture};

fn stage(dir: &TempDir) -> StagedPackage {
    stage_package(
        &fixture("sample-math.mpt"),
        &dir.layout(),
        &Limits::default(),
        "0.1.0-alpha.1",
        &mut |_| {},
    )
    .expect("sample-math must stage")
}

fn install_target(dir: &TempDir, staged: &StagedPackage) -> PathBuf {
    let manifest = staged.manifest();
    dir.layout()
        .install_dir(&manifest.id, &manifest.version, &manifest.content_hash)
}

fn activate(dir: &TempDir) -> (ActivatedInstall, PathBuf) {
    let staged = stage(dir);
    let target = install_target(dir, &staged);
    let activated = staged.activate(&dir.layout()).expect("activate");
    assert_eq!(activated.path(), target);
    (activated, target)
}

fn assert_staging_empty(dir: &TempDir) {
    match fs::read_dir(dir.layout().staging_dir()) {
        Ok(mut entries) => assert!(
            entries.next().is_none(),
            "staging dir must be empty after activate/error"
        ),
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => panic!("read staging dir: {err}"),
    }
}

#[test]
fn install_dir_uses_version_and_first_twelve_hash_chars() {
    let layout = CourseLayout::new(Path::new("data"));
    assert_eq!(
        layout.install_dir(
            "dev.rnd-center.sample-math",
            "0.1.0",
            "sha256:abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789",
        ),
        Path::new("data")
            .join("courses")
            .join("dev.rnd-center.sample-math")
            .join("0.1.0-abcdef012345")
    );
}

#[test]
fn install_dir_accepts_short_hash_without_panicking() {
    let layout = CourseLayout::new(Path::new("data"));
    assert_eq!(
        layout.install_dir("a.b", "1.0.0", "sha256:abc"),
        Path::new("data/courses/a.b/1.0.0-abc")
    );
    assert_eq!(
        layout.install_dir("a.b", "1.0.0", "sha256:"),
        Path::new("data/courses/a.b/1.0.0-")
    );
}

#[test]
fn activate_moves_staging_dir_to_install_dir() {
    let dir = TempDir::new();
    let staged = stage(&dir);
    let target = install_target(&dir, &staged);
    let staging = staged.staging_dir().to_path_buf();

    let activated = staged.activate(&dir.layout()).expect("activate");

    assert_eq!(activated.path(), target);
    assert!(target.join("lexicon.json").is_file());
    assert!(!staging.exists());
    assert_staging_empty(&dir);
}

#[test]
fn activate_replaces_existing_install_dir() {
    let dir = TempDir::new();
    let staged = stage(&dir);
    let target = install_target(&dir, &staged);
    fs::create_dir_all(&target).expect("create stale install");
    fs::write(target.join("junk.txt"), b"junk").expect("write junk");

    let activated = staged.activate(&dir.layout()).expect("activate");

    assert_eq!(activated.path(), target);
    assert!(!target.join("junk.txt").exists());
    assert!(target.join("lexicon.json").is_file());
    assert_staging_empty(&dir);
}

#[test]
fn activate_failure_removes_staging_dir() {
    let dir = TempDir::new();
    let staged = stage(&dir);
    let target = install_target(&dir, &staged);
    let course_dir = target.parent().expect("course dir");
    fs::create_dir_all(dir.layout().courses_dir()).expect("create courses dir");
    fs::write(course_dir, b"not a directory").expect("block course dir");

    let err = staged
        .activate(&dir.layout())
        .expect_err("activate must fail");

    match err {
        ImportError::Io { context, .. } => assert_eq!(context, "rename_install"),
        other => panic!("expected Io, got {other:?}"),
    }
    assert!(course_dir.is_file());
    assert_staging_empty(&dir);
}

#[test]
fn dropping_staged_package_removes_staging_dir() {
    let dir = TempDir::new();
    let staged = stage(&dir);
    let staging = staged.staging_dir().to_path_buf();
    assert!(staging.is_dir());

    drop(staged);

    assert!(!staging.exists());
    assert_staging_empty(&dir);
}

#[test]
fn commit_removes_previous_install_and_empty_course_dir() {
    let dir = TempDir::new();
    let old = dir
        .layout()
        .courses_dir()
        .join("old.course")
        .join("0.9.0-abc");
    fs::create_dir_all(&old).expect("create old install");
    fs::write(old.join("lexicon.json"), b"{}").expect("write old file");
    let old_course_dir = old.parent().expect("old course dir").to_path_buf();

    let (activated, target) = activate(&dir);
    activated.commit(&dir.layout(), Some(old.as_path()));

    assert!(!old.exists());
    assert!(!old_course_dir.exists());
    assert!(target.join("lexicon.json").is_file());
}

#[test]
fn commit_keeps_new_install_when_previous_is_the_same_path() {
    let dir = TempDir::new();
    let (activated, target) = activate(&dir);

    activated.commit(&dir.layout(), Some(target.as_path()));

    assert!(target.join("lexicon.json").is_file());
}

#[test]
fn commit_does_not_touch_paths_outside_courses_dir() {
    let dir = TempDir::new();
    let outside = dir.path().join("outside");
    fs::create_dir_all(&outside).expect("create outside");
    fs::write(outside.join("keep.txt"), b"keep").expect("write outside file");

    let (activated, target) = activate(&dir);
    activated.commit(&dir.layout(), Some(outside.as_path()));

    assert!(outside.join("keep.txt").is_file());
    assert!(target.join("lexicon.json").is_file());
}

#[test]
fn commit_does_not_follow_parent_components_out_of_courses_dir() {
    let dir = TempDir::new();
    let outside = dir.path().join("outside");
    fs::create_dir_all(&outside).expect("create outside");
    fs::write(outside.join("keep.txt"), b"keep").expect("write outside file");
    // `courses/../outside` проходит `starts_with(courses)`, но содержит `..`.
    let sneaky = dir.layout().courses_dir().join("..").join("outside");

    let (activated, target) = activate(&dir);
    activated.commit(&dir.layout(), Some(sneaky.as_path()));

    assert!(outside.join("keep.txt").is_file());
    assert!(target.join("lexicon.json").is_file());
}

#[test]
fn rollback_removes_install_and_is_ok_when_already_missing() {
    let dir = TempDir::new();
    let (activated, target) = activate(&dir);
    activated.rollback().expect("rollback");
    assert!(!target.exists());

    let (activated, target) = activate(&dir);
    fs::remove_dir_all(&target).expect("remove target before rollback");
    activated.rollback().expect("rollback of missing dir is ok");
}

#[test]
fn sweep_removes_staging_and_stale_installs_but_keeps_spike_and_keep() {
    let dir = TempDir::new();
    let layout = dir.layout();
    let courses = layout.courses_dir();

    fs::create_dir_all(courses.join("_spike")).expect("create spike dir");
    fs::write(courses.join("_spike/speech.m4a"), b"audio").expect("write spike file");
    fs::write(courses.join("README.txt"), b"readme").expect("write root file");

    let course_dir = courses.join("a.b");
    let stale = course_dir.join("1.0.0-x");
    fs::create_dir_all(&stale).expect("create stale install");
    fs::write(stale.join("lexicon.json"), b"{}").expect("write stale file");
    let kept = course_dir.join("2.0.0-y");
    fs::create_dir_all(&kept).expect("create kept install");
    fs::write(kept.join("lexicon.json"), b"{}").expect("write kept file");
    fs::write(course_dir.join("notes.txt"), b"notes").expect("write course file");

    let staging_leftover = layout.staging_dir().join("leftover");
    fs::create_dir_all(&staging_leftover).expect("create staging leftover");
    fs::write(staging_leftover.join("junk"), b"junk").expect("write staging file");
    let staging_file = layout.staging_dir().join("junk.txt");
    fs::write(&staging_file, b"junk").expect("write staging file");

    let report = sweep(&layout, std::slice::from_ref(&kept));

    assert!(!stale.exists());
    assert!(kept.join("lexicon.json").is_file());
    assert!(courses.join("_spike/speech.m4a").is_file());
    assert!(courses.join("README.txt").is_file());
    assert!(course_dir.join("notes.txt").is_file());
    assert!(!staging_leftover.exists());
    assert!(!staging_file.exists());
    assert_staging_empty(&dir);
    assert!(report.failed.is_empty());
    assert!(report.removed.contains(&stale));
    assert!(report.removed.contains(&staging_leftover));
    assert!(report.removed.is_sorted());
}

#[test]
fn sweep_removes_empty_course_dir_and_missing_roots_report_nothing() {
    let dir = TempDir::new();
    let layout = dir.layout();

    assert_eq!(sweep(&layout, &[]), SweepReport::default());

    let empty = layout.courses_dir().join("empty.course");
    fs::create_dir_all(&empty).expect("create empty course dir");
    let report = sweep(&layout, &[]);

    assert!(!empty.exists());
    assert_eq!(report.removed, vec![empty]);
    assert!(report.failed.is_empty());
}

#[cfg(unix)]
#[test]
fn sweep_removes_symlinks_without_touching_targets() {
    use std::os::unix::fs::symlink;

    let dir = TempDir::new();
    let layout = dir.layout();
    let outside = dir.path().join("outside");
    fs::create_dir_all(&outside).expect("create outside");
    fs::write(outside.join("keep.txt"), b"keep").expect("write outside file");

    let course_dir = layout.courses_dir().join("a.b");
    fs::create_dir_all(&course_dir).expect("create course dir");
    let link = course_dir.join("1.0.0-x");
    symlink(&outside, &link).expect("create install symlink");

    fs::create_dir_all(layout.staging_dir()).expect("create staging");
    let staging_link = layout.staging_dir().join("leftover");
    symlink(&outside, &staging_link).expect("create staging symlink");

    let report = sweep(&layout, &[]);

    assert!(fs::symlink_metadata(&link).is_err());
    assert!(fs::symlink_metadata(&staging_link).is_err());
    assert!(outside.join("keep.txt").is_file());
    assert!(!course_dir.exists());
    assert!(report.failed.is_empty());
}

#[test]
fn remove_install_dir_removes_version_and_empty_course_dir() {
    let dir = TempDir::new();
    let layout = dir.layout();
    let install = layout.courses_dir().join("a.b").join("1.0.0-x");
    fs::create_dir_all(&install).expect("create install");
    fs::write(install.join("lexicon.json"), b"{}").expect("write install file");
    let course_dir = install.parent().expect("course dir").to_path_buf();

    remove_install_dir(&layout, &install).expect("remove install dir");

    assert!(!install.exists());
    assert!(!course_dir.exists());
}

#[test]
fn remove_install_dir_keeps_non_empty_course_dir() {
    let dir = TempDir::new();
    let layout = dir.layout();
    let install = layout.courses_dir().join("a.b").join("1.0.0-x");
    let kept = layout.courses_dir().join("a.b").join("2.0.0-y");
    fs::create_dir_all(&install).expect("create install");
    fs::create_dir_all(&kept).expect("create kept install");

    remove_install_dir(&layout, &install).expect("remove install dir");

    assert!(!install.exists());
    assert!(kept.is_dir());
}

#[test]
fn remove_install_dir_ignores_foreign_and_missing_paths() {
    let dir = TempDir::new();
    let layout = dir.layout();
    let outside = dir.path().join("outside");
    fs::create_dir_all(&outside).expect("create outside");
    fs::write(outside.join("keep.txt"), b"keep").expect("write outside file");

    remove_install_dir(&layout, &outside).expect("outside path is ignored");
    assert!(outside.join("keep.txt").is_file());

    let sneaky = layout.courses_dir().join("..").join("outside");
    remove_install_dir(&layout, &sneaky).expect("parent component is ignored");
    assert!(outside.join("keep.txt").is_file());

    let install = layout.courses_dir().join("a.b").join("1.0.0-x");
    fs::create_dir_all(&install).expect("create install");
    remove_install_dir(&layout, layout.courses_dir()).expect("courses root is ignored");
    assert!(install.is_dir());

    let missing = layout.courses_dir().join("a.b").join("2.0.0-y");
    remove_install_dir(&layout, &missing).expect("missing install dir is ok");
}
