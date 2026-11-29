//! Единая ошибка IPC-команд (`docs/01_ARCHITECTURE.md` §4, ADR-10).
//!
//! Каждая команда возвращает `Result<T, AppError>`. В TS `AppError` — объект
//! `{ code, message, details? }`, а `AppErrorCode` — union строковых литералов: UI выбирает
//! текст для пользователя из i18n по `code`, `message` — технический текст для логов и `/dev`.

use mpt_core::model::profile::DisplayNameError;
use mpt_storage::StorageError;
use serde::Serialize;
use serde_json::json;

/// Машиночитаемый код ошибки с точечной иерархией `domain.reason`.
///
/// Новые коды добавляются вместе с командой, которой они нужны; на фронтенде каждый код
/// обязан иметь перевод (исчерпывающий `switch` в `client.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
pub enum AppErrorCode {
    /// Непредвиденная внутренняя ошибка (баг или сбой окружения).
    #[serde(rename = "app.internal")]
    Internal,
    /// Аргумент команды не прошёл проверку.
    #[serde(rename = "app.invalid_argument")]
    InvalidArgument,
    /// Сбой SQLite или нечитаемые данные в БД; также БД не открылась при запуске.
    #[serde(rename = "db.failed")]
    DbFailed,
    /// Запись не найдена (или профиль архивный там, где нужен активный).
    #[serde(rename = "db.not_found")]
    DbNotFound,
    /// БД не смигрировалась при запуске (в том числе файл от более новой версии приложения).
    #[serde(rename = "db.migration_failed")]
    DbMigrationFailed,
    /// Имя профиля не прошло проверку (`normalize_display_name`).
    #[serde(rename = "profile.invalid_name")]
    ProfileInvalidName,
}

impl AppErrorCode {
    /// Строковый код в том виде, в каком он уходит в IPC (`app.internal`, …).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Internal => "app.internal",
            Self::InvalidArgument => "app.invalid_argument",
            Self::DbFailed => "db.failed",
            Self::DbNotFound => "db.not_found",
            Self::DbMigrationFailed => "db.migration_failed",
            Self::ProfileInvalidName => "profile.invalid_name",
        }
    }
}

impl std::fmt::Display for AppErrorCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Ошибка команды Tauri: код, технический текст и необязательные структурированные детали.
///
/// Сериализуется в `{"code":"app.internal","message":"…"}`; поле `details` появляется,
/// только если детали заданы.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type, thiserror::Error)]
#[error("{code}: {message}")]
pub struct AppError {
    /// Код для выбора i18n-сообщения.
    pub code: AppErrorCode,
    /// Технический текст (английский, для логов); пользователю не показывается.
    pub message: String,
    /// Структурированные детали (например, путь или имя поля).
    ///
    /// В TS — `unknown`: `serde_json::Value` содержит `i64`/`u64`, которые specta-typescript
    /// отказывается экспортировать (ADR-23, правило чисел), а форма деталей зависит от кода.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Unknown>)]
    pub details: Option<serde_json::Value>,
}

impl AppError {
    /// Создаёт ошибку без деталей.
    #[must_use]
    pub fn new(code: AppErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            details: None,
        }
    }

    /// Ошибка `app.internal`.
    #[must_use]
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(AppErrorCode::Internal, message)
    }

    /// Ошибка `app.invalid_argument`.
    #[must_use]
    pub fn invalid_argument(message: impl Into<String>) -> Self {
        Self::new(AppErrorCode::InvalidArgument, message)
    }

    /// Добавляет структурированные детали.
    #[must_use]
    pub fn with_details(mut self, details: serde_json::Value) -> Self {
        self.details = Some(details);
        self
    }
}

impl From<tauri::Error> for AppError {
    fn from(err: tauri::Error) -> Self {
        Self::internal(err.to_string())
    }
}

