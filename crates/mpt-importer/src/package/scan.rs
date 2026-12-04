//! Шаги 2–3: центральный каталог, имена, типы, методы сжатия и заявленные размеры.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek};

use mpt_core::validate::is_valid_id;
use zip::{CompressionMethod, ZipArchive};

use crate::{EntryIssue, ImportError, LimitKind, Limits};

/// Запись архива, прошедшая проверки шага 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Entry {
    /// Индекс в центральном каталоге.
    pub(crate) index: usize,
    /// Заявленный распакованный размер.
    pub(crate) size: u64,
    /// Заявленный сжатый размер (для проверки коэффициента).
    pub(crate) compressed_size: u64,
}

/// Результат шага 3: записи по имени и в порядке архива.
#[derive(Debug)]
pub(crate) struct Scanned {
    /// Все допустимые записи, ключ — путь в пакете.
    pub(crate) entries: BTreeMap<String, Entry>,
    /// Пути в порядке центрального каталога (для поиска первой лишней записи).
    pub(crate) order: Vec<String>,
}

impl Scanned {
    /// Запись `manifest.json` (шаг 4 проверяет её наличие).
    pub(crate) fn manifest(&self) -> Option<Entry> {
        self.entries.get("manifest.json").copied()
    }
}

/// Проверяет каждую запись центрального каталога, не распаковывая данные.
pub(crate) fn scan<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    limits: &Limits,
) -> Result<Scanned, ImportError> {
    let mut entries = BTreeMap::new();
    let mut order = Vec::with_capacity(archive.len());
    let mut seen = BTreeSet::new();
    let mut total = 0_u64;

    for index in 0..archive.len() {
        let file = archive
            .by_index_raw(index)
            .map_err(|err| ImportError::NotAPackage(err.to_string()))?;
        let raw_name = file.name_raw();
        let lossy = String::from_utf8_lossy(raw_name).into_owned();

        if file.is_symlink() {
            return Err(unsafe_entry(lossy, EntryIssue::Symlink));
        }
        if file.is_dir() {
            return Err(unsafe_entry(lossy, EntryIssue::NotRegularFile));
        }
        if let Some(mode) = file.unix_mode()
            && mode & 0o170_000 != 0o100_000
        {
            return Err(unsafe_entry(lossy, EntryIssue::NotRegularFile));
        }
        if file.encrypted() {
            return Err(unsafe_entry(lossy, EntryIssue::Encrypted));
        }
        if !matches!(
            file.compression(),
            CompressionMethod::Stored | CompressionMethod::Deflated
        ) {
            return Err(unsafe_entry(lossy, EntryIssue::UnsupportedCompression));
        }

        let path = match name_syntax(raw_name) {
            Ok(name) => name,
            Err(issue) => return Err(unsafe_entry(lossy.clone(), issue)),
        };

        // Дубликат проверяется до белого списка: иначе он недостижим — все разрешённые
        // имена уже в нижнем регистре, а пара вида `Lexicon.json`/`lexicon.json` должна давать
        // `Duplicate` (тесты T-201.2), а не `UnexpectedFile`.
        let lower = path.to_ascii_lowercase();
        if !seen.insert(lower) {
            return Err(unsafe_entry(path.to_owned(), EntryIssue::Duplicate));
        }
        if !is_allowed_path(path) {
            return Err(unsafe_entry(path.to_owned(), EntryIssue::UnexpectedFile));
        }

        let size = file.size();
        let compressed_size = file.compressed_size();
        if size > limits.max_entry_bytes {
            return Err(ImportError::LimitExceeded {
                limit: LimitKind::EntrySize,
                actual: size,
                max: limits.max_entry_bytes,
            });
        }
        if path.ends_with(".json") && size > limits.max_json_bytes {
            return Err(ImportError::LimitExceeded {
                limit: LimitKind::JsonSize,
                actual: size,
                max: limits.max_json_bytes,
            });
        }
        total = total.saturating_add(size);
        if total > limits.max_total_bytes {
            return Err(ImportError::LimitExceeded {
                limit: LimitKind::TotalSize,
                actual: total,
                max: limits.max_total_bytes,
            });
        }

        entries.insert(
            path.to_owned(),
            Entry {
                index,
                size,
                compressed_size,
            },
        );
        order.push(path.to_owned());
    }

    Ok(Scanned { entries, order })
}

fn unsafe_entry(path: String, issue: EntryIssue) -> ImportError {
    ImportError::UnsafeEntry { path, issue }
}

/// Проверка имени по сырым байтам (п. 3c).
fn name_syntax(raw: &[u8]) -> Result<&str, EntryIssue> {
    if raw.is_empty() || raw.iter().any(|byte| !(0x21..=0x7e).contains(byte)) {
        return Err(EntryIssue::InvalidName);
    }
    if raw.contains(&b'\\') {
        return Err(EntryIssue::Backslash);
    }
    if raw[0] == b'/' || (raw[0].is_ascii_alphabetic() && raw.get(1) == Some(&b':')) {
        return Err(EntryIssue::Absolute);
    }
    let name = std::str::from_utf8(raw).map_err(|_| EntryIssue::InvalidName)?;
    if name
        .split('/')
        .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return Err(EntryIssue::Traversal);
    }
    Ok(name)
}

/// Белый список путей пакета (ADR-31 п. 5).
pub(crate) fn is_allowed_path(name: &str) -> bool {
    name == "manifest.json"
        || name == "lexicon.json"
        || lesson_or_exam_path(name)
        || is_media_path(name)
}

fn lesson_or_exam_path(name: &str) -> bool {
    for (prefix, suffix) in [("lessons/", ".json"), ("exams/", ".json")] {
        let Some(rest) = name.strip_prefix(prefix) else {
            continue;
        };
        let Some(id) = rest.strip_suffix(suffix) else {
            continue;
        };
        if !id.contains('/') && is_valid_id(id) {
            return true;
        }
    }
    false
}

/// `media/<16 строчных hex>.(m4a|webp|png|svg)`.
pub(crate) fn is_media_path(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("media/") else {
        return false;
    };
    let Some((stem, extension)) = rest.rsplit_once('.') else {
        return false;
    };
    stem.len() == 16
        && stem
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        && matches!(extension, "m4a" | "webp" | "png" | "svg")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_paths_require_lowercase_hex_stem_and_known_extension() {
        assert!(is_media_path("media/0123456789abcdef.m4a"));
        assert!(is_media_path("media/0123456789abcdef.svg"));
        assert!(!is_media_path("media/0123456789ABCDEF.png"));
        assert!(!is_media_path("media/0123456789abcde.png"));
        assert!(!is_media_path("media/x.exe"));
        assert!(!is_media_path("media/0123456789abcdef.png/x"));
    }

    #[test]
    fn whitelist_accepts_only_documented_paths() {
        for path in [
            "manifest.json",
            "lexicon.json",
            "lessons/park.json",
            "lessons/01-knight.json",
            "exams/unit-1.json",
            "media/0123456789abcdef.webp",
        ] {
            assert!(is_allowed_path(path), "expected {path} to be allowed");
        }
        for path in [
            "Manifest.json",
            "lessons/Park.json",
            "lessons/x/y.json",
            "templates/a.json",
            "games/robot/main.js",
            "media/0123456789abcdef.jpg",
        ] {
            assert!(!is_allowed_path(path), "expected {path} to be rejected");
        }
    }
}
