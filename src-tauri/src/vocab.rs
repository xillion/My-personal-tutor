//! Склейка словаря ученика с курсами: элемент установленного курса → медиа профиля →
//! `Vocab::add_from_course` (ADR-32 п. 4, 6).
//!
//! Медиа копируются до транзакции БД и не под замком БД; после `AlreadyPresent`/`Merged`
//! профиль чистится по [`mpt_storage::Vocab::referenced_media`]. IPC-обёртки — T-402.

use std::path::Path;
use std::sync::Mutex;

use mpt_core::clock::Clock;
use mpt_core::model::{LexiconEntry, VocabAddOutcome, VocabAdded};
use mpt_storage::{CourseEntryAdd, Db, EntryMedia, StorageError};
use uuid::Uuid;

use crate::error::{AppError, AppErrorCode};
use crate::library::lock_db;
use crate::vocab_media::ProfileMedia;

/// Элемент установленного курса → медиа в профиль → `Vocab::add_from_course`.
///
/// `uid` — `<course_id>/<entry_id>`. Замок БД не удерживается во время копирования медиа.
///
/// # Errors
///
/// `app.invalid_argument` — не каноничный `profile_id`; `db.not_found` (`entity:
/// "content_item"`, курс `removed` или элемент `retired`); `db.*`; `app.internal` — ошибка ФС.
pub fn add_from_course(
    db: &Mutex<Db>,
    clock: &dyn Clock,
    media: &ProfileMedia,
    profile_id: &str,
    uid: &str,
    lesson_id: Option<&str>,
) -> Result<VocabAdded, AppError> {
    check_profile_id(profile_id)?;

    let (course, entry) = {
        let guard = lock_db(db);
        guard
            .courses()
            .active_entry(uid)?
            .ok_or_else(|| StorageError::NotFound {
                entity: "content_item",
                id: uid.to_owned(),
            })?
    };

    let install_path = Path::new(&course.install_path);
    let (audio_path, image_path) = entry_media_paths(&entry);
    let audio = audio_path
        .map(|path| media.import(profile_id, &install_path.join(path)))
        .transpose()?;
    let image = image_path
        .map(|path| media.import(profile_id, &install_path.join(path)))
        .transpose()?;

    let headword = entry.display_headword(&course.manifest.content_lang, &course.manifest.ui_lang);
    let entry_media = EntryMedia {
        audio: audio.as_deref(),
        image: image.as_deref(),
    };

    let (added, keep) = {
        let guard = lock_db(db);
        let added = guard.vocab().add_from_course(
            &CourseEntryAdd {
                profile_id,
                course_id: &course.manifest.id,
                lesson_id,
                entry: &entry,
                headword: &headword,
                media: entry_media,
            },
            clock,
        )?;
        let keep = match added.outcome {
            VocabAddOutcome::AlreadyPresent | VocabAddOutcome::Merged => {
                Some(guard.vocab().referenced_media(profile_id)?)
            }
            VocabAddOutcome::Created => None,
        };
        (added, keep)
    };

    if let Some(keep) = keep {
        let removed = media.gc(profile_id, &keep);
        tracing::debug!(profile_id, removed, "profile media swept after vocab add");
    }
    Ok(added)
}

/// Очистка медиа всех профилей при запуске. Ошибки чтения БД/ФС пишутся в лог, запуск не
/// прерывается.
pub fn sweep_media(db: &Db, media: &ProfileMedia) {
    for profile_id in media.profile_ids() {
        let keep = match db.vocab().referenced_media(&profile_id) {
            Ok(keep) => keep,
            Err(err) => {
                tracing::warn!(
                    profile_id,
                    error = %err,
                    "failed to read referenced profile media; skipping profile"
                );
                continue;
            }
        };
        let removed = media.gc(&profile_id, &keep);
        if removed > 0 {
            tracing::debug!(profile_id, removed, "profile media swept at startup");
        }
    }
}

/// Проверка каноничного UUID профиля (защита пути `profiles/<id>/media`).
fn check_profile_id(profile_id: &str) -> Result<(), AppError> {
    if Uuid::parse_str(profile_id).is_ok_and(|uuid| uuid.to_string() == profile_id) {
        Ok(())
    } else {
        Err(AppError::new(
            AppErrorCode::InvalidArgument,
            "profile id must be a canonical UUID",
        )
        .with_details(serde_json::json!({ "field": "profile_id" })))
    }
}

