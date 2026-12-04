//! Ошибка импорта (ADR-18, ADR-31).
//!
//! Соответствие кодам IPC (`AppErrorCode`, `src-tauri/src/error.rs`):
//!
//! | Вариант | Код | `details` |
//! |---------|-----|-----------|
//! | `Io` | `import.io_failed` | `{ context, kind }` (`kind`: `not_found` \| `permission_denied` \| `storage_full` \| `other`) |
//! | `NotAPackage` | `import.not_a_package` | — |
//! | `LimitExceeded` | `import.too_large` | `{ limit, actual, max }` |
//! | `UnsafeEntry` | `import.unsafe_entry` | `{ path, issue }` |
//! | `BadManifest` | `import.bad_manifest` | — |
//! | `UnsupportedFormat` | `import.unsupported_format` | `{ found, min, max }` |
//! | `AppTooOld` | `import.app_too_old` | `{ required, current }` |
//! | `Integrity` | `import.integrity` | `{ path, issue }` |
//! | `BadContent` | `import.bad_content` | `{ path }` |
//! | `Downgrade` | `import.downgrade` | `{ installed, incoming }` |
//!
//! Значения `limit`/`issue` в `details` — [`LimitKind::as_str`], [`EntryIssue::as_str`],
//! [`IntegrityIssue::as_str`].

/// Ошибка `mpt-importer`. Любая ошибка до [`crate::StagedPackage::activate`] не меняет ни
/// каталог курсов, ни БД (валидация до изменения состояния).
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    /// Ошибка файловой системы: исходный файл не читается, нет места, нет прав.
    #[error("io ({context}): {source}")]
    Io {
        /// Что делали: `open_package`, `create_staging`, `write_entry`, `rename_install`,
        /// `remove_dir`.
        context: &'static str,
        /// Исходная ошибка.
        #[source]
        source: std::io::Error,
    },
    /// Файл не zip, центральный каталог битый, либо zip не читается крейтом `zip`.
    #[error("not a course package: {0}")]
    NotAPackage(String),
    /// Превышен лимит [`crate::Limits`] (защита от zip-бомб).
    #[error("limit {limit:?} exceeded: {actual} > {max}")]
    LimitExceeded {
        /// Какой лимит.
        limit: LimitKind,
        /// Фактическое значение (для размеров — байты, прочитанные к моменту отказа).
        actual: u64,
        /// Допустимый максимум.
        max: u64,
    },
    /// Запись архива недопустима (zip-slip, симлинк, лишний файл…).
    #[error("unsafe entry {path:?}: {issue:?}")]
    UnsafeEntry {
        /// Имя записи (с заменой не-UTF-8 байтов на U+FFFD); пусто для `Overlapping`.
        path: String,
        /// Причина.
        issue: EntryIssue,
    },
    /// `manifest.json` нет, он не JSON, не проходит строгий разбор или проверки полей.
    #[error("bad manifest: {0}")]
    BadManifest(String),
    /// `format_version` вне поддерживаемого диапазона.
    #[error("unsupported format_version {found}, supported {min}..={max}")]
    UnsupportedFormat {
        /// Версия формата пакета.
        found: u32,
        /// Минимальная поддерживаемая.
        min: u32,
        /// Максимальная поддерживаемая (`mpt_core::model::FORMAT_VERSION`).
        max: u32,
    },
    /// `min_app_version` пакета выше версии приложения (сравнение — ADR-31 п. 4).
    #[error("package requires app {required}, current is {current}")]
    AppTooOld {
        /// `min_app_version` пакета.
        required: String,
        /// Версия приложения.
        current: String,
    },
    /// Содержимое не совпадает с манифестом.
    #[error("integrity of {path:?}: {issue:?}")]
    Integrity {
        /// Путь в пакете (`content_hash` — `manifest.json`).
        path: String,
        /// Причина.
        issue: IntegrityIssue,
    },
    /// JSON содержимого (`lexicon.json`, урок, экзамен) не разбирается строго или нарушает
    /// ссылочные правила (ADR-31 п. 5).
    #[error("bad content in {path}: {detail}")]
    BadContent {
        /// Путь в пакете.
        path: String,
        /// Техническое описание.
        detail: String,
    },
    /// Установлена более новая версия курса (ADR-31 п. 3).
    #[error("installed version {installed} is newer than {incoming}")]
    Downgrade {
        /// Установленная версия.
        installed: String,
        /// Версия пакета.
        incoming: String,
    },
}

/// Лимит из [`crate::Limits`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LimitKind {
    /// Размер файла `.mpt`.
    ArchiveSize,
    /// Число записей в центральном каталоге.
    EntryCount,
    /// Сумма распакованных размеров.
    TotalSize,
    /// Размер одной записи.
    EntrySize,
    /// Размер JSON-записи (разбирается в памяти).
    JsonSize,
    /// Коэффициент сжатия записи.
    CompressionRatio,
}

impl LimitKind {
    /// Значение для `details.limit`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ArchiveSize => "archive_size",
            Self::EntryCount => "entry_count",
            Self::TotalSize => "total_size",
            Self::EntrySize => "entry_size",
            Self::JsonSize => "json_size",
            Self::CompressionRatio => "compression_ratio",
        }
    }
}

/// Почему запись архива недопустима.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntryIssue {
    /// Имя не ASCII-печатное (не UTF-8, управляющие символы, пробелы, не-ASCII).
    InvalidName,
    /// В имени `\`.
    Backslash,
    /// Абсолютный путь: начинается с `/` или с буквы диска (`C:`).
    Absolute,
    /// Сегмент `..`, `.` или пустой сегмент (`a//b`, завершающий `/`).
    Traversal,
    /// Симлинк (Unix-режим `S_IFLNK`).
    Symlink,
    /// Не обычный файл: каталог, устройство, FIFO.
    NotRegularFile,
    /// Зашифрованная запись.
    Encrypted,
    /// Метод сжатия не Stored и не Deflate.
    UnsupportedCompression,
    /// Повтор имени (с учётом регистра ASCII).
    Duplicate,
    /// Путь не из белого списка раскладки пакета (ADR-31 п. 5).
    UnexpectedFile,
    /// Данные записей перекрываются (приём zip-бомб).
    Overlapping,
}

impl EntryIssue {
    /// Значение для `details.issue`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidName => "invalid_name",
            Self::Backslash => "backslash",
            Self::Absolute => "absolute",
            Self::Traversal => "traversal",
            Self::Symlink => "symlink",
            Self::NotRegularFile => "not_regular_file",
            Self::Encrypted => "encrypted",
            Self::UnsupportedCompression => "unsupported_compression",
            Self::Duplicate => "duplicate",
            Self::UnexpectedFile => "unexpected_file",
            Self::Overlapping => "overlapping",
        }
    }
}

/// Расхождение содержимого и манифеста.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IntegrityIssue {
    /// Путь есть в `manifest.files`, но записи нет в архиве.
    MissingFile,
    /// Запись есть в архиве, но её нет в `manifest.files`.
    UnlistedFile,
    /// Значение в `files` не `sha256:<64 hex в нижнем регистре>`.
    BadHashFormat,
    /// SHA-256 записи не совпал с `files`.
    HashMismatch,
    /// `content_hash` не совпал с пересчитанным по `files`.
    ContentHashMismatch,
}

impl IntegrityIssue {
    /// Значение для `details.issue`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MissingFile => "missing_file",
            Self::UnlistedFile => "unlisted_file",
            Self::BadHashFormat => "bad_hash_format",
            Self::HashMismatch => "hash_mismatch",
            Self::ContentHashMismatch => "content_hash_mismatch",
        }
    }
}
