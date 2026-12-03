//! Golden-снимки разбора `lesson.md` (T-102.6): удачные уроки и урок со всеми ошибками.
//!
//! Снимки лежат в `tests/golden/snapshots`; обновляются
//! `INSTA_UPDATE=always cargo test -p mpt-core --test golden`, проверяются глазами против
//! ADR-27 и коммитятся. Тесты читают исходники из `tests/golden/<case>`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::PathBuf;

use mpt_core::markup::{
    Diagnostic, LessonContext, MediaKind, ParsedLesson, Severity, parse_lesson, parse_yaml,
};
use mpt_core::model::{LexiconEntry, QuizItem, Rule};
use serde_json::{Value, json};

/// Id курса всех golden-кейсов.
const COURSE_ID: &str = "org.example.golden";

/// Коды, по одному экземпляру которых обязан дать кейс `errors`.
const ERROR_CODES: &[&str] = &[
    "markup.unclosed_container",
    "markup.unknown_container",
    "markup.unknown_entry",
    "markup.ref_kind_mismatch",
    "markup.multiple_refs",
    "markup.unknown_rule",
    "markup.unknown_attr",
    "markup.invalid_attr_value",
    "markup.unsupported",
    "markup.display_math_inline",
    "markup.span_splits_word",
    "markup.external_media",
    "markup.unknown_quiz_item",
];

/// Путь к файлу кейса.
fn case_path(case: &str, file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(case)
        .join(file)
}

/// Читает обязательный файл кейса.
fn read(case: &str, file: &str) -> String {
    let path = case_path(case, file);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("не читается {}: {e}", path.display()))
}

/// Читает необязательный файл кейса.
fn read_optional(case: &str, file: &str) -> Option<String> {
    let path = case_path(case, file);
    if path.exists() {
        Some(
            fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("не читается {}: {e}", path.display())),
        )
    } else {
        None
    }
}

/// Разбирает `lexicon.yaml` кейса.
fn entries(case: &str) -> Vec<LexiconEntry> {
    parse_yaml(&read(case, "lexicon.yaml"))
        .unwrap_or_else(|d| panic!("lexicon.yaml кейса `{case}`: {d}"))
}

/// Разбирает `rules.yaml` кейса (файла может не быть).
fn rules(case: &str) -> Vec<Rule> {
    read_optional(case, "rules.yaml")
        .map(|yaml| parse_yaml(&yaml).unwrap_or_else(|d| panic!("rules.yaml кейса `{case}`: {d}")))
        .unwrap_or_default()
}

/// Разбирает `quiz.yaml` кейса (файла может не быть).
fn quiz(case: &str) -> Vec<QuizItem> {
    read_optional(case, "quiz.yaml")
        .map(|yaml| parse_yaml(&yaml).unwrap_or_else(|d| panic!("quiz.yaml кейса `{case}`: {d}")))
        .unwrap_or_default()
}

/// Разбирает урок кейса с контекстом его курса.
fn parse_case(case: &str, content_lang: &str) -> Result<ParsedLesson, Vec<Diagnostic>> {
    let source = read(case, "lesson.md");
    let entries = entries(case);
    let rules = rules(case);
    let quiz = quiz(case);
    let ctx = LessonContext {
        course_id: COURSE_ID,
        content_lang,
        entries: &entries,
        rules: &rules,
        quiz: &quiz,
    };
    parse_lesson(&source, &ctx)
}

/// Диагностики в виде строк `Display`, по одной на строку.
fn render(diags: &[Diagnostic]) -> String {
    diags
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Медиафайлы урока для снимка: путь, вид и позиция.
fn media_json(parsed: &ParsedLesson) -> Vec<Value> {
    parsed
        .media
        .iter()
        .map(|item| {
            let kind = match item.kind {
                MediaKind::Audio => "audio",
                MediaKind::Image => "image",
            };
            json!({
                "path": item.path,
                "kind": kind,
                "pos": item.pos.to_string(),
            })
        })
        .collect()
}

/// Снимок удачного кейса: урок, медиа и предупреждения.
fn snapshot_success(case: &str, content_lang: &str) {
    let parsed = match parse_case(case, content_lang) {
        Ok(parsed) => parsed,
        Err(diags) => panic!(
            "кейс `{case}` должен разбираться без ошибок, диагностики:\n{}",
            render(&diags)
        ),
    };
    let value = json!({
        "lesson": parsed.lesson,
        "media": media_json(&parsed),
        "warnings": parsed.warnings.iter().map(ToString::to_string).collect::<Vec<_>>(),
    });
    insta::with_settings!({ snapshot_path => "golden/snapshots", prepend_module_to_snapshot => false }, {
        insta::assert_json_snapshot!(case, value);
    });
}

#[test]
fn en_story_snapshot() {
    snapshot_success("en-story", "en");
}

#[test]
fn math_energy_snapshot() {
    snapshot_success("math-energy", "ru");
}

#[test]
fn errors_snapshot() {
    let diags = match parse_case("errors", "en") {
        Ok(_) => panic!("кейс `errors` должен возвращать Err"),
        Err(diags) => diags,
    };
    let text = render(&diags);
    insta::with_settings!({ snapshot_path => "golden/snapshots", prepend_module_to_snapshot => false }, {
        insta::assert_snapshot!("errors", text);
    });

    assert!(
        diags.iter().any(|d| d.severity() == Severity::Error),
        "в кейсе `errors` нет ни одной ошибки:\n{text}"
    );
    assert!(
        diags.windows(2).all(|w| w[0].pos <= w[1].pos),
        "диагностики не отсортированы по позиции:\n{text}"
    );
    for code in ERROR_CODES {
        let count = diags.iter().filter(|d| d.kind.code() == *code).count();
        assert_eq!(
            count, 1,
            "ожидалась ровно одна диагностика `{code}`, найдено {count}:\n{text}"
        );
    }
}