/// Пути `audio`/`image` элемента относительно `install_path`.
fn entry_media_paths(entry: &LexiconEntry) -> (Option<&str>, Option<&str>) {
    match entry {
        LexiconEntry::Word(word) => (word.audio.as_deref(), word.image.as_deref()),
        LexiconEntry::Phrase(phrase) => (phrase.audio.as_deref(), phrase.image.as_deref()),
        LexiconEntry::Term(term) => (None, term.image.as_deref()),
        _ => (None, None),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};

    use mpt_core::clock::FixedClock;
    use mpt_core::model::profile::{NewProfile, UiLevel};
    use mpt_core::model::{InstalledCourse, LexiconEntry, VocabAddOutcome};
    use mpt_importer::{CourseLayout, Limits};
    use mpt_storage::Db;
    use sha2::{Digest, Sha256};

    use super::*;
    use crate::error::AppErrorCode;
    use crate::library::{self, ImportReport};

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    /// Временный каталог под `temp_dir`, удаляемый на выходе (в том числе при панике).
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let count = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("mpt-vocab-{tag}-{}-{count}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    struct Context {
        // `dir` объявлен последним: каталог удаляется после закрытия БД.
        db: Mutex<Db>,
        clock: FixedClock,
        layout: CourseLayout,
        media: ProfileMedia,
        // Держит каталог живым до закрытия БД; напрямую не читается.
        _dir: TempDir,
    }

    impl Context {
        fn new(tag: &str) -> Self {
            let dir = TempDir::new(tag);
            let data_dir = dir.path().join("data");
            fs::create_dir_all(&data_dir).expect("create data dir");
            Self {
                db: Mutex::new(Db::open_in_memory().expect("open in-memory db")),
                clock: FixedClock::new(1_700_000_000_000),
                layout: CourseLayout::new(&data_dir),
                media: ProfileMedia::new(&data_dir),
                _dir: dir,
            }
        }

        fn fixture(name: &str) -> PathBuf {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../tests/e2e/fixtures/courses")
                .join(name)
        }

        fn import(&self, name: &str) -> ImportReport {
            library::import(
                &self.db,
                &self.clock,
                &self.layout,
                &Limits::default(),
                env!("CARGO_PKG_VERSION"),
                &Self::fixture(name),
                &mut |_| {},
            )
            .expect("import course")
        }

        fn profile(&self) -> String {
            let db = self.db.lock().expect("lock db");
            db.profiles()
                .create(
                    &NewProfile {
                        display_name: "Аня".to_owned(),
                        avatar: "fox".to_owned(),
                        ui_level: UiLevel::Middle,
                    },
                    &self.clock,
                )
                .expect("create profile")
                .id
        }

        fn active_entry(&self, uid: &str) -> Option<(InstalledCourse, LexiconEntry)> {
            let db = self.db.lock().expect("lock db");
            db.courses().active_entry(uid).expect("active entry")
        }

        fn add(
            &self,
            profile_id: &str,
            uid: &str,
            lesson_id: Option<&str>,
        ) -> Result<mpt_core::model::VocabAdded, AppError> {
            add_from_course(
                &self.db,
                &self.clock,
                &self.media,
                profile_id,
                uid,
                lesson_id,
            )
        }

        fn vocab_entry(&self, profile_id: &str, vocab_id: i64) -> mpt_core::model::VocabEntry {
            let db = self.db.lock().expect("lock db");
            db.vocab()
                .get(profile_id, vocab_id)
                .expect("get vocab entry")
        }
    }

    fn sha_name(bytes: &[u8], ext: &str) -> String {
        let digest = Sha256::digest(bytes);
        format!("{digest:x}.{ext}")
    }

    #[test]
    fn add_from_course_copies_audio_and_keeps_it_after_course_removed() {
        let ctx = Context::new("add-audio");
        let report = ctx.import("sample-en.mpt");
        let profile = ctx.profile();
        let uid = "dev.rnd-center.sample-en/cat";
        let (_, entry) = ctx.active_entry(uid).expect("active cat");
        let LexiconEntry::Word(word) = &entry else {
            panic!("cat must be a word");
        };
        let audio_rel = word.audio.clone().expect("cat has audio");
        let source = Path::new(&report.course.install_path).join(&audio_rel);
        let source_bytes = fs::read(&source).expect("read source audio");
        let expected = sha_name(&source_bytes, "m4a");

        let added = ctx
            .add(&profile, uid, Some("pets"))
            .expect("add from course");

        assert_eq!(added.outcome, VocabAddOutcome::Created);
        let stored = ctx.vocab_entry(&profile, added.vocab_id);
        assert_eq!(stored.audio.as_deref(), Some(expected.as_str()));
        assert_eq!(stored.image, None);
        assert_eq!(stored.headword, "cat");
        assert_eq!(
            stored.sources[0].lesson_id.as_deref(),
            Some("pets"),
            "lesson is recorded"
        );
        let media_path = ctx.media.dir(&profile).join(&expected);
        assert_eq!(
            ctx.media.read(&profile, &expected).expect("read media"),
            source_bytes
        );
        assert_eq!(fs::read(&media_path).expect("media file"), source_bytes);

        let again = ctx.add(&profile, uid, None).expect("repeat add");
        assert_eq!(again.outcome, VocabAddOutcome::AlreadyPresent);
        assert_eq!(again.vocab_id, added.vocab_id);
        assert!(media_path.is_file(), "gc keeps referenced audio");

        library::remove(&ctx.db, &ctx.clock, &ctx.layout, "dev.rnd-center.sample-en")
            .expect("remove course");
        assert!(!Path::new(&report.course.install_path).exists());
        assert!(media_path.is_file(), "course removal must not delete media");
        assert_eq!(
            ctx.media
                .read(&profile, &expected)
                .expect("read after remove"),
            source_bytes
        );
        let stored = ctx.vocab_entry(&profile, added.vocab_id);
        assert_eq!(stored.audio.as_deref(), Some(expected.as_str()));
    }

    #[test]
    fn add_from_course_unknown_or_removed_course_is_not_found() {
        let ctx = Context::new("add-not-found");
        ctx.import("sample-en.mpt");
        let profile = ctx.profile();

        let err = ctx
            .add(&profile, "dev.rnd-center.sample-en/missing", None)
            .expect_err("unknown entry must fail");
        assert_eq!(err.code, AppErrorCode::DbNotFound);
        assert_eq!(
            err.details,
            Some(serde_json::json!({
                "entity": "content_item",
                "id": "dev.rnd-center.sample-en/missing"
            }))
        );

        library::remove(&ctx.db, &ctx.clock, &ctx.layout, "dev.rnd-center.sample-en")
            .expect("remove course");
        let err = ctx
            .add(&profile, "dev.rnd-center.sample-en/cat", None)
            .expect_err("removed course must fail");
        assert_eq!(err.code, AppErrorCode::DbNotFound);
    }

    #[test]
    fn add_from_course_rejects_non_canonical_profile_id() {
        let ctx = Context::new("add-bad-profile");
        let err = ctx
            .add("../escape", "dev.rnd-center.sample-en/cat", None)
            .expect_err("bad profile must fail");
        assert_eq!(err.code, AppErrorCode::InvalidArgument);
        assert_eq!(
            err.details,
            Some(serde_json::json!({ "field": "profile_id" }))
        );
    }

    #[test]
    fn sweep_media_removes_orphans_for_every_profile() {
        let ctx = Context::new("sweep");
        ctx.import("sample-en.mpt");
        let profile = ctx.profile();
        let added = ctx
            .add(&profile, "dev.rnd-center.sample-en/cat", Some("pets"))
            .expect("add from course");
        let stored = ctx.vocab_entry(&profile, added.vocab_id);
        let referenced = stored.audio.expect("audio name");
        let dir = ctx.media.dir(&profile);
        let orphan = format!("{}.png", "b".repeat(64));
        fs::write(dir.join(&orphan), b"orphan").expect("write orphan");
        fs::write(dir.join(".tmp-1"), b"tmp").expect("write temp");

        let other_profile = "00000000-0000-7000-8000-000000000002";
        let other_dir = ctx.media.dir(other_profile);
        fs::create_dir_all(&other_dir).expect("create other profile media");
        fs::write(other_dir.join(".tmp-2"), b"tmp").expect("write other temp");

        {
            let db = ctx.db.lock().expect("lock db");
            sweep_media(&db, &ctx.media);
        }

        assert!(dir.join(&referenced).is_file(), "referenced media survives");
        assert!(!dir.join(orphan).exists());
        assert!(!dir.join(".tmp-1").exists());
        assert!(!other_dir.join(".tmp-2").exists());
    }
}
