//! Единая ошибка IPC-команд (`docs/01_ARCHITECTURE.md` §4, ADR-10).
//!
//! Каждая команда возвращает `Result<T, AppError>`. В TS `AppError` — объект
//! `{ code, message, details? }`, а `AppErrorCode` — union строковых литералов: UI выбирает
//! текст для пользователя из i18n по `code`, `message` — технический текст для логов и `/dev`.

use mpt_core::model::profile::DisplayNameError;
use mpt_importer::ImportError;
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
    /// Файл пакета не читается или нельзя записать курс (нет места, нет прав).
    #[serde(rename = "import.io_failed")]
    ImportIoFailed,
    /// Файл — не пакет курса (не zip или повреждён).
    #[serde(rename = "import.not_a_package")]
    ImportNotAPackage,
    /// Пакет превышает лимиты (размер, число файлов, коэффициент сжатия).
    #[serde(rename = "import.too_large")]
    ImportTooLarge,
    /// Недопустимая запись архива (zip-slip, симлинк, лишний файл).
    #[serde(rename = "import.unsafe_entry")]
    ImportUnsafeEntry,
    /// `manifest.json` отсутствует или некорректен.
    #[serde(rename = "import.bad_manifest")]
    ImportBadManifest,
    /// `format_version` пакета не поддерживается.
    #[serde(rename = "import.unsupported_format")]
    ImportUnsupportedFormat,
    /// Пакет требует более новое приложение (`min_app_version`).
    #[serde(rename = "import.app_too_old")]
    ImportAppTooOld,
    /// Содержимое не совпадает с манифестом (хэши, состав файлов).
    #[serde(rename = "import.integrity")]
    ImportIntegrity,
    /// JSON содержимого курса некорректен.
    #[serde(rename = "import.bad_content")]
    ImportBadContent,
    /// Установлена более новая версия курса.
    #[serde(rename = "import.downgrade")]
    ImportDowngrade,
    /// Сессии повторения профиля нет или карточка в ней не текущая (перезапуск приложения,
    /// двойное нажатие): фронтенд молча зовёт `review_next` (ADR-34 п. 5).
    #[serde(rename = "review.session_expired")]
    ReviewSessionExpired,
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
            Self::ImportIoFailed => "import.io_failed",
            Self::ImportNotAPackage => "import.not_a_package",
            Self::ImportTooLarge => "import.too_large",
            Self::ImportUnsafeEntry => "import.unsafe_entry",
            Self::ImportBadManifest => "import.bad_manifest",
            Self::ImportUnsupportedFormat => "import.unsupported_format",
            Self::ImportAppTooOld => "import.app_too_old",
            Self::ImportIntegrity => "import.integrity",
            Self::ImportBadContent => "import.bad_content",
            Self::ImportDowngrade => "import.downgrade",
            Self::ReviewSessionExpired => "review.session_expired",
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
            StorageError::InvalidVocabEntry { reason } => (
                AppErrorCode::InvalidArgument,
                Some(json!({ "field": "vocab", "reason": reason })),
            ),
        };
        Self {
            code,
            message,
            details,
        }
    }
}

