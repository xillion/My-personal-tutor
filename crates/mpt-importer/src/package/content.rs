//! Шаг 8: строгий разбор JSON содержимого и ссылочные проверки.

use std::collections::{BTreeMap, BTreeSet};

use mpt_core::model::{CompiledExam, CompiledLesson, CompiledLexicon, Manifest};
use mpt_core::validate::is_valid_id;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::scan::is_media_path;
use crate::{ImportError, ImportPhase, ImportProgress};

/// Разбирает `lexicon.json`, уроки и экзамены, проверяет id, псевдонимы, ссылки и медиа.
pub(crate) fn validate(
    manifest: &Manifest,
    json: &BTreeMap<String, Vec<u8>>,
    progress: &mut dyn FnMut(ImportProgress),
) -> Result<CompiledLexicon, ImportError> {
    let total = json.len() as u64;
    let mut done = 0_u64;

    let lexicon_bytes = json
        .get("lexicon.json")
        .ok_or_else(|| ImportError::BadContent {
            path: "lexicon.json".to_owned(),
            detail: "missing lexicon.json".to_owned(),
        })?;
    check_referenced_media("lexicon.json", lexicon_bytes, &manifest.files)?;
    let lexicon: CompiledLexicon = parse("lexicon.json", lexicon_bytes)?;
    check_lexicon(&lexicon)?;
    done += 1;
    progress(ImportProgress {
        phase: ImportPhase::Verifying,
        done,
        total,
    });

    let mut lesson_quizzes: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for lesson_ref in &manifest.lessons {
        let bytes = json
            .get(&lesson_ref.file)
            .ok_or_else(|| ImportError::BadContent {
                path: lesson_ref.file.clone(),
                detail: "missing lesson content".to_owned(),
            })?;
        check_referenced_media(&lesson_ref.file, bytes, &manifest.files)?;
        let lesson: CompiledLesson = parse(&lesson_ref.file, bytes)?;
        if lesson.id != lesson_ref.id {
            return Err(ImportError::BadContent {
                path: lesson_ref.file.clone(),
                detail: format!(
                    "lesson id {:?} does not match manifest id {:?}",
                    lesson.id, lesson_ref.id
                ),
            });
        }
        lesson_quizzes.insert(
            lesson.id.clone(),
            lesson
                .quiz
                .iter()
                .map(|item| item.id().to_owned())
                .collect(),
        );
        done += 1;
        progress(ImportProgress {
            phase: ImportPhase::Verifying,
            done,
            total,
        });
    }

    for exam_ref in &manifest.exams {
        let bytes = json
            .get(&exam_ref.file)
            .ok_or_else(|| ImportError::BadContent {
                path: exam_ref.file.clone(),
                detail: "missing exam content".to_owned(),
            })?;
        let exam: CompiledExam = parse(&exam_ref.file, bytes)?;
        if exam.id != exam_ref.id {
            return Err(ImportError::BadContent {
                path: exam_ref.file.clone(),
                detail: format!(
                    "exam id {:?} does not match manifest id {:?}",
                    exam.id, exam_ref.id
                ),
            });
        }
        check_exam_refs(&exam, &lesson_quizzes)?;
        done += 1;
        progress(ImportProgress {
            phase: ImportPhase::Verifying,
            done,
            total,
        });
    }

    check_unreferenced(manifest)?;
    Ok(lexicon)
}

fn parse<T: DeserializeOwned>(path: &str, bytes: &[u8]) -> Result<T, ImportError> {
    serde_json::from_slice(bytes).map_err(|err| ImportError::BadContent {
        path: path.to_owned(),
        detail: err.to_string(),
    })
}

fn check_lexicon(lexicon: &CompiledLexicon) -> Result<(), ImportError> {
    let mut ids = BTreeSet::new();
    for entry in &lexicon.entries {
        if !is_valid_id(entry.id()) {
            return Err(bad_lexicon(format!("invalid entry id {:?}", entry.id())));
        }
        if !ids.insert(entry.id()) {
            return Err(bad_lexicon(format!("duplicate entry id {:?}", entry.id())));
        }
    }

    let mut aliases = BTreeSet::new();
    for entry in &lexicon.entries {
        for alias in entry.aliases() {
            if !is_valid_id(alias) {
                return Err(bad_lexicon(format!(
                    "invalid alias {alias:?} of entry {:?}",
                    entry.id()
                )));
            }
            if ids.contains(alias.as_str()) {
                return Err(bad_lexicon(format!(
                    "alias {alias:?} of entry {:?} equals an entry id",
                    entry.id()
                )));
            }
            if !aliases.insert(alias.as_str()) {
                return Err(bad_lexicon(format!("duplicate alias {alias:?}")));
            }
        }
    }
    Ok(())
}

fn bad_lexicon(detail: String) -> ImportError {
    ImportError::BadContent {
        path: "lexicon.json".to_owned(),
        detail,
    }
}

fn check_exam_refs(
    exam: &CompiledExam,
    lesson_quizzes: &BTreeMap<String, BTreeSet<String>>,
) -> Result<(), ImportError> {
    for pool in &exam.pools {
        for item in &pool.items {
            let Some(quizzes) = lesson_quizzes.get(&item.lesson) else {
                return Err(ImportError::BadContent {
                    path: format!("exams/{}.json", exam.id),
                    detail: format!(
                        "exam {:?} references unknown lesson {:?}",
                        exam.id, item.lesson
                    ),
                });
            };
            if !quizzes.contains(&item.item) {
                return Err(ImportError::BadContent {
                    path: format!("exams/{}.json", exam.id),
                    detail: format!(
                        "exam {:?} references unknown quiz item {:?} in lesson {:?}",
                        exam.id, item.item, item.lesson
                    ),
                });
            }
        }
    }
    Ok(())
}

/// Любая JSON-строка, совпавшая с шаблоном медиа, должна быть в `files`.
fn check_referenced_media(
    path: &str,
    bytes: &[u8],
    files: &BTreeMap<String, String>,
) -> Result<(), ImportError> {
    let value: Value = parse(path, bytes)?;
    let mut stack = vec![&value];
    while let Some(value) = stack.pop() {
        match value {
            Value::String(string) => check_media_string(path, string, files)?,
            Value::Array(items) => stack.extend(items),
            Value::Object(map) => {
                for (key, value) in map {
                    check_media_string(path, key, files)?;
                    stack.push(value);
                }
            }
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }
    Ok(())
}

fn check_media_string(
    path: &str,
    string: &str,
    files: &BTreeMap<String, String>,
) -> Result<(), ImportError> {
    if is_media_path(string) && !files.contains_key(string) {
        return Err(ImportError::BadContent {
            path: path.to_owned(),
            detail: format!("media file {string:?} is missing from files"),
        });
    }
    Ok(())
}

fn check_unreferenced(manifest: &Manifest) -> Result<(), ImportError> {
    let lesson_files: BTreeSet<&str> = manifest
        .lessons
        .iter()
        .map(|lesson| lesson.file.as_str())
        .collect();
    let exam_files: BTreeSet<&str> = manifest
        .exams
        .iter()
        .map(|exam| exam.file.as_str())
        .collect();

    for path in manifest.files.keys() {
        if path.starts_with("lessons/") && !lesson_files.contains(path.as_str()) {
            return Err(ImportError::BadContent {
                path: path.clone(),
                detail: "unreferenced lesson file".to_owned(),
            });
        }
        if path.starts_with("exams/") && !exam_files.contains(path.as_str()) {
            return Err(ImportError::BadContent {
                path: path.clone(),
                detail: "unreferenced exam file".to_owned(),
            });
        }
    }
    Ok(())
}
