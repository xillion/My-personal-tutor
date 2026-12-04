//! Сборка пакета `.mpt` (T-106): развёртывание пулов экзаменов и хэши содержимого
//! (`docs/02_COURSE_FORMAT.md` §3.1).
//!
//! IO здесь нет: файлы пакета собирает `mptc` (`crates/mptc/src/build.rs`), а этот модуль
//! только раскладывает экзамен по урокам и считает SHA-256. Вход и выход детерминированы.

use std::collections::BTreeMap;

use sha2::{Digest, Sha256};

use crate::model::{CompiledExam, CompiledPool, ExamSpec, QuizItem, QuizRef};
use crate::validate::glob_match;

/// Разворачивает пулы экзамена. `quizzes` — уроки в порядке курса:
/// (путь `quiz.yaml` от корня курса, например `lessons/01-knight/quiz.yaml`; id урока;
/// упражнения).
///
/// Для каждого пула в порядке спецификации файлы `quizzes` перебираются в переданном порядке;
/// участвует файл, подходящий под `glob_match(&pool.from, path)`. Упражнения берутся в порядке
/// файла и фильтруются по `pool.types` (нет фильтра — все). Валидации здесь нет: `pick` уже
/// проверил `mpt_core::validate`, функция не паникует.
#[must_use]
pub fn compile_exam(spec: &ExamSpec, quizzes: &[(&str, &str, &[QuizItem])]) -> CompiledExam {
    let pools = spec
        .pools
        .iter()
        .map(|pool| {
            let mut items = Vec::new();
            for (path, lesson, quiz) in quizzes {
                if !glob_match(&pool.from, path) {
                    continue;
                }
                for item in *quiz {
                    if pool
                        .types
                        .as_ref()
                        .is_none_or(|types| types.contains(&item.quiz_type()))
                    {
                        items.push(QuizRef {
                            lesson: (*lesson).to_owned(),
                            item: item.id().to_owned(),
                        });
                    }
                }
            }
            CompiledPool {
                pick: pool.pick,
                items,
            }
        })
        .collect();

    CompiledExam {
        id: spec.id.clone(),
        kind: spec.kind,
        title: spec.title.clone(),
        pools,
        shuffle: spec.shuffle,
        pass_ratio: spec.pass_ratio,
        time_limit_min: spec.time_limit_min,
    }
}

/// `sha256:<64 hex>` от байтов.
#[must_use]
pub fn sha256_tag(bytes: &[u8]) -> String {
    format!("sha256:{}", hex_lower(&Sha256::digest(bytes)))
}

/// `content_hash` пакета по карте `files` манифеста (путь → `sha256:<hex>`).
///
/// SHA-256 от UTF-8 байтов `path + "\n" + hash + "\n"` для каждой пары в порядке `BTreeMap`;
/// результат — `sha256:<hex>` в нижнем регистре.
#[must_use]
pub fn content_hash(files: &BTreeMap<String, String>) -> String {
    let mut hasher = Sha256::new();
    for (path, hash) in files {
        hasher.update(path.as_bytes());
        hasher.update(b"\n");
        hasher.update(hash.as_bytes());
        hasher.update(b"\n");
    }
    format!("sha256:{}", hex_lower(&hasher.finalize()))
}

