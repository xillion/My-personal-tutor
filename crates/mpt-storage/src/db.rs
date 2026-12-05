//! Соединение с БД: прагмы и встроенные миграции (`docs/03_DATA_MODEL.md`, «Правила»).

use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;
use rusqlite_migration::{M, Migrations};

use crate::courses::Courses;
use crate::error::StorageError;
use crate::profiles::Profiles;
use crate::settings::Settings;
use crate::vocab::Vocab;

/// Встроенные миграции, только вперёд (ADR-09). Новая миграция — новый элемент в конце.
/// `002_student_vocab.sql` (ADR-32) подключает T-400.2 вместе с `.foreign_key_check()` и
/// `SCHEMA_VERSION = 2`; до этого `Courses` ещё пишет в старые `vocab`/`cards`.
const MIGRATION_LIST: &[M<'static>] = &[M::up(include_str!("../migrations/001_init.sql"))];

/// Миграции в виде, который принимает `rusqlite_migration` (для `to_latest` и `validate`).
pub(crate) const MIGRATIONS: Migrations<'static> = Migrations::from_slice(MIGRATION_LIST);

/// Версия схемы, до которой эта сборка мигрирует БД (`PRAGMA user_version`).
pub const SCHEMA_VERSION: i64 = 1;

/// `busy_timeout` соединения, мс.
pub(crate) const BUSY_TIMEOUT_MS: u64 = 5000;

/// Открытая и смигрированная БД. Одно соединение; в Tauri — за `Mutex` (ADR-09).
#[derive(Debug)]
pub struct Db {
    conn: Connection,
}

impl Db {
    /// Открывает (создаёт) файловую БД по `path` и мигрирует её до [`SCHEMA_VERSION`].
    ///
    /// Порядок: `Connection::open` → `busy_timeout = 5000` → проверка `user_version` →
    /// `journal_mode = WAL` → `synchronous = NORMAL` → `foreign_keys = ON` → миграции.
    /// Родительский каталог не создаётся (это делает вызывающий, T-006). Если `user_version`
    /// больше [`SCHEMA_VERSION`] — [`StorageError::SchemaTooNew`], файл не меняется.
    /// Если ФС не поддерживает WAL и SQLite вернул другой режим, это не ошибка.
    /// Повторное открытие той же БД идемпотентно.
    pub fn open(path: &Path) -> Result<Self, StorageError> {
        Self::from_connection(Connection::open(path)?, true)
    }

    /// БД в памяти для тестов: те же прагмы и миграции, но без WAL (у in-memory он недоступен).
    pub fn open_in_memory() -> Result<Self, StorageError> {
        Self::from_connection(Connection::open_in_memory()?, false)
    }

    /// Текущее `PRAGMA user_version`.
    pub fn schema_version(&self) -> Result<i64, StorageError> {
        Ok(self
            .conn
            .pragma_query_value(None, "user_version", |row| row.get(0))?)
    }

    /// Репозиторий профилей.
    #[must_use]
    pub fn profiles(&self) -> Profiles<'_> {
        Profiles::new(&self.conn)
    }

    /// Репозиторий курсов (T-201).
    #[must_use]
    pub fn courses(&self) -> Courses<'_> {
        Courses::new(&self.conn)
    }

    /// Репозиторий словаря ученика (ADR-32).
    #[must_use]
    pub fn vocab(&self) -> Vocab<'_> {
        Vocab::new(&self.conn)
    }

    /// Репозиторий настроек.
    #[must_use]
    pub fn settings(&self) -> Settings<'_> {
        Settings::new(&self.conn)
    }

    /// Общие шаги открытия: проверка версии схемы, прагмы, миграции.
    fn from_connection(mut conn: Connection, use_wal: bool) -> Result<Self, StorageError> {
        conn.busy_timeout(Duration::from_millis(BUSY_TIMEOUT_MS))?;

        // Версию проверяем до прагм: `journal_mode = WAL` переписывает заголовок файла, а БД от
        // более новой сборки должна остаться нетронутой.
        let found: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if found > SCHEMA_VERSION {
            return Err(StorageError::SchemaTooNew {
                found,
                supported: SCHEMA_VERSION,
            });
        }

        if use_wal {
            // Возвращённый режим может отличаться (ФС без WAL, in-memory) — это не ошибка.
            let _mode: String =
                conn.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
        }

        conn.execute_batch("PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON;")?;

        MIGRATIONS.to_latest(&mut conn)?;

        Ok(Self { conn })
    }
}

#[cfg(test)]
impl Db {
    /// Соединение для тестов репозиториев, которым нужен сырой SQL (`vocab`, `cards`,
    /// `review_log`, `lesson_progress`): публичного API для них пока нет (T-402).
    pub(crate) const fn raw_conn(&self) -> &Connection {
        &self.conn
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use std::path::PathBuf;

    use super::*;

    /// Временный каталог под `temp_dir`, удаляемый на выходе (в том числе при панике).
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("mpt-db-test-{}", uuid::Uuid::now_v7()));
            std::fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
        }

        fn db_path(&self) -> PathBuf {
            self.0.join("app.sqlite3")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn embedded_migrations_are_valid() {
        MIGRATIONS.validate().expect("migrations must validate");
    }

    #[test]
    fn file_db_sets_wal_and_foreign_keys_pragmas() {
        let dir = TempDir::new();
        let db = Db::open(&dir.db_path()).expect("open db");

        let foreign_keys: i64 = db
            .conn
            .pragma_query_value(None, "foreign_keys", |row| row.get(0))
            .expect("read foreign_keys");
        assert_eq!(foreign_keys, 1);

        let journal_mode: String = db
            .conn
            .pragma_query_value(None, "journal_mode", |row| row.get(0))
            .expect("read journal_mode");
        assert_eq!(journal_mode, "wal");
    }

    #[test]
    fn in_memory_db_sets_foreign_keys_without_wal() {
        let db = Db::open_in_memory().expect("open db");

        let foreign_keys: i64 = db
            .conn
            .pragma_query_value(None, "foreign_keys", |row| row.get(0))
            .expect("read foreign_keys");
        assert_eq!(foreign_keys, 1);

        let journal_mode: String = db
            .conn
            .pragma_query_value(None, "journal_mode", |row| row.get(0))
            .expect("read journal_mode");
        assert_eq!(journal_mode, "memory");
    }
}
