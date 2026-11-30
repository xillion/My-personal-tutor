//! QA T-006: `AppState::open` на настоящем каталоге — замена ручной приёмки
//! («файл БД по пути из `app_info.dataDir`», «профиль виден после перезапуска») и
//! сохранённые ошибки миграции при запуске.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::sync::Arc;

use mpt_app::commands::app::app_info_for;
use mpt_app::{AppError, AppErrorCode, AppPaths, AppState};
use mpt_core::clock::{Clock, FixedClock};
use mpt_core::model::profile::{NewProfile, UiLevel};
use mpt_storage::{SCHEMA_VERSION, SettingsScope};
use serde_json::json;

/// Уникальный пустой каталог в системном temp; удаляется в `Drop`.
struct TmpDir(PathBuf);

impl TmpDir {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("mpt-qa-t006-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TmpDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn clock() -> Arc<dyn Clock> {
    Arc::new(FixedClock::new(1_700_000_000_000))
}

fn block_on<T>(f: impl std::future::Future<Output = T>) -> T {
    tauri::async_runtime::block_on(f)
}

#[test]
fn db_file_lives_in_app_info_data_dir() {
    let tmp = TmpDir::new("path");
    let paths = AppPaths::new(tmp.0.join("dev.rnd-center.mpt"));
    let state = AppState::open(paths.clone(), clock());
    assert!(paths.db_file.is_file(), "first start creates the DB file");
    let info = app_info_for(&paths.data_dir);
    assert_eq!(
        paths.db_file.parent().unwrap().to_string_lossy(),
        info.data_dir,
        "DB file is inside the directory reported by app_info.dataDir"
    );
    assert_eq!(state.paths(), &paths);
}

#[test]
fn profile_and_settings_survive_reopen_of_same_data_dir() {
    let tmp = TmpDir::new("reopen");
    let paths = AppPaths::new(tmp.0.join("data"));

    let first = AppState::open(paths.clone(), clock());
    let created = block_on(first.with_db(|db, clock| {
        let p = db.profiles().create(
            &NewProfile {
                display_name: "Маша 👋".into(),
                avatar: "fox".into(),
                ui_level: UiLevel::Junior,
            },
            clock,
        )?;
        db.settings().set(
            &SettingsScope::parse("global")?,
            "session.last_profile_id",
            &json!(p.id),
        )?;
        Ok(p)
    }))
    .unwrap();
    drop(first); // «закрыть приложение»

    let second = AppState::open(paths, clock());
    let (profiles, last) = block_on(second.with_db(|db, _| {
        let profiles = db.profiles().list()?;
        let last = db
            .settings()
            .get(&SettingsScope::parse("global")?, "session.last_profile_id")?;
        Ok((profiles, last))
    }))
    .unwrap();
    assert_eq!(profiles, std::slice::from_ref(&created));
    assert_eq!(last, Some(json!(created.id)));
}

#[test]
fn newer_schema_on_disk_is_stored_as_migration_failed_and_file_is_untouched() {
    let tmp = TmpDir::new("too-new");
    let paths = AppPaths::new(tmp.0.clone());
    {
        let conn = rusqlite::Connection::open(&paths.db_file).unwrap();
        conn.pragma_update(None, "user_version", 99).unwrap();
    }

    let state = AppState::open(paths.clone(), clock());
    let expected = Err::<(), _>(AppErrorCode::DbMigrationFailed);
    for _ in 0..2 {
        // каждая команда получает клон одной и той же сохранённой ошибки
        let err: Result<(), AppError> = block_on(state.with_db(|_, _| Ok(())));
        let err = err.unwrap_err();
        assert_eq!(Err::<(), _>(err.code), expected);
        assert_eq!(
            err.details,
            Some(json!({ "reason": "schema_too_new", "found": 99, "supported": SCHEMA_VERSION }))
        );
    }
    drop(state);
    let conn = rusqlite::Connection::open(&paths.db_file).unwrap();
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(version, 99, "a DB from a newer app version is not modified");
}

#[test]
fn failing_migration_is_stored_as_migration_failed_with_reason_migration() {
    let tmp = TmpDir::new("broken-migration");
    let paths = AppPaths::new(tmp.0.clone());
    {
        // user_version = 0, но таблица из 001_init.sql уже есть: `CREATE TABLE profiles` падает.
        let conn = rusqlite::Connection::open(&paths.db_file).unwrap();
        conn.execute_batch("CREATE TABLE profiles (x INTEGER);")
            .unwrap();
    }

    let state = AppState::open(paths, clock());
    let err = block_on(state.with_db(|db, _| Ok(db.profiles().list()?))).unwrap_err();
    assert_eq!(err.code, AppErrorCode::DbMigrationFailed);
    assert_eq!(err.details, Some(json!({ "reason": "migration" })));
    assert!(!err.message.is_empty());
}