/// Отображение ошибок импорта в коды IPC (таблица — `mpt-importer/src/error.rs`,
/// `docs/01_ARCHITECTURE.md` §4.2). Форма `details` — часть контракта.
impl From<ImportError> for AppError {
    fn from(err: ImportError) -> Self {
        let message = err.to_string();
        let (code, details) = match &err {
            ImportError::Io { context, source } => {
                let kind = match source.kind() {
                    std::io::ErrorKind::NotFound => "not_found",
                    std::io::ErrorKind::PermissionDenied => "permission_denied",
                    std::io::ErrorKind::StorageFull => "storage_full",
                    _ => "other",
                };
                (
                    AppErrorCode::ImportIoFailed,
                    Some(json!({ "context": context, "kind": kind })),
                )
            }
            ImportError::NotAPackage(_) => (AppErrorCode::ImportNotAPackage, None),
            ImportError::LimitExceeded { limit, actual, max } => (
                AppErrorCode::ImportTooLarge,
                Some(json!({ "limit": limit.as_str(), "actual": actual, "max": max })),
            ),
            ImportError::UnsafeEntry { path, issue } => (
                AppErrorCode::ImportUnsafeEntry,
                Some(json!({ "path": path, "issue": issue.as_str() })),
            ),
            ImportError::BadManifest(_) => (AppErrorCode::ImportBadManifest, None),
            ImportError::UnsupportedFormat { found, min, max } => (
                AppErrorCode::ImportUnsupportedFormat,
                Some(json!({ "found": found, "min": min, "max": max })),
            ),
            ImportError::AppTooOld { required, current } => (
                AppErrorCode::ImportAppTooOld,
                Some(json!({ "required": required, "current": current })),
            ),
            ImportError::Integrity { path, issue } => (
                AppErrorCode::ImportIntegrity,
                Some(json!({ "path": path, "issue": issue.as_str() })),
            ),
            ImportError::BadContent { path, .. } => (
                AppErrorCode::ImportBadContent,
                Some(json!({ "path": path })),
            ),
            ImportError::Downgrade {
                installed,
                incoming,
            } => (
                AppErrorCode::ImportDowngrade,
                Some(json!({ "installed": installed, "incoming": incoming })),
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
            AppErrorCode::ImportIoFailed,
            AppErrorCode::ImportNotAPackage,
            AppErrorCode::ImportTooLarge,
            AppErrorCode::ImportUnsafeEntry,
            AppErrorCode::ImportBadManifest,
            AppErrorCode::ImportUnsupportedFormat,
            AppErrorCode::ImportAppTooOld,
            AppErrorCode::ImportIntegrity,
            AppErrorCode::ImportBadContent,
            AppErrorCode::ImportDowngrade,
            AppErrorCode::ReviewSessionExpired,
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

    fn mapped_import(err: ImportError) -> (AppErrorCode, Option<serde_json::Value>) {
        let app = AppError::from(err);
        assert!(!app.message.is_empty());
        (app.code, app.details)
    }

    #[test]
    fn maps_import_errors_to_ipc_codes_and_details() {
        let io = |kind| ImportError::Io {
            context: "open_package",
            source: std::io::Error::new(kind, "io failure"),
        };
        let cases = vec![
            (
                io(std::io::ErrorKind::NotFound),
                AppErrorCode::ImportIoFailed,
                Some(json!({ "context": "open_package", "kind": "not_found" })),
            ),
            (
                io(std::io::ErrorKind::PermissionDenied),
                AppErrorCode::ImportIoFailed,
                Some(json!({ "context": "open_package", "kind": "permission_denied" })),
            ),
            (
                io(std::io::ErrorKind::StorageFull),
                AppErrorCode::ImportIoFailed,
                Some(json!({ "context": "open_package", "kind": "storage_full" })),
            ),
            (
                io(std::io::ErrorKind::Other),
                AppErrorCode::ImportIoFailed,
                Some(json!({ "context": "open_package", "kind": "other" })),
            ),
            (
                ImportError::NotAPackage("bad zip".to_owned()),
                AppErrorCode::ImportNotAPackage,
                None,
            ),
            (
                ImportError::LimitExceeded {
                    limit: mpt_importer::LimitKind::ArchiveSize,
                    actual: 600,
                    max: 512,
                },
                AppErrorCode::ImportTooLarge,
                Some(json!({ "limit": "archive_size", "actual": 600, "max": 512 })),
            ),
            (
                ImportError::UnsafeEntry {
                    path: "../evil".to_owned(),
                    issue: mpt_importer::EntryIssue::Traversal,
                },
                AppErrorCode::ImportUnsafeEntry,
                Some(json!({ "path": "../evil", "issue": "traversal" })),
            ),
            (
                ImportError::BadManifest("no manifest".to_owned()),
                AppErrorCode::ImportBadManifest,
                None,
            ),
            (
                ImportError::UnsupportedFormat {
                    found: 2,
                    min: 1,
                    max: 1,
                },
                AppErrorCode::ImportUnsupportedFormat,
                Some(json!({ "found": 2, "min": 1, "max": 1 })),
            ),
            (
                ImportError::AppTooOld {
                    required: "0.2.0".to_owned(),
                    current: "0.1.0".to_owned(),
                },
                AppErrorCode::ImportAppTooOld,
                Some(json!({ "required": "0.2.0", "current": "0.1.0" })),
            ),
            (
                ImportError::Integrity {
                    path: "lexicon.json".to_owned(),
                    issue: mpt_importer::IntegrityIssue::HashMismatch,
                },
                AppErrorCode::ImportIntegrity,
                Some(json!({ "path": "lexicon.json", "issue": "hash_mismatch" })),
            ),
            (
                ImportError::BadContent {
                    path: "lessons/park.json".to_owned(),
                    detail: "unknown field".to_owned(),
                },
                AppErrorCode::ImportBadContent,
                Some(json!({ "path": "lessons/park.json" })),
            ),
            (
                ImportError::Downgrade {
                    installed: "0.1.0".to_owned(),
                    incoming: "0.0.9".to_owned(),
                },
                AppErrorCode::ImportDowngrade,
                Some(json!({ "installed": "0.1.0", "incoming": "0.0.9" })),
            ),
        ];
        for (err, code, details) in cases {
            assert_eq!(mapped_import(err), (code, details));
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