/// Отображение ошибок хранилища в коды IPC (таблица — `docs/01_ARCHITECTURE.md` §4,
/// «Профили и настройки»). Форма `details` — часть контракта: UI сужает её по `code`.
impl From<StorageError> for AppError {
    fn from(err: StorageError) -> Self {
        let message = err.to_string();
        let (code, details) = match &err {
            StorageError::Sqlite(_) | StorageError::Corrupt { .. } => {
                (AppErrorCode::DbFailed, None)
            }
            StorageError::Migration(_) => (
                AppErrorCode::DbMigrationFailed,
                Some(json!({ "reason": "migration" })),
            ),
            StorageError::SchemaTooNew { found, supported } => (
                AppErrorCode::DbMigrationFailed,
                Some(json!({ "reason": "schema_too_new", "found": found, "supported": supported })),
            ),
            StorageError::NotFound { entity, id } => (
                AppErrorCode::DbNotFound,
                Some(json!({ "entity": entity, "id": id })),
            ),
            StorageError::InvalidName(reason) => (
                AppErrorCode::ProfileInvalidName,
                Some(match reason {
                    DisplayNameError::Empty => json!({ "reason": "empty" }),
                    DisplayNameError::ForbiddenChar { .. } => json!({ "reason": "forbidden_char" }),
                    DisplayNameError::TooLong { len, max } => {
                        json!({ "reason": "too_long", "len": len, "max": max })
                    }
                }),
            ),
            StorageError::InvalidAvatar { .. } => (
                AppErrorCode::InvalidArgument,
                Some(json!({ "field": "avatar" })),
            ),
            StorageError::InvalidSettingsScope { .. } => (
                AppErrorCode::InvalidArgument,
                Some(json!({ "field": "scope" })),
            ),
            StorageError::InvalidSettingsKey { .. } => (
                AppErrorCode::InvalidArgument,
                Some(json!({ "field": "key" })),
            ),
            StorageError::SettingsValueTooLarge { len, max } => (
                AppErrorCode::InvalidArgument,
                Some(json!({ "field": "value", "len": len, "max": max })),
            ),
        };
        Self {
            code,
            message,
            details,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_without_details_when_absent() {
        let err = AppError::internal("boom");
        let value = serde_json::to_value(&err).unwrap();
        assert_eq!(value, json!({ "code": "app.internal", "message": "boom" }));
        assert_eq!(
            serde_json::to_string(&err).unwrap(),
            r#"{"code":"app.internal","message":"boom"}"#
        );
    }

    #[test]
    fn serializes_details_when_present() {
        let err = AppError::invalid_argument("bad").with_details(json!({ "field": "message" }));
        let value = serde_json::to_value(&err).unwrap();
        assert_eq!(
            value,
            json!({
                "code": "app.invalid_argument",
                "message": "bad",
                "details": { "field": "message" }
            })
        );
    }

    #[test]
    fn code_serialization_matches_as_str() {
        for code in [
            AppErrorCode::Internal,
            AppErrorCode::InvalidArgument,
            AppErrorCode::DbFailed,
            AppErrorCode::DbNotFound,
            AppErrorCode::DbMigrationFailed,
            AppErrorCode::ProfileInvalidName,
        ] {
            assert_eq!(serde_json::to_value(code).unwrap(), json!(code.as_str()));
        }
    }

    fn mapped(err: StorageError) -> (AppErrorCode, Option<serde_json::Value>) {
        let app = AppError::from(err);
        assert!(!app.message.is_empty());
        (app.code, app.details)
    }

    #[test]
    fn maps_storage_errors_to_ipc_codes_and_details() {
        let cases = [
            (
                StorageError::Sqlite(rusqlite_error()),
                AppErrorCode::DbFailed,
                None,
            ),
            (
                StorageError::Corrupt {
                    table: "settings",
                    detail: "x".into(),
                },
                AppErrorCode::DbFailed,
                None,
            ),
            (
                StorageError::SchemaTooNew {
                    found: 9,
                    supported: 1,
                },
                AppErrorCode::DbMigrationFailed,
                Some(json!({ "reason": "schema_too_new", "found": 9, "supported": 1 })),
            ),
            (
                StorageError::NotFound {
                    entity: "profile",
                    id: "p1".into(),
                },
                AppErrorCode::DbNotFound,
                Some(json!({ "entity": "profile", "id": "p1" })),
            ),
            (
                StorageError::InvalidName(DisplayNameError::Empty),
                AppErrorCode::ProfileInvalidName,
                Some(json!({ "reason": "empty" })),
            ),
            (
                StorageError::InvalidName(DisplayNameError::ForbiddenChar { ch: '\n' }),
                AppErrorCode::ProfileInvalidName,
                Some(json!({ "reason": "forbidden_char" })),
            ),
            (
                StorageError::InvalidName(DisplayNameError::TooLong { len: 41, max: 40 }),
                AppErrorCode::ProfileInvalidName,
                Some(json!({ "reason": "too_long", "len": 41, "max": 40 })),
            ),
            (
                StorageError::InvalidAvatar { avatar: "X".into() },
                AppErrorCode::InvalidArgument,
                Some(json!({ "field": "avatar" })),
            ),
            (
                StorageError::InvalidSettingsScope { scope: "x".into() },
                AppErrorCode::InvalidArgument,
                Some(json!({ "field": "scope" })),
            ),
            (
                StorageError::InvalidSettingsKey { key: "".into() },
                AppErrorCode::InvalidArgument,
                Some(json!({ "field": "key" })),
            ),
            (
                StorageError::SettingsValueTooLarge {
                    len: 70_000,
                    max: 65_536,
                },
                AppErrorCode::InvalidArgument,
                Some(json!({ "field": "value", "len": 70_000, "max": 65_536 })),
            ),
        ];
        for (err, code, details) in cases {
            assert_eq!(mapped(err), (code, details));
        }
    }

    /// Настоящая ошибка SQLite: запрос к несуществующей таблице.
    fn rusqlite_error() -> rusqlite::Error {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute("SELECT * FROM missing", []).unwrap_err()
    }

    #[test]
    fn display_includes_code_and_message() {
        assert_eq!(AppError::internal("boom").to_string(), "app.internal: boom");
    }
}
