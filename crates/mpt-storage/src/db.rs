//! Соединение с БД: прагмы и встроенные миграции (`docs/03_DATA_MODEL.md`, «Правила»).

use std::path::Path;

use rusqlite::Connection;
use rusqlite_migration::{M, Migrations};

use crate::error::StorageError;
use crate::profiles::Profiles;
use crate::settings::Settings;

/// Встроенные миграции, только вперёд (ADR-09). Новая миграция — новый элемент в конце.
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
    /// Порядок: `Connection::open` → `busy_timeout = 5000` → `journal_mode = WAL` →
    /// `synchronous = NORMAL` → `foreign_keys = ON` → проверка `user_version` → миграции.
    /// Родительский каталог не создаётся (это делает вызывающий, T-006). Если `user_version`
    /// больше [`SCHEMA_VERSION`] — [`StorageError::SchemaTooNew`], файл не меняется.
    /// Если ФС не поддерживает WAL и SQLite вернул другой режим, это не ошибка.
    /// Повторное открытие той же БД идемпотентно.
    #[allow(clippy::todo)] // Контракт T-003: тело пишет исполнитель.
    pub fn open(path: &Path) -> Result<Self, StorageError> {
        let _ = (path, &MIGRATIONS, BUSY_TIMEOUT_MS);
        todo!("T-003")
    }

    /// БД в памяти для тестов: те же прагмы и миграции, но без WAL (у in-memory он недоступен).
    #[allow(clippy::todo)] // Контракт T-003: тело пишет исполнитель.
    pub fn open_in_memory() -> Result<Self, StorageError> {
        todo!("T-003")
    }

    /// Текущее `PRAGMA user_version`.
    #[allow(clippy::todo)] // Контракт T-003: тело пишет исполнитель.
    pub fn schema_version(&self) -> Result<i64, StorageError> {
        let _ = &self.conn;
        todo!("T-003")
    }

    /// Репозиторий профилей.
    #[must_use]
    pub fn profiles(&self) -> Profiles<'_> {
        Profiles::new(&self.conn)
    }

    /// Репозиторий настроек.
    #[must_use]
    pub fn settings(&self) -> Settings<'_> {
        Settings::new(&self.conn)
    }
}
