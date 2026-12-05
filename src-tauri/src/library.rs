//! Библиотека курсов: склейка `mpt-importer` (файлы) и `mpt-storage` (БД) — ADR-31 п. 2, 7.
//!
//! Функции синхронные и блокирующие: команды вызывают их в `spawn_blocking` под замком
//! библиотеки (один импорт или удаление за раз). Замок БД берётся только на чтение строки
//! курса и на транзакцию установки, не на распаковку. IPC-обёртки — [`crate::commands::library`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use mpt_core::clock::Clock;
use mpt_core::model::{CourseStatus, InstalledCourse, LessonProgressStatus};
use mpt_importer::{
    CourseLayout, ImportPhase, ImportProgress, Limits, SweepReport, UpgradeKind, check_upgrade,
    remove_install_dir, stage_package,
};
use mpt_storage::{CourseInstall, Db};

use crate::error::AppError;
use crate::vocab_media::ProfileMedia;

/// Итог импорта.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportOutcome {
    /// Курса не было или он был удалён (прогресс восстановлен).
    Installed,
    /// Новая версия или пересборка той же версии.
    Updated,
    /// Тот же `content_hash` уже установлен: ничего не изменилось.
    Unchanged,
}

/// Результат [`import`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportReport {
    /// Курс после импорта.
    pub course: InstalledCourse,
    /// Что произошло.
    pub outcome: ImportOutcome,
    /// Элементы, ставшие `retired`.
    pub retired_items: u32,
    /// Уроки, ставшие `retired`.
    pub retired_lessons: u32,
}

/// Курс для экрана библиотеки: строка БД и статусы уроков профиля.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryEntry {
    /// Установленный курс.
    pub course: InstalledCourse,
    /// Статусы уроков (нет ключа — `New`).
    pub lesson_statuses: BTreeMap<String, LessonProgressStatus>,
}

/// Импорт пакета `src` (ADR-31 п. 2): `stage_package` → `check_upgrade` → `activate` →
/// `Courses::install` → синхронизация словаря → `commit` (ошибка БД → `rollback`). Прогресс:
/// этапы импортёра, затем `Installing`. Ошибка [`crate::vocab::sync_course`] только пишется в
/// лог.
///
/// # Errors
///
/// `import.*` из [`mpt_importer::ImportError`], `db.*`.
// Передаём зависимости и параметры импорта явно: команда собирает их из `AppState`, тесты —
// из временного каталога; группировать их в структуру ради лимита clippy не нужно.
#[allow(clippy::too_many_arguments)]
pub fn import(
    db: &Mutex<Db>,
    clock: &dyn Clock,
    layout: &CourseLayout,
    media: &ProfileMedia,
    limits: &Limits,
    app_version: &str,
    src: &Path,
    progress: &mut dyn FnMut(ImportProgress),
) -> Result<ImportReport, AppError> {
    let staged = stage_package(src, layout, limits, app_version, progress)?;

    // Решение по версии — под замком БД, но без распаковки: staged уже готов.
    let kind = {
        let guard = lock_db(db);
        let installed = guard.courses().get(staged.manifest().id.as_str())?;
        let kind = check_upgrade(installed.as_ref(), staged.manifest())?;
        match kind {
            UpgradeKind::Unchanged => match installed.as_ref() {
                Some(course) if Path::new(&course.install_path).is_dir() => {
                    return Ok(ImportReport {
                        course: course.clone(),
                        outcome: ImportOutcome::Unchanged,
                        retired_items: 0,
                        retired_lessons: 0,
                    });
                }
                // Строка есть, а каталога нет (сбой процесса): переустанавливаем.
                _ => UpgradeKind::Update,
            },
            other => other,
        }
    };

    progress(ImportProgress {
        phase: ImportPhase::Installing,
        done: 0,
        total: 0,
    });

    // `activate` поглощает staged, поэтому манифест и словарь нужны заранее.
    let manifest = staged.manifest().clone();
    let lexicon = staged.lexicon().clone();
    let active = staged.activate(layout)?;

    let installed = {
        let guard = lock_db(db);
        guard.courses().install(
            &CourseInstall {
                manifest: &manifest,
                lexicon: &lexicon,
                install_path: &active.path().to_string_lossy(),
            },
            clock,
        )
    };
    let report = match installed {
        Ok(report) => report,
        Err(err) => {
            if let Err(rollback) = active.rollback() {
                tracing::warn!(error = %rollback, "failed to roll back activated install dir");
            }
            return Err(err.into());
        }
    };

    // Словарь ученика синхронизируется после установки и до удаления прежней версии: ошибка
    // синхронизации не отменяет импорт (ADR-32 п. 4), запись останется до следующего обновления.
    if let Err(err) =
        crate::vocab::sync_course(db, clock, media, active.path(), &manifest, &lexicon)
    {
        tracing::warn!(
            course_id = %manifest.id,
            error = %err,
            "failed to sync vocabulary after course install"
        );
    }

    // Удаляем прежнюю версию только после успешной транзакции; у `Removed` каталога уже нет.
    let previous = report
        .previous
        .as_ref()
        .filter(|course| course.status == CourseStatus::Installed)
        .map(|course| PathBuf::from(&course.install_path));
    active.commit(layout, previous.as_deref());

    let outcome = match kind {
        UpgradeKind::Install => ImportOutcome::Installed,
        UpgradeKind::Update => ImportOutcome::Updated,
        UpgradeKind::Unchanged => ImportOutcome::Unchanged,
    };
    Ok(ImportReport {
        course: report.course,
        outcome,
        retired_items: report.retired_items,
        retired_lessons: report.retired_lessons,
    })
}

