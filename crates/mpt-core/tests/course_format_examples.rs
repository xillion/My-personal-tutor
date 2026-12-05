//! Примеры из `docs/02_COURSE_FORMAT.md` разбираются типами `mpt-core::model` и переживают
//! round-trip serde (T-101). Примеры читаются из самого документа (`include_str!`), поэтому
//! документ и код не разъедутся незаметно.
//!
//! YAML — `serde-saphyr` (ADR-25), JSON — `serde_json`.

#![allow(clippy::expect_used, clippy::panic)] // помощники тестов, не `#[test]`

use mpt_core::model::{
    Answer, AnswerResult, Block, CompiledExam, CompiledLesson, CompiledLexicon, CourseSource,
    EntryKind, ExamKind, ExamSpec, Inline, LessonFrontmatter, LexiconEntry, Manifest, Normalize,
    NumericForm, QuizBodyView, QuizItem, QuizItemView, QuizType, Rule, TimingsOverride,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::fmt::Debug;

const DOC: &str = include_str!("../../../docs/02_COURSE_FORMAT.md");

/// Блок кода документа: язык и текст.
struct Fence {
    lang: String,
    body: String,
}

fn fences() -> Vec<Fence> {
    let mut out = Vec::new();
    let mut current: Option<Fence> = None;
    for line in DOC.lines() {
        match (&mut current, line.strip_prefix("```")) {
            (None, Some(lang)) => {
                current = Some(Fence {
                    lang: lang.trim().to_owned(),
                    body: String::new(),
                });
            }
            (Some(_), Some("")) => out.extend(current.take()),
            (Some(f), _) => {
                f.body.push_str(line);
                f.body.push('\n');
            }
            (None, None) => {}
        }
    }
    assert!(
        current.is_none(),
        "unclosed code fence in 02_COURSE_FORMAT.md"
    );
    out
}

/// Единственный блок `lang`, чья первая строка начинается с `first_line`.
fn example(lang: &str, first_line: &str) -> String {
    let found: Vec<_> = fences()
        .into_iter()
        .filter(|f| f.lang == lang && f.body.starts_with(first_line))
        .collect();
    assert_eq!(
        found.len(),
        1,
        "expected exactly one ```{lang} block starting with {first_line:?} in 02_COURSE_FORMAT.md"
    );
    found.into_iter().next().map(|f| f.body).unwrap_or_default()
}

/// YAML → T → JSON → T и T → YAML → T дают равные значения.
fn yaml_roundtrip<T>(yaml: &str) -> T
where
    T: DeserializeOwned + Serialize + PartialEq + Debug,
{
    let value: T = serde_saphyr::from_str(yaml).expect("doc example parses");
    let json = serde_json::to_string(&value).expect("to json");
    let back: T = serde_json::from_str(&json).expect("json parses back");
    assert_eq!(back, value, "json round-trip");
    let yaml_out = serde_saphyr::to_string(&value).expect("to yaml");
    let back: T = serde_saphyr::from_str(&yaml_out).expect("yaml parses back");
    assert_eq!(back, value, "yaml round-trip");
    value
}

/// JSON → T → JSON совпадает с исходником как значение: пример в документе канонический.
fn json_roundtrip<T>(json: &str) -> T
where
    T: DeserializeOwned + Serialize + PartialEq + Debug,
{
    let original: serde_json::Value = serde_json::from_str(json).expect("doc example is JSON");
    let value: T = serde_json::from_value(original.clone()).expect("doc example parses");
    let again = serde_json::to_value(&value).expect("to json");
    assert_eq!(
        again, original,
        "serialized form differs from the doc example"
    );
    value
}

fn yaml_err<T: DeserializeOwned + Debug>(yaml: &str) -> String {
    serde_saphyr::from_str::<T>(yaml)
        .expect_err("must be rejected")
        .to_string()
}

#[test]
fn course_yaml_example_roundtrips() {
    let course: CourseSource = yaml_roundtrip(&example("yaml", "format_version: 1"));
    assert_eq!(course.id, "org.example.english-a1");
    assert_eq!(course.version, "1.0.0");
    assert_eq!(course.age, [8, 11]);
    assert_eq!(course.lessons.len(), 2);
    let tts = course.tts.expect("example has tts");
    assert_eq!(tts.voices["en"], "en_GB-alba-medium");
    assert_eq!(tts.rate_percent, Some(90));
}

#[test]
fn lesson_frontmatter_example_roundtrips() {
    let md = example("markdown", "---\nid: knight");
    let front = md
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---\n"))
        .map(|(front, _)| front)
        .expect("frontmatter between --- lines");
    let parsed: LessonFrontmatter = yaml_roundtrip(front);
    assert_eq!(parsed.id, "knight");
    assert_eq!(parsed.objectives, ["silent-kn", "future-simple"]);
}

#[test]
fn words_yaml_example_roundtrips() {
    let words: Vec<LexiconEntry> = yaml_roundtrip(&example("yaml", "- id: knight"));
    let [LexiconEntry::Word(w)] = words.as_slice() else {
        panic!("one word entry, got {words:?}");
    };
    assert_eq!(w.ipa.as_deref(), Some("/naɪt/"));
    assert_eq!(w.translations["ru"], ["рыцарь"]);
    assert_eq!(w.examples.len(), 1);
    assert_eq!(words[0].cards().map(<[_]>::len), Some(3));
}

#[test]
fn phrases_yaml_example_roundtrips() {
    let phrases: Vec<LexiconEntry> = yaml_roundtrip(&example("yaml", "- id: never-give-up"));
    assert_eq!(phrases.len(), 1);
    assert_eq!(phrases[0].kind(), EntryKind::Phrase);
    assert_eq!(phrases[0].id(), "never-give-up");
}

#[test]
fn rules_yaml_example_roundtrips() {
    let rules: Vec<Rule> = yaml_roundtrip(&example("yaml", "- id: silent-kn"));
    assert_eq!(rules[0].pattern.as_deref(), Some("^kn"));
    assert_eq!(rules[0].examples, ["knight", "knife", "know"]);
}

#[test]
fn math_lexicon_example_covers_all_math_kinds() {
    let entries: Vec<LexiconEntry> = yaml_roundtrip(&example("yaml", "- id: mass"));
    let kinds: Vec<_> = entries.iter().map(LexiconEntry::kind).collect();
    assert_eq!(
        kinds,
        [
            EntryKind::Term,
            EntryKind::Formula,
            EntryKind::Constant,
            EntryKind::Law,
            EntryKind::Definition
        ]
    );
    let LexiconEntry::Formula(f) = &entries[1] else {
        panic!("formula expected");
    };
    assert_eq!(f.latex, r"E_k = \frac{m v^2}{2}");
    assert_eq!(f.parts["m"], "mass");
}

#[test]
fn quiz_yaml_example_covers_all_mvp_types() {
    let items: Vec<QuizItem> = yaml_roundtrip(&example("yaml", "- id: q1"));
    let types: Vec<_> = items.iter().map(QuizItem::quiz_type).collect();
    assert_eq!(
        types,
        [
            QuizType::SingleChoice,
            QuizType::TypeAnswer,
            QuizType::Assemble,
            QuizType::MatchPairs,
            QuizType::Numeric,
            QuizType::MultiChoice,
            QuizType::ListenChoose,
        ]
    );
    let QuizItem::Numeric(m1) = &items[4] else {
        panic!("numeric expected");
    };
    assert_eq!(m1.answers.len(), 1);
    assert_eq!(m1.answers[0].answer.as_str(), "25");
    assert_eq!(
        m1.answers[0].tolerance.as_ref().map(|t| t.as_str()),
        Some("0.01")
    );
    assert!(m1.ordered);
    assert_eq!(items[1].targets(), ["sword"]);
}

#[test]
fn numeric_examples_normalize_to_answer_fields() {
    let items: Vec<QuizItem> = yaml_roundtrip(&example("yaml", "- id: half"));
    let fields: Vec<_> = items
        .iter()
        .map(|item| match item {
            QuizItem::Numeric(q) => q,
            other => panic!("numeric expected, got {other:?}"),
        })
        .collect();
    let [half, roots, wave] = fields.as_slice() else {
        panic!("three numeric examples expected");
    };
    assert_eq!(half.answers[0].answer.as_str(), "2/4");
    assert_eq!(half.answers[0].form, NumericForm::Fraction);
    assert!(half.answers[0].reduced);
    assert_eq!(roots.answers.len(), 2);
    assert!(!roots.ordered);
    assert_eq!(roots.answers[1].answer.as_str(), "3");
    assert_eq!(wave.answers[0].answer.as_str(), "1,5·10^-3");
    assert_eq!(wave.answers[0].unit.as_deref(), Some("м"));
}

#[test]
fn numeric_short_and_full_forms_are_exclusive() {
    let both = "- { id: x, type: numeric, answer: 1, answers: [{ answer: 1 }], targets: [] }\n";
    assert!(serde_saphyr::from_str::<Vec<QuizItem>>(both).is_err());
    let extras = "- { id: x, type: numeric, unit: м, answers: [{ answer: 1 }], targets: [] }\n";
    assert!(serde_saphyr::from_str::<Vec<QuizItem>>(extras).is_err());
    let none = "- { id: x, type: numeric, targets: [] }\n";
    assert!(serde_saphyr::from_str::<Vec<QuizItem>>(none).is_err());
    let nan = "- { id: x, type: numeric, answer: .nan, targets: [] }\n";
    assert!(serde_saphyr::from_str::<Vec<QuizItem>>(nan).is_err());
    // Старые пакеты: число JSON в `answer` и `tolerance` читается как текст.
    let old: QuizItem = serde_json::from_str(
        r#"{"type":"numeric","id":"x","answer":2.5,"tolerance":0.01,"targets":[]}"#,
    )
    .expect("old package numeric");
    let QuizItem::Numeric(old) = old else {
        panic!("numeric expected");
    };
    assert_eq!(old.answers[0].answer.as_str(), "2.5");
    assert_eq!(
        old.answers[0].tolerance.as_ref().map(|t| t.as_str()),
        Some("0.01")
    );
}

#[test]
fn type_answer_defaults_to_all_normalizations() {
    let items: Vec<QuizItem> =
        yaml_roundtrip("- id: x\n  type: type_answer\n  accept: [a]\n  targets: [a]\n");
    let QuizItem::TypeAnswer(t) = &items[0] else {
        panic!("type_answer expected");
    };
    assert_eq!(
        t.normalize,
        [
            Normalize::Case,
            Normalize::Trim,
            Normalize::Apostrophes,
            Normalize::Yo
        ]
    );
}

#[test]
fn exam_yaml_example_roundtrips_with_defaults() {
    let exam: ExamSpec = yaml_roundtrip(&example("yaml", "id: unit-1"));
    assert_eq!(exam.kind, ExamKind::Minor);
    assert_eq!(exam.pools.len(), 2);
    assert_eq!(
        exam.pools[1].types.as_deref(),
        Some(&[QuizType::TypeAnswer, QuizType::Assemble][..])
    );
    assert_eq!(exam.time_limit_min, Some(15));
    let minimal: ExamSpec = yaml_roundtrip(
        "id: e\nkind: major\ntitle: { ru: E }\npools: [{ from: x, pick: 1 }]\npass_ratio: 0.5\n",
    );
    assert!(minimal.shuffle, "shuffle defaults to true");
}

#[test]
fn timings_override_example_roundtrips() {
    let t: TimingsOverride = yaml_roundtrip(&example("yaml", "overrides:"));
    assert_eq!(t.overrides[0].tid, "s0.w1");
}

#[test]
fn manifest_json_example_is_canonical() {
    let m: Manifest = json_roundtrip(&example("json", "{\n  \"format_version\": 1"));
    assert_eq!(m.lessons[0].file, "lessons/knight.json");
    assert_eq!(m.exams[0].kind, ExamKind::Minor);
    assert_eq!(m.signature, None);
    assert_eq!(m.tts_voices[0].license, "CC-BY-4.0");
}

#[test]
fn lexicon_json_example_is_canonical() {
    let lex: CompiledLexicon = json_roundtrip(&example("json", "{\n  \"entries\""));
    assert_eq!(lex.entries[0].id(), "knight");
    assert_eq!(lex.rules[0].id, "silent-kn");
}

#[test]
fn lesson_json_example_is_canonical() {
    let lesson: CompiledLesson = json_roundtrip(&example("json", "{\n  \"id\": \"knight\""));
    let Some(Block::Reading {
        audio, sentences, ..
    }) = lesson.blocks.get(1)
    else {
        panic!("reading block expected");
    };
    assert!(audio.is_some());
    let Some(Inline::Span {
        entry, children, ..
    }) = sentences[0].inlines.get(2)
    else {
        panic!("span expected");
    };
    assert_eq!(entry.as_ref().map(|e| e.kind), Some(EntryKind::Word));
    assert!(matches!(children[0], Inline::Word { .. }));
    assert_eq!(lesson.quiz.len(), 1);
}

#[test]
fn exam_json_example_is_canonical() {
    let exam: CompiledExam = json_roundtrip(&example("json", "{\n  \"id\": \"unit-1\""));
    assert_eq!(exam.pools[0].items[0].lesson, "knight");
}

/// Пример вывода `mptc check --json` (§2.2): форма документа; совпадение с выводом `mptc`
/// проверяют тесты `crates/mptc/tests/cli.rs` (T-103.4).
#[test]
fn check_json_example_has_documented_shape() {
    let doc: serde_json::Value =
        serde_json::from_str(&example("json", "{\n  \"format\": 1")).expect("valid JSON");
    assert_eq!(doc["format"], 1);
    assert_eq!(doc["summary"]["errors"], 1);
    let d = &doc["diagnostics"][0];
    let mut keys: Vec<&str> = d
        .as_object()
        .map(|o| o.keys().map(String::as_str).collect())
        .unwrap_or_default();
    keys.sort_unstable();
    assert_eq!(keys, ["code", "col", "file", "line", "message", "severity"]);
}

#[test]
fn every_yaml_and_json_example_is_covered() {
    let covered = fences()
        .iter()
        .filter(|f| f.lang == "yaml" || f.lang == "json")
        .count();
    // course, words, phrases, rules, terms, quiz, numeric, exam, timings; manifest, lexicon, lesson, exam;
    // вывод `mptc check --json`.
    assert_eq!(
        covered, 14,
        "new YAML/JSON example in 02_COURSE_FORMAT.md needs a test here"
    );
}

#[test]
fn source_types_reject_unknown_fields() {
    let course = example("yaml", "format_version: 1");
    let err = yaml_err::<CourseSource>(&format!("{course}titel: x\n"));
    assert!(err.contains("titel"), "{err}");

    let err = yaml_err::<Vec<LexiconEntry>>(
        "- id: k\n  kind: word\n  lang: en\n  headword: k\n  translations: {}\n  defintion: x\n",
    );
    assert!(err.contains("defintion"), "{err}");

    let err = yaml_err::<Vec<QuizItem>>(
        "- id: q\n  type: single_choice\n  options: [a]\n  answer: 0\n  targets: []\n  answers: [0]\n",
    );
    assert!(err.contains("answers"), "{err}");

    let err =
        yaml_err::<ExamSpec>("id: e\nkind: minor\ntitle: {}\npools: []\npass_ratio: 1\nseed: 3\n");
    assert!(err.contains("seed"), "{err}");

    let err = yaml_err::<TimingsOverride>("block: 0\noverrides: []\n");
    assert!(err.contains("block"), "{err}");
}

#[test]
fn rejects_unknown_kind_type_and_enum_values() {
    let err = yaml_err::<Vec<LexiconEntry>>("- id: k\n  kind: verb\n");
    assert!(err.contains("verb"), "{err}");
    let err = yaml_err::<Vec<QuizItem>>("- id: q\n  type: draw_shape\n  targets: []\n");
    assert!(err.contains("draw_shape"), "{err}");
    let err = yaml_err::<Vec<LexiconEntry>>(
        "- id: k\n  kind: word\n  lang: en\n  headword: k\n  translations: {}\n  cards: [cloze]\n",
    );
    assert!(err.contains("cloze"), "{err}");
}

#[test]
fn compiled_lesson_rejects_unknown_block_and_inline_fields() {
    let bad_block = r#"{"id":"l","title":{},"blocks":[{"type":"paragraph","inlines":[],"x":1}]}"#;
    assert!(serde_json::from_str::<CompiledLesson>(bad_block).is_err());
    let bad_inline = r#"{"id":"l","title":{},"blocks":[{"type":"paragraph","inlines":[{"type":"space","x":1}]}]}"#;
    assert!(serde_json::from_str::<CompiledLesson>(bad_inline).is_err());
    let game = r#"{"id":"l","title":{},"blocks":[{"type":"game","id":"robot"}]}"#;
    assert!(
        serde_json::from_str::<CompiledLesson>(game).is_err(),
        "game block is Phase 7, not format v1"
    );
}

/// Все строки JSON-значения (рекурсивно).
fn strings(v: &serde_json::Value, out: &mut Vec<String>) {
    match v {
        serde_json::Value::String(s) => out.push(s.clone()),
        serde_json::Value::Array(a) => a.iter().for_each(|x| strings(x, out)),
        serde_json::Value::Object(o) => o.values().for_each(|x| strings(x, out)),
        _ => {}
    }
}

#[test]
fn quiz_item_view_carries_no_answers() {
    // Вид для q6 из 02 §1.4: `prompt_audio: knife` совпадает с верным вариантом.
    let items: Vec<QuizItem> = serde_saphyr::from_str(&example("yaml", "- id: q1")).expect("quiz");
    let QuizItem::ListenChoose(q6) = &items[6] else {
        panic!("listen_choose expected");
    };
    let view = QuizItemView {
        id: q6.id.clone(),
        prompt: q6.prompt.clone(),
        has_prompt_audio: true,
        hint: q6.hint.clone(),
        template: None,
        body: QuizBodyView::ListenChoose {
            options: q6.options.clone(),
        },
    };
    let json = serde_json::to_value(&view).expect("to json");
    assert_eq!(json["type"], "listen_choose");
    assert_eq!(json["hasPromptAudio"], true);
    for forbidden in [
        "answer",
        "answers",
        "accept",
        "targets",
        "explain",
        "tokens",
        "pairs",
        "promptAudio",
        "prompt_audio",
    ] {
        assert!(json.get(forbidden).is_none(), "{forbidden} leaked: {json}");
    }
    // Ни одна строка вида, кроме самих вариантов, не равна варианту или id элемента.
    let mut texts = Vec::new();
    strings(&json, &mut texts);
    let options_json = serde_json::to_value(&q6.options).expect("options");
    let mut option_texts = Vec::new();
    strings(&options_json, &mut option_texts);
    for t in texts.iter().filter(|t| !option_texts.contains(t)) {
        assert_ne!(t, &q6.prompt_audio, "audio entry id leaked: {json}");
        assert!(!q6.targets.contains(t), "target leaked: {json}");
    }
    let back: QuizItemView = serde_json::from_value(json).expect("from json");
    assert_eq!(back, view);
}

#[test]
fn answer_and_result_use_quiz_type_tags_and_camel_case() {
    let answer: Answer = serde_json::from_str(r#"{"type":"numeric","values":["2,5","1 1/2"]}"#)
        .expect("numeric answer");
    assert_eq!(
        answer,
        Answer::Numeric {
            values: vec!["2,5".into(), "1 1/2".into()]
        }
    );
    assert!(serde_json::from_str::<Answer>(r#"{"type":"single_choice","index":0,"x":1}"#).is_err());
    let result = AnswerResult {
        correct: false,
        expected: Some(Answer::SingleChoice { index: 1 }),
        explanation: None,
        fields: Vec::new(),
    };
    let json = serde_json::to_value(&result).expect("to json");
    assert_eq!(json["expected"]["type"], "single_choice");
    assert_eq!(json["expected"]["index"], 1);
    let back: AnswerResult = serde_json::from_value(json).expect("from json");
    assert_eq!(back, result);
}
