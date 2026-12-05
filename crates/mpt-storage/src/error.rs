//! Ошибка хранилища.
//!
//! Соответствие кодам IPC (`AppErrorCode`, делает T-006 в `src-tauri`):
//!
//! | Вариант | Код |
//! |---------|-----|
//! | `Sqlite`, `Corrupt` | `db.failed` |
//! | `Migration`, `SchemaTooNew` | `db.migration_failed` |
//! | `NotFound` (`entity`: `profile`, `course`) | `db.not_found` |
//! | `InvalidName` | `profile.invalid_name` |
//! | `InvalidAvatar`, `InvalidSettingsScope`, `InvalidSettingsKey`, `SettingsValueTooLarge` | `app.invalid_argument` |

use mpt_core::model::profile::DisplayNameError;

/// Ошибка операций `mpt-storage`.
#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    /// Ошибка SQLite (открытие файла, прагма, запрос).
    #[error("sqlite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// Ошибка применения встроенных миграций.
    #[error("migration: {0}")]
    Migration(#[from] rusqlite_migration::Error),
    /// `PRAGMA user_version` файла больше, чем знает эта сборка (БД от более новой версии
    /// приложения). Файл не изменяется.
    #[error("database schema version {found} is newer than supported {supported}")]
    SchemaTooNew {
        /// `user_version` в файле.
        found: i64,
        /// [`crate::SCHEMA_VERSION`].
        supported: i64,
    },
    /// Запись не найдена (или профиль архивный там, где нужен активный).
    #[error("{entity} not found: {id}")]
    NotFound {
        /// Сущность: `"profile"`, `"course"`, `"vocab_entry"`, `"content_item"`, `"card"`.
        entity: &'static str,
        /// Искомый id.
        id: String,
    },
    /// Имя профиля не прошло `normalize_display_name`.
    #[error("invalid display name: {0}")]
    InvalidName(#[from] DisplayNameError),
    /// Id аватара не прошёл `is_valid_avatar_id`.
    #[error("invalid avatar id: {avatar:?}")]
    InvalidAvatar {
        /// Отвергнутое значение.
        avatar: String,
    },
    /// Строка scope не `global` и не каноничный UUID профиля.
    #[error("invalid settings scope: {scope:?}")]
    InvalidSettingsScope {
        /// Отвергнутое значение.
        scope: String,
    },
    /// Ключ настройки не соответствует правилу (см. `Settings`).
    #[error("invalid settings key: {key:?}")]
    InvalidSettingsKey {
        /// Отвергнутое значение.
        key: String,
    },
    /// Сериализованное значение настройки больше `SETTINGS_VALUE_MAX_BYTES`.
    #[error("settings value is {len} bytes, max is {max}")]
    SettingsValueTooLarge {
        /// Длина JSON в байтах.
        len: usize,
        /// Допустимый максимум.
        max: usize,
    },
    /// Данные записи словаря ученика отвергнуты: `kind` не совпадает с записью, пустой
    /// заголовок, имя медиа не `<sha256>.<ext>` (ADR-32).
    #[error("invalid vocabulary entry: {reason}")]
    InvalidVocabEntry {
        /// `"kind_mismatch"` | `"empty_headword"` | `"media_name"`.
        reason: &'static str,
    },
    /// В БД лежат данные, которые не разбираются (неизвестный `ui_level`, битый JSON).
    #[error("corrupt data in {table}: {detail}")]
    Corrupt {
        /// Таблица.
        table: &'static str,
        /// Что именно не разобралось.
        detail: String,
    },
}