/// Установленные курсы со статусами уроков профиля `profile_id`.
///
/// # Errors
///
/// `db.*`.
pub fn list(db: &Db, profile_id: &str) -> Result<Vec<LibraryEntry>, AppError> {
    let mut entries = Vec::new();
    for course in db.courses().list()? {
        let lesson_statuses = db
            .courses()
            .lesson_statuses(profile_id, &course.manifest.id)?;
        entries.push(LibraryEntry {
            course,
            lesson_statuses,
        });
    }
    Ok(entries)
}

/// Удаление курса с сохранением прогресса: `Courses::remove`, затем `remove_install_dir`
/// (ошибка удаления файлов — в лог, не в результат; остаток уберёт [`sweep`]).
///
/// # Errors
///
/// `db.not_found` (`entity: "course"`), `db.*`.
pub fn remove(
    db: &Mutex<Db>,
    clock: &dyn Clock,
    layout: &CourseLayout,
    course_id: &str,
) -> Result<(), AppError> {
    let course = {
        let guard = lock_db(db);
        guard.courses().remove(course_id, clock)?
    };
    if let Err(err) = remove_install_dir(layout, Path::new(&course.install_path)) {
        tracing::warn!(
            path = %course.install_path,
            error = %err,
            "failed to remove course install dir"
        );
    }
    Ok(())
}

/// Уборка при запуске: `mpt_importer::sweep`, сохраняя каталоги версий установленных курсов.
/// Каталог строится из id, версии и `content_hash` строки БД, а не из сохранённого
/// `install_path`: тот же каталог данных бывает доступен под другим написанием пути
/// (`/home` и `/var/home`), а путь не в UTF-8 после `to_string_lossy` с диском не совпадёт.
///
/// # Errors
///
/// `db.*` (тогда уборка не выполняется).
pub fn sweep(db: &Db, layout: &CourseLayout) -> Result<SweepReport, AppError> {
    let keep: Vec<PathBuf> = db
        .courses()
        .list()?
        .iter()
        .map(|course| {
            let manifest = &course.manifest;
            layout.install_dir(&manifest.id, &manifest.version, &manifest.content_hash)
        })
        .collect();
    Ok(mpt_importer::sweep(layout, &keep))
}

