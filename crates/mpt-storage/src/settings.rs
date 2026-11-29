//! Репозиторий настроек (таблица `settings`, ключ `(scope, key)`, значение — JSON в `TEXT`).

use rusqlite::Connection;

use crate::error::StorageError;

/// Максимальная длина ключа настройки, байт.
pub const SETTINGS_KEY_MAX_LEN: usize = 64;

/// Максимальный размер значения (компактный JSON), байт.
pub const SETTINGS_VALUE_MAX_BYTES: usize = 64 * 1024;

/// Область настройки. В колонке `scope`: `"global"` или id профиля как есть (без префикса).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SettingsScope {
    /// Настройки устройства (`"global"`).
    Global,
    /// Настройки профиля: каноничный UUID (нижний регистр, с дефисами).
    Profile(String),
}

impl SettingsScope {
    /// Разбор строки из IPC: `"global"` → `Global`; каноничный UUID (36 символов, нижний
    /// регистр, с дефисами; `Uuid::parse_str(s)` успешен и `to_string() == s`) → `Profile`;
    /// иначе — `InvalidSettingsScope`. Существование профиля здесь не проверяется.
    #[allow(clippy::todo)] // Контракт T-003: тело пишет исполнитель.
    pub fn parse(s: &str) -> Result<Self, StorageError> {
        let _ = s;
        todo!("T-003")
    }

    /// Значение колонки `scope`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Global => "global",
            Self::Profile(id) => id,
        }
    }
}

/// Операции над настройками. Получается через `Db::settings()`.
///
/// Правило ключа (иначе `InvalidSettingsKey`): 1–[`SETTINGS_KEY_MAX_LEN`] байт, сегменты
/// `[a-z0-9_]+`, разделённые одной точкой (`session.last_profile_id`); точка в начале, в
/// конце или две подряд запрещены. Ключ проверяется в `get`, `set` и `delete`.
#[derive(Debug, Clone, Copy)]
pub struct Settings<'c> {
    conn: &'c Connection,
}

impl<'c> Settings<'c> {
    pub(crate) const fn new(conn: &'c Connection) -> Self {
        Self { conn }
    }

    /// Значение или `None`, если записи нет. Нечитаемый JSON в БД → `Corrupt`.
    #[allow(clippy::todo)] // Контракт T-003: тело пишет исполнитель.
    pub fn get(
        &self,
        scope: &SettingsScope,
        key: &str,
    ) -> Result<Option<serde_json::Value>, StorageError> {
        let _ = (self.conn, scope, key);
        todo!("T-003")
    }

    /// Вставляет или заменяет значение (upsert). Хранится `serde_json::to_string(value)`
    /// (компактно); больше [`SETTINGS_VALUE_MAX_BYTES`] → `SettingsValueTooLarge`.
    /// Для `Profile(id)` профиль с таким id обязан существовать (архивный допустим),
    /// иначе `NotFound { entity: "profile" }`.
    #[allow(clippy::todo)] // Контракт T-003: тело пишет исполнитель.
    pub fn set(
        &self,
        scope: &SettingsScope,
        key: &str,
        value: &serde_json::Value,
    ) -> Result<(), StorageError> {
        let _ = (self.conn, scope, key, value);
        todo!("T-003")
    }

    /// Удаляет запись. `true` — запись была, `false` — её не было (это не ошибка).
    #[allow(clippy::todo)] // Контракт T-003: тело пишет исполнитель.
    pub fn delete(&self, scope: &SettingsScope, key: &str) -> Result<bool, StorageError> {
        let _ = (self.conn, scope, key);
        todo!("T-003")
    }
}