/// Нижний hex без отдельного крейта.
fn hex_lower(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use crate::model::{ExamKind, ExamPool, LocalizedText, QuizType};

    fn title() -> LocalizedText {
        BTreeMap::from([("ru".to_owned(), "Проверка".to_owned())])
    }

    fn item(id: &str, kind: &str) -> QuizItem {
        let json = match kind {
            "single_choice" => format!(
                r#"{{"type":"single_choice","id":"{id}","options":["a","b"],"answer":0,"targets":[]}}"#
            ),
            "type_answer" => {
                format!(r#"{{"type":"type_answer","id":"{id}","accept":["a"],"targets":[]}}"#)
            }
            other => panic!("unknown quiz type {other}"),
        };
        serde_json::from_str(&json).expect("quiz item")
    }

    #[test]
    fn compile_exam_filters_by_glob_and_types_in_course_order() {
        let spec = ExamSpec {
            id: "unit-1".to_owned(),
            kind: ExamKind::Minor,
            title: title(),
            pools: vec![
                ExamPool {
                    from: "lessons/01-knight/quiz.yaml".to_owned(),
                    pick: 2,
                    types: None,
                },
                ExamPool {
                    from: "lessons/*/quiz.yaml".to_owned(),
                    pick: 1,
                    types: Some(vec![QuizType::TypeAnswer]),
                },
            ],
            shuffle: true,
            pass_ratio: 0.7,
            time_limit_min: Some(15),
        };
        let knight = vec![
            item("k-single", "single_choice"),
            item("k-answer", "type_answer"),
        ];
        let castle = vec![
            item("c-single", "single_choice"),
            item("c-answer", "type_answer"),
        ];
        let quizzes = [
            ("lessons/01-knight/quiz.yaml", "knight", knight.as_slice()),
            ("lessons/02-castle/quiz.yaml", "castle", castle.as_slice()),
        ];

        let compiled = compile_exam(&spec, &quizzes);

        assert_eq!(compiled.id, "unit-1");
        assert_eq!(compiled.kind, ExamKind::Minor);
        assert_eq!(compiled.title, title());
        assert!(compiled.shuffle);
        assert_eq!(compiled.pass_ratio, 0.7);
        assert_eq!(compiled.time_limit_min, Some(15));
        assert_eq!(compiled.pools.len(), 2);
        assert_eq!(compiled.pools[0].pick, 2);
        assert_eq!(
            compiled.pools[0].items,
            vec![
                QuizRef {
                    lesson: "knight".to_owned(),
                    item: "k-single".to_owned(),
                },
                QuizRef {
                    lesson: "knight".to_owned(),
                    item: "k-answer".to_owned(),
                },
            ]
        );
        assert_eq!(compiled.pools[1].pick, 1);
        assert_eq!(
            compiled.pools[1].items,
            vec![
                QuizRef {
                    lesson: "knight".to_owned(),
                    item: "k-answer".to_owned(),
                },
                QuizRef {
                    lesson: "castle".to_owned(),
                    item: "c-answer".to_owned(),
                },
            ]
        );
    }

    #[test]
    fn compile_exam_without_matches_yields_empty_pool() {
        let spec = ExamSpec {
            id: "unit-1".to_owned(),
            kind: ExamKind::Major,
            title: title(),
            pools: vec![ExamPool {
                from: "nowhere/*/quiz.yaml".to_owned(),
                pick: 3,
                types: Some(vec![QuizType::Numeric]),
            }],
            shuffle: false,
            pass_ratio: 1.0,
            time_limit_min: None,
        };
        let quiz = [item("q1", "single_choice")];
        let quizzes = [("lessons/01/quiz.yaml", "one", quiz.as_slice())];

        let compiled = compile_exam(&spec, &quizzes);

        assert_eq!(compiled.pools.len(), 1);
        assert!(compiled.pools[0].items.is_empty());
        assert_eq!(compiled.pools[0].pick, 3);
    }

    #[test]
    fn content_hash_of_empty_map_is_sha256_of_empty_input() {
        assert_eq!(
            content_hash(&BTreeMap::new()),
            "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn content_hash_hashes_path_and_hash_lines_in_map_order() {
        let files = BTreeMap::from([
            ("lexicon.json".to_owned(), sha256_tag(b"two")),
            ("lessons/knight.json".to_owned(), sha256_tag(b"one")),
        ]);
        assert_eq!(
            content_hash(&files),
            "sha256:07d59544a374c88d7f0d1182d71769e4a6f1ccc0588f92f909e18af00b4da0f7"
        );
    }

    #[test]
    fn sha256_tag_matches_known_digest() {
        assert_eq!(
            sha256_tag(b"abc"),
            "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