/// Замок БД с восстановлением после паники (как в `AppState::with_db`).
pub(crate) fn lock_db(db: &Mutex<Db>) -> MutexGuard<'_, Db> {
    db.lock().unwrap_or_else(|poisoned: PoisonError<_>| {
        tracing::warn!("database mutex was poisoned by a panic; recovering");
        poisoned.into_inner()
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, Instant};

    use mpt_core::clock::FixedClock;
    use mpt_core::model::profile::{NewProfile, UiLevel};
    use mpt_core::model::{
        CompiledLexicon, CompilerInfo, LessonProgressStatus, LocalizedText, Manifest,
    };
    use mpt_storage::Db;

    use super::*;
    use crate::commands::library::{LessonStatusDto, LibraryCourseDto};
    use crate::error::AppErrorCode;

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    /// Временный каталог под `temp_dir`, удаляемый на выходе (в том числе при панике).
    struct TempDir(PathBuf);

    impl TempDir {
        fn path(&self) -> &Path {
            &self.0
        }

        fn new(tag: &str) -> Self {
            let count = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("mpt-library-{tag}-{}-{count}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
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
        dir: TempDir,
    }

    impl Context {
        fn new(tag: &str) -> Self {
            let dir = TempDir::new(tag);
            let data_dir = dir.path().join("data");
            fs::create_dir_all(&data_dir).expect("create data dir");
            Self {
                dir,
                db: Mutex::new(Db::open_in_memory().expect("open in-memory db")),
                clock: FixedClock::new(1_700_000_000_000),
                layout: CourseLayout::new(&data_dir),
                media: ProfileMedia::new(&data_dir),
            }
        }

        fn new_file(tag: &str) -> Self {
            let dir = TempDir::new(tag);
            let data_dir = dir.path().join("data");
            fs::create_dir_all(&data_dir).expect("create data dir");
            let db_path = dir.path().join("mpt.sqlite3");
            Self {
                dir,
                db: Mutex::new(Db::open(&db_path).expect("open file db")),
                clock: FixedClock::new(1_700_000_000_000),
                layout: CourseLayout::new(&data_dir),
                media: ProfileMedia::new(&data_dir),
            }
        }

        fn db_path(&self) -> PathBuf {
            self.dir.path().join("mpt.sqlite3")
        }

        fn fixture(&self, name: &str) -> PathBuf {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../tests/e2e/fixtures/courses")
                .join(name)
        }

        fn import(&self, name: &str) -> Result<ImportReport, AppError> {
            self.import_file(&self.fixture(name))
        }

        fn import_file(&self, src: &Path) -> Result<ImportReport, AppError> {
            import(
                &self.db,
                &self.clock,
                &self.layout,
                &self.media,
                &Limits::default(),
                env!("CARGO_PKG_VERSION"),
                src,
                &mut |_| {},
            )
        }

        fn staging_entries(&self) -> usize {
            match fs::read_dir(self.layout.staging_dir()) {
                Ok(entries) => entries.count(),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => 0,
                Err(err) => panic!("read staging dir: {err}"),
            }
        }

        fn course_dirs(&self, course_id: &str) -> Vec<PathBuf> {
            let path = self.layout.courses_dir().join(course_id);
            match fs::read_dir(path) {
                Ok(entries) => entries.map(|entry| entry.unwrap().path()).collect(),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                Err(err) => panic!("read course dir: {err}"),
            }
        }
    }

    fn manifest(id: &str, version: &str, content_hash: &str) -> Manifest {
        Manifest {
            format_version: 1,
            id: id.to_owned(),
            version: version.to_owned(),
            title: LocalizedText::from([("ru".to_owned(), "Старый курс".to_owned())]),
            subject: "english".to_owned(),
            content_lang: "en".to_owned(),
            ui_lang: "ru".to_owned(),
            age: [8, 11],
            authors: Vec::new(),
            license: "CC-BY-4.0".to_owned(),
            tts_voices: Vec::new(),
            lessons: Vec::new(),
            exams: Vec::new(),
            compiler: CompilerInfo {
                name: "mptc".to_owned(),
                version: "0.1.0-alpha.1".to_owned(),
            },
            min_app_version: "0.1.0".to_owned(),
            built_at: "2026-12-04T10:54:32Z".to_owned(),
            files: BTreeMap::new(),
            content_hash: content_hash.to_owned(),
            signature: None,
        }
    }

    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xffff_ffff_u32;
        for byte in bytes {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xedb8_8320 & mask);
            }
        }
        !crc
    }

    fn find(bytes: &[u8], needle: &[u8]) -> Option<usize> {
        bytes
            .windows(needle.len())
            .position(|window| window == needle)
    }

    fn u16_at(bytes: &[u8], offset: usize) -> usize {
        usize::from(u16::from_le_bytes(
            bytes[offset..offset + 2].try_into().expect("u16"),
        ))
    }

    fn u32_at(bytes: &[u8], offset: usize) -> usize {
        u32::from_le_bytes(bytes[offset..offset + 4].try_into().expect("u32")) as usize
    }

    /// Меняет один байт `Stored`-медиа и пересчитывает CRC в заголовках: пакет остаётся
    /// читаемым zip, но SHA-256 файла больше не совпадает с манифестом.
    fn corrupt_media_package(src: &Path, dst: &Path) -> String {
        let mut bytes = fs::read(src).expect("read package");
        let mut search = 0;
        let (central, local, name) = loop {
            let index = find(&bytes[search..], b"PK\x01\x02").expect("central directory entry");
            let offset = search + index;
            let name_len = u16_at(&bytes, offset + 28);
            let extra_len = u16_at(&bytes, offset + 30);
            let comment_len = u16_at(&bytes, offset + 32);
            let local = u32_at(&bytes, offset + 42);
            let name = String::from_utf8(bytes[offset + 46..offset + 46 + name_len].to_vec())
                .expect("utf-8 entry name");
            if name.starts_with("media/") {
                break (offset, local, name);
            }
            search = offset + 46 + name_len + extra_len + comment_len;
        };

        assert_eq!(
            u16::from_le_bytes(bytes[local + 8..local + 10].try_into().expect("method")),
            0,
            "media entry must be stored to patch it without recompressing"
        );
        let name_len = u16_at(&bytes, local + 26);
        let extra_len = u16_at(&bytes, local + 28);
        let data = local + 30 + name_len + extra_len;
        let size = u32_at(&bytes, local + 18);

        bytes[data] ^= 0x01;
        let crc = crc32(&bytes[data..data + size]);
        bytes[local + 14..local + 18].copy_from_slice(&crc.to_le_bytes());
        bytes[central + 16..central + 20].copy_from_slice(&crc.to_le_bytes());
        fs::write(dst, &bytes).expect("write corrupted package");
        name
    }

    #[test]
    fn imports_sample_en_under_two_seconds() {
        let ctx = Context::new("import-en");
        let started = Instant::now();
        let report = ctx.import("sample-en.mpt").expect("import sample-en");
        let elapsed = started.elapsed();

        assert!(
            elapsed < Duration::from_secs(2),
            "sample-en import took {elapsed:?}"
        );
        assert_eq!(report.outcome, ImportOutcome::Installed);
        assert_eq!(report.retired_items, 0);
        assert_eq!(report.retired_lessons, 0);
        assert_eq!(report.course.manifest.id, "dev.rnd-center.sample-en");
        assert_eq!(report.course.manifest.version, "0.1.0");

        let lesson_ids: Vec<&str> = report
            .course
            .manifest
            .lessons
            .iter()
            .map(|lesson| lesson.id.as_str())
            .collect();
        assert_eq!(lesson_ids, ["pets", "park"]);

        let expected = ctx.layout.install_dir(
            "dev.rnd-center.sample-en",
            "0.1.0",
            &report.course.manifest.content_hash,
        );
        assert_eq!(Path::new(&report.course.install_path), expected);
        assert!(expected.is_dir());
        assert_eq!(ctx.staging_entries(), 0, "staging must be empty");
    }

    #[test]
    fn repeat_import_is_unchanged_and_keeps_install_dir() {
        let ctx = Context::new("import-repeat");
        let first = ctx.import("sample-en.mpt").expect("first import");
        let install_dir = PathBuf::from(&first.course.install_path);
        let sentinel = install_dir.join("sentinel.txt");
        fs::write(&sentinel, b"untouched").expect("write sentinel");

        let second = ctx.import("sample-en.mpt").expect("second import");

        assert_eq!(second.outcome, ImportOutcome::Unchanged);
        assert_eq!(second.retired_items, 0);
        assert_eq!(second.retired_lessons, 0);
        assert_eq!(second.course, first.course);
        assert_eq!(second.course.install_path, first.course.install_path);
        assert!(sentinel.is_file(), "unchanged import must not touch files");
        assert_eq!(ctx.staging_entries(), 0);
    }

    #[test]
    fn unchanged_package_with_missing_install_dir_is_updated() {
        let ctx = Context::new("import-missing-dir");
        let first = ctx.import("sample-math.mpt").expect("first import");
        fs::remove_dir_all(&first.course.install_path).expect("remove install dir");

        let second = ctx.import("sample-math.mpt").expect("second import");

        assert_eq!(second.outcome, ImportOutcome::Updated);
        assert_eq!(second.course.install_path, first.course.install_path);
        assert!(Path::new(&second.course.install_path).is_dir());
        assert_eq!(ctx.staging_entries(), 0);
    }

    #[test]
    fn missing_package_maps_io_error_without_touching_courses() {
        let ctx = Context::new("import-missing");
        let missing = ctx.dir.path().join("missing.mpt");

        let err = ctx
            .import_file(&missing)
            .expect_err("missing package must fail");

        assert_eq!(err.code, AppErrorCode::ImportIoFailed);
        assert_eq!(
            err.details,
            Some(serde_json::json!({ "context": "open_package", "kind": "not_found" }))
        );
        assert!(!ctx.layout.courses_dir().exists());
        assert_eq!(ctx.staging_entries(), 0);
    }

    #[test]
    fn corrupted_package_reports_integrity_and_leaves_courses_empty() {
        let ctx = Context::new("import-integrity");
        let broken = ctx.dir.path().join("broken.mpt");
        let path = corrupt_media_package(&ctx.fixture("sample-en.mpt"), &broken);

        let err = ctx
            .import_file(&broken)
            .expect_err("broken package must fail");

        assert_eq!(err.code, AppErrorCode::ImportIntegrity);
        assert_eq!(
            err.details,
            Some(serde_json::json!({ "path": path, "issue": "hash_mismatch" }))
        );
        assert!(
            !ctx.layout.courses_dir().exists(),
            "failed import must not create courses files"
        );
        assert_eq!(ctx.staging_entries(), 0);
    }

    #[test]
    fn db_install_error_rolls_back_new_dir_and_keeps_previous_version() {
        let ctx = Context::new_file("import-rollback");
        let old_manifest = manifest("dev.rnd-center.sample-en", "0.0.9", "sha256:old");
        let old_dir = ctx
            .layout
            .install_dir("dev.rnd-center.sample-en", "0.0.9", "sha256:old");
        fs::create_dir_all(&old_dir).expect("create old dir");
        fs::write(old_dir.join("old.txt"), b"old version").expect("write old file");
        {
            let db = ctx.db.lock().expect("lock db");
            db.courses()
                .install(
                    &CourseInstall {
                        manifest: &old_manifest,
                        lexicon: &CompiledLexicon::default(),
                        install_path: old_dir.to_str().expect("utf-8 path"),
                    },
                    &ctx.clock,
                )
                .expect("install old version");
        }

        // Ошибка на шаге псевдонимов после записи курса, уроков и элементов.
        {
            let conn = rusqlite::Connection::open(ctx.db_path()).expect("open db");
            conn.execute("DROP TABLE item_aliases", [])
                .expect("drop item_aliases");
        }

        let err = ctx.import("sample-en.mpt").expect_err("install must fail");

        assert_eq!(err.code, AppErrorCode::DbFailed);
        assert!(
            old_dir.join("old.txt").is_file(),
            "previous version survives"
        );
        assert_eq!(
            ctx.course_dirs("dev.rnd-center.sample-en"),
            vec![old_dir],
            "rollback removes only the new version dir"
        );
        let db = ctx.db.lock().expect("lock db");
        let stored = db
            .courses()
            .get("dev.rnd-center.sample-en")
            .expect("get course")
            .expect("course row");
        assert_eq!(stored.manifest.version, "0.0.9");
        assert_eq!(ctx.staging_entries(), 0);
    }

    #[test]
    fn remove_deletes_install_dir_keeps_progress_and_can_be_reimported() {
        let ctx = Context::new("remove");
        let first = ctx.import("sample-math.mpt").expect("import sample-math");
        let install_dir = PathBuf::from(&first.course.install_path);
        assert!(install_dir.is_dir());

        remove(
            &ctx.db,
            &ctx.clock,
            &ctx.layout,
            "dev.rnd-center.sample-math",
        )
        .expect("remove course");
        assert!(!install_dir.exists(), "install dir must be deleted");
        {
            let db = ctx.db.lock().expect("lock db");
            assert!(list(&db, "p1").expect("list").is_empty());
            let stored = db
                .courses()
                .get("dev.rnd-center.sample-math")
                .expect("get course")
                .expect("course row");
            assert_eq!(stored.status, CourseStatus::Removed);
        }

        let err = remove(
            &ctx.db,
            &ctx.clock,
            &ctx.layout,
            "dev.rnd-center.sample-math",
        )
        .expect_err("second remove must fail");
        assert_eq!(err.code, AppErrorCode::DbNotFound);
        assert_eq!(
            err.details,
            Some(serde_json::json!({ "entity": "course", "id": "dev.rnd-center.sample-math" }))
        );

        let again = ctx
            .import("sample-math.mpt")
            .expect("reimport after remove");
        assert_eq!(again.outcome, ImportOutcome::Installed);
        assert!(Path::new(&again.course.install_path).is_dir());
    }

    #[test]
    fn sweep_removes_orphan_version_and_keeps_installed_dir() {
        let ctx = Context::new("sweep");
        let report = ctx.import("sample-math.mpt").expect("import sample-math");
        let installed = PathBuf::from(&report.course.install_path);
        let orphan = installed
            .parent()
            .expect("course dir")
            .join("0.0.1-deadbeefdead");
        fs::create_dir_all(&orphan).expect("create orphan dir");
        fs::write(orphan.join("stale.txt"), b"stale").expect("write orphan file");
        let staging_leftover = ctx.layout.staging_dir().join("leftover");
        fs::create_dir_all(&staging_leftover).expect("create staging leftover");

        let sweep = {
            let db = ctx.db.lock().expect("lock db");
            sweep(&db, &ctx.layout).expect("sweep")
        };

        assert!(!orphan.exists(), "orphan version dir must be removed");
        assert!(installed.is_dir(), "installed dir must be kept");
        assert!(!staging_leftover.exists(), "staging must be swept");
        assert!(sweep.removed.contains(&orphan));
    }

    #[test]
    fn sweep_keeps_installed_dir_when_stored_path_is_spelled_differently() {
        let ctx = Context::new_file("sweep-alias");
        let report = ctx.import("sample-math.mpt").expect("import sample-math");
        let installed = PathBuf::from(&report.course.install_path);
        // Тот же каталог данных под другим написанием (`/home` и `/var/home`).
        {
            let conn = rusqlite::Connection::open(ctx.db_path()).expect("open db");
            conn.execute(
                "UPDATE courses SET install_path = '/elsewhere/' || install_path",
                [],
            )
            .expect("rewrite install_path");
        }

        {
            let db = ctx.db.lock().expect("lock db");
            sweep(&db, &ctx.layout).expect("sweep");
        }

        assert!(installed.is_dir(), "installed dir must survive sweep");
    }

    #[test]
    fn progress_starts_with_checking_and_ends_with_installing() {
        let ctx = Context::new("progress");
        let mut events = Vec::new();
        import(
            &ctx.db,
            &ctx.clock,
            &ctx.layout,
            &ctx.media,
            &Limits::default(),
            env!("CARGO_PKG_VERSION"),
            &ctx.fixture("sample-math.mpt"),
            &mut |progress| events.push(progress),
        )
        .expect("import sample-math");

        assert_eq!(
            events.first().expect("first progress").phase,
            ImportPhase::Checking
        );
        let last = events.last().expect("last progress");
        assert_eq!(last.phase, ImportPhase::Installing);
        assert_eq!(last.done, 0);
        assert_eq!(last.total, 0);
    }

    #[test]
    fn list_returns_lesson_statuses_of_profile() {
        let ctx = Context::new_file("list");
        ctx.import("sample-math.mpt").expect("import sample-math");
        let profile = {
            let db = ctx.db.lock().expect("lock db");
            db.profiles()
                .create(
                    &NewProfile {
                        display_name: "Аня".to_owned(),
                        avatar: "fox".to_owned(),
                        ui_level: UiLevel::Middle,
                    },
                    &ctx.clock,
                )
                .expect("create profile")
                .id
        };
        {
            let conn = rusqlite::Connection::open(ctx.db_path()).expect("open db");
            conn.execute(
                "INSERT INTO lesson_progress \
                 (profile_id, course_id, lesson_id, status, read_ratio, updated_at) \
                 VALUES (?1, 'dev.rnd-center.sample-math', 'fractions', 'completed', 1.0, 1000)",
                [&profile],
            )
            .expect("insert lesson progress");
        }

        let entries = {
            let db = ctx.db.lock().expect("lock db");
            list(&db, &profile).expect("list")
        };
        assert_eq!(entries.len(), 1);
        assert_eq!(
            entries[0].lesson_statuses.get("fractions"),
            Some(&LessonProgressStatus::Completed)
        );

        let dto = LibraryCourseDto::from(entries.into_iter().next().expect("entry"));
        assert_eq!(dto.id, "dev.rnd-center.sample-math");
        assert_eq!(dto.age_min, 8);
        assert_eq!(dto.age_max, 11);
        assert_eq!(dto.lessons.len(), 1);
        assert_eq!(dto.lessons[0].id, "fractions");
        assert_eq!(dto.lessons[0].status, LessonStatusDto::Completed);

        let other = {
            let db = ctx.db.lock().expect("lock db");
            list(&db, "unknown-profile").expect("list unknown profile")
        };
        assert!(other[0].lesson_statuses.is_empty());
    }
}
