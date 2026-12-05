//! Шаги 4–5: нестрогий заголовок манифеста, строгий разбор и проверки полей.

use std::collections::BTreeSet;
use std::io::{Read, Seek};

use mpt_core::model::{FORMAT_VERSION, Manifest};
use mpt_core::validate::{is_course_id, is_semver, is_valid_id};
use serde::Deserialize;
use zip::ZipArchive;

use super::scan::Entry;
use crate::version::MIN_FORMAT_VERSION;
use crate::{ImportError, LimitKind, check_app_version};

/// Только поля, нужные до строгого разбора (ADR-25, §4 формата).
#[derive(Debug, Deserialize)]
struct ManifestHead {
    format_version: u32,
    min_app_version: String,
}

/// Читает `manifest.json`, проверяет `format_version`/`min_app_version` и разбирает строго.
pub(crate) fn read<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    entry: Entry,
    limits: &crate::Limits,
    app_version: &str,
) -> Result<Manifest, ImportError> {
    let file = archive
        .by_index(entry.index)
        .map_err(|err| ImportError::NotAPackage(err.to_string()))?;
    let limit = limits.max_json_bytes.saturating_add(1);
    let mut bytes = Vec::new();
    file.take(limit)
        .read_to_end(&mut bytes)
        .map_err(|err| ImportError::NotAPackage(err.to_string()))?;
    if bytes.len() as u64 > limits.max_json_bytes {
        return Err(ImportError::LimitExceeded {
            limit: LimitKind::JsonSize,
            actual: bytes.len() as u64,
            max: limits.max_json_bytes,
        });
    }

    let head: ManifestHead =
        serde_json::from_slice(&bytes).map_err(|err| ImportError::BadManifest(err.to_string()))?;
    if !(MIN_FORMAT_VERSION..=FORMAT_VERSION).contains(&head.format_version) {
        return Err(ImportError::UnsupportedFormat {
            found: head.format_version,
            min: MIN_FORMAT_VERSION,
            max: FORMAT_VERSION,
        });
    }
    check_app_version(&head.min_app_version, app_version)?;

    serde_json::from_slice(&bytes).map_err(|err| ImportError::BadManifest(err.to_string()))
}

/// Проверки полей манифеста (п. 5).
pub(crate) fn validate(manifest: &Manifest) -> Result<(), ImportError> {
    if !is_course_id(&manifest.id) {
        return Err(bad(format!("invalid course id {:?}", manifest.id)));
    }
    if let Some(first) = manifest.id.split('.').next()
        && is_reserved_windows_name(first)
    {
        return Err(bad(format!(
            "course id starts with reserved Windows name {first:?}"
        )));
    }
    if !is_semver(&manifest.version) {
        return Err(bad(format!(
            "invalid course version {:?}",
            manifest.version
        )));
    }
    if manifest.lessons.is_empty() {
        return Err(bad("lessons must not be empty"));
    }

    let mut lesson_ids = BTreeSet::new();
    for lesson in &manifest.lessons {
        check_id(&lesson.id, "lesson")?;
        if !lesson_ids.insert(lesson.id.as_str()) {
            return Err(bad(format!("duplicate lesson id {:?}", lesson.id)));
        }
        let expected = format!("lessons/{}.json", lesson.id);
        if lesson.file != expected {
            return Err(bad(format!(
                "lesson {:?} file must be {expected:?}, found {:?}",
                lesson.id, lesson.file
            )));
        }
    }

    let mut exam_ids = BTreeSet::new();
    for exam in &manifest.exams {
        check_id(&exam.id, "exam")?;
        if !exam_ids.insert(exam.id.as_str()) {
            return Err(bad(format!("duplicate exam id {:?}", exam.id)));
        }
        let expected = format!("exams/{}.json", exam.id);
        if exam.file != expected {
            return Err(bad(format!(
                "exam {:?} file must be {expected:?}, found {:?}",
                exam.id, exam.file
            )));
        }
    }

    if manifest.files.contains_key("manifest.json") {
        return Err(bad("files must not contain manifest.json"));
    }
    if !manifest.files.contains_key("lexicon.json") {
        return Err(bad("files must contain lexicon.json"));
    }
    for lesson in &manifest.lessons {
        if !manifest.files.contains_key(&lesson.file) {
            return Err(bad(format!(
                "files must contain lesson file {:?}",
                lesson.file
            )));
        }
    }
    for exam in &manifest.exams {
        if !manifest.files.contains_key(&exam.file) {
            return Err(bad(format!("files must contain exam file {:?}", exam.file)));
        }
    }
    Ok(())
}

fn check_id(id: &str, what: &str) -> Result<(), ImportError> {
    // Id урока/экзамена — имя файла `lessons/<id>.json`: зарезервированное имя Windows
    // (`con`, `nul`, …) там не записывается, курс установился бы битым.
    if is_reserved_windows_name(id) {
        return Err(bad(format!("{what} id {id:?} is a reserved Windows name")));
    }
    if is_valid_id(id) {
        Ok(())
    } else {
        Err(bad(format!("invalid {what} id {id:?}")))
    }
}

fn bad(detail: impl Into<String>) -> ImportError {
    ImportError::BadManifest(detail.into())
}

fn is_reserved_windows_name(label: &str) -> bool {
    matches!(
        label.to_ascii_lowercase().as_str(),
        "con"
            | "prn"
            | "aux"
            | "nul"
            | "com1"
            | "com2"
            | "com3"
            | "com4"
            | "com5"
            | "com6"
            | "com7"
            | "com8"
            | "com9"
            | "lpt1"
            | "lpt2"
            | "lpt3"
            | "lpt4"
            | "lpt5"
            | "lpt6"
            | "lpt7"
            | "lpt8"
            | "lpt9"
    )
}
