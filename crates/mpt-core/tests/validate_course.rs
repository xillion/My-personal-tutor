//! Интеграционные тесты проверки курса целиком (`mpt-core::validate::check_course`, T-103.3).
//!
//! База — валидный курс из спеки; каждая мутация меняет ровно одно место и проверяет
//! файл, строку и код диагностики.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use mpt_core::markup::Severity;
use mpt_core::validate::{
    CheckReport, CourseDiagnostic, CourseDiagnosticKind, CourseSources, check_course,
};

const COURSE: &str = "\
format_version: 1
id: org.example.test
version: 1.0.0
title: { ru: \"Тест\" }
subject: english
content_lang: en
ui_lang: ru
age: [8, 11]
license: CC-BY-4.0
lessons:
  - lessons/01-knight
exams:
  - exams/unit-1.yaml
tts:
  voices: { en: en_GB-alba-medium }
";

const WORDS: &str = "\
- id: knight
  kind: word
  lang: en
  headword: knight
  translations: { ru: [рыцарь] }
  rules: [silent-kn]
  audio: audio/words/knight.wav
- id: sword
  kind: word
  lang: en
  headword: sword
  translations: { ru: [меч] }
";

const RULES: &str = "\
- id: silent-kn
  title: { ru: \"Немая K\" }
  pattern: \"^kn\"
  explanation: { ru: \"k перед n не читается\" }
";

const LESSON: &str = "\
---
id: knight
title: { ru: \"Рыцарь\" }
objectives: [silent-kn]
---

::: reading
Knight! Sword!
:::

![Замок](images/castle.png)

::: practice
:::
";

const QUIZ: &str = "\
- id: q1
  type: single_choice
  prompt: { ru: \"Как читается слово?\" }
  prompt_audio: knight
  options: [\"/knaɪt/\", \"/naɪt/\"]
  answer: 1
  targets: [knight]
- id: q2
  type: type_answer
  prompt: { ru: \"Переведи: меч\" }
  accept: [sword]
  targets: [sword]
";

const TIMINGS: &str = "\
overrides:
  - { tid: s0.w0, start: 0.1, end: 0.5 }
";

const EXAM: &str = "\
id: unit-1
kind: minor
title: { ru: \"Проверка\" }
pools:
  - { from: \"lessons/*/quiz.yaml\", pick: 2 }
pass_ratio: 0.7
";

fn with(mut src: CourseSources, path: &str, text: &str) -> CourseSources {
    src.texts.insert(path.to_owned(), text.to_owned());
    src.files.insert(path.to_owned());
    src
}

fn with_file(mut src: CourseSources, path: &str) -> CourseSources {
    src.files.insert(path.to_owned());
    src
}

fn without_file(mut src: CourseSources, path: &str) -> CourseSources {
    src.texts.remove(path);
    src.files.remove(path);
    src
}

fn base() -> CourseSources {
    let mut src = CourseSources::default();
    src = with(src, "course.yaml", COURSE);
    src = with(src, "lexicon/words.yaml", WORDS);
    src = with(src, "lexicon/rules.yaml", RULES);
    src = with(src, "lessons/01-knight/lesson.md", LESSON);
    src = with(src, "lessons/01-knight/quiz.yaml", QUIZ);
    src = with(src, "lessons/01-knight/timings.override.yaml", TIMINGS);
    src = with(src, "exams/unit-1.yaml", EXAM);
    for path in [
        "lessons/01-knight/images/castle.png",
        "audio/words/knight.wav",
    ] {
        src = with_file(src, path);
    }
    src
}

fn replace(text: &str, from: &str, to: &str) -> String {
    text.replace(from, to)
}

fn codes(report: &CheckReport) -> Vec<(&str, u32, &str)> {
    report
        .diagnostics
        .iter()
        .map(|d| (d.file.as_str(), d.pos.line, d.code()))
        .collect()
}

fn errors(report: &CheckReport) -> Vec<&CourseDiagnostic> {
    report
        .diagnostics
        .iter()
        .filter(|d| d.severity() == Severity::Error)
        .collect()
}

fn assert_only_error(src: &CourseSources, code: &str, file: &str, line: u32) {
    let report = check_course(src);
    let errors = errors(&report);
    assert_eq!(
        errors.len(),
        1,
        "expected exactly one error, got:\n{report}"
    );
    let error = errors[0];
    assert_eq!(
        (error.file.as_str(), error.pos.line, error.code()),
        (file, line, code),
        "{report}"
    );
}

#[test]
fn base_course_has_no_diagnostics() {
    let report = check_course(&base());
    assert!(report.diagnostics.is_empty(), "{report}");
}

#[test]
fn unused_entry_is_the_only_warning_after_appending_knife() {
    let src = with(
        base(),
        "lexicon/words.yaml",
        &format!(
            "{WORDS}- id: knife\n  kind: word\n  lang: en\n  headword: knife\n  translations: {{ ru: [нож] }}\n"
        ),
    );
    let report = check_course(&src);
    assert_eq!(report.errors(), 0, "{report}");
    assert_eq!(
        codes(&report),
        vec![("lexicon/words.yaml", 13, "lexicon.unused_entry")]
    );
    assert_eq!(report.diagnostics[0].pos.col, 3);
}

#[test]
fn broken_course_yaml_is_a_single_yaml_error() {
    let src = with(
        base(),
        "course.yaml",
        &replace(COURSE, "age: [8, 11]", "age: [8, 11"),
    );
    assert_only_error(&src, "yaml.invalid", "course.yaml", 9);
}

#[test]
fn format_version_is_checked() {
    let src = with(
        base(),
        "course.yaml",
        &replace(COURSE, "format_version: 1", "format_version: 2"),
    );
    assert_only_error(&src, "course.format_version", "course.yaml", 1);
}

#[test]
fn missing_lesson_file_is_reported_at_the_lesson_item() {
    let src = with(
        base(),
        "course.yaml",
        &replace(
            COURSE,
            "  - lessons/01-knight\n",
            "  - lessons/01-knight\n  - lessons/02-castle\n",
        ),
    );
    assert_only_error(&src, "course.missing_file", "course.yaml", 12);
}

#[test]
fn parent_segments_in_course_paths_are_rejected() {
    let src = with(
        base(),
        "course.yaml",
        &replace(
            COURSE,
            "  - lessons/01-knight\n",
            "  - lessons/01-knight\n  - ../outside\n",
        ),
    );
    assert_only_error(&src, "path.invalid", "course.yaml", 12);
}

#[test]
fn duplicate_entry_id_is_reported_after_the_first_file_in_order() {
    let src = with(
        base(),
        "lexicon/phrases.yaml",
        "- { id: knight, kind: phrase, lang: en, headword: \"a knight\", translations: { ru: [рыцарь] } }\n",
    );
    let report = check_course(&src);
    let errors = errors(&report);
    assert_eq!(errors.len(), 1, "{report}");
    assert_eq!(
        (
            errors[0].file.as_str(),
            errors[0].pos.line,
            errors[0].code()
        ),
        ("lexicon/words.yaml", 1, "id.duplicate"),
        "{report}"
    );
    assert!(matches!(
        &errors[0].kind,
        CourseDiagnosticKind::DuplicateId { first, .. }
            if first == "lexicon/phrases.yaml:1:3"
    ));
}

#[test]
fn uppercase_quiz_id_is_invalid() {
    let src = with(
        base(),
        "lessons/01-knight/quiz.yaml",
        &replace(QUIZ, "- id: q1", "- id: Q1"),
    );
    assert_only_error(&src, "id.invalid", "lessons/01-knight/quiz.yaml", 1);
}

#[test]
fn malformed_entry_lang_is_invalid() {
    let src = with(
        base(),
        "lexicon/words.yaml",
        &replace(
            WORDS,
            "  lang: en\n  headword: knight",
            "  lang: en_US\n  headword: knight",
        ),
    );
    assert_only_error(&src, "lang.invalid", "lexicon/words.yaml", 1);
}

#[test]
fn missing_ui_language_translation_is_reported() {
    let src = with(
        base(),
        "lexicon/words.yaml",
        &replace(
            WORDS,
            "  translations: { ru: [меч] }",
            "  translations: { en: [sword] }",
        ),
    );
    assert_only_error(&src, "i18n.missing_ui_lang", "lexicon/words.yaml", 8);
}

#[test]
fn unknown_quiz_target_is_reported() {
    let src = with(
        base(),
        "lessons/01-knight/quiz.yaml",
        &replace(QUIZ, "  targets: [sword]", "  targets: [shield]"),
    );
    assert_only_error(&src, "ref.unknown_entry", "lessons/01-knight/quiz.yaml", 8);
}

#[test]
fn unknown_markup_entry_is_reported() {
    let src = with(
        base(),
        "lessons/01-knight/lesson.md",
        &replace(
            LESSON,
            "![Замок](images/castle.png)\n",
            "![Замок](images/castle.png)\n\n[Shield]{w=shield}\n",
        ),
    );
    assert_only_error(
        &src,
        "markup.unknown_entry",
        "lessons/01-knight/lesson.md",
        13,
    );
}

#[test]
fn unsupported_markup_is_reported() {
    let src = with(
        base(),
        "lessons/01-knight/lesson.md",
        &replace(
            LESSON,
            "![Замок](images/castle.png)\n",
            "![Замок](images/castle.png)\n\n> quote\n",
        ),
    );
    assert_only_error(
        &src,
        "markup.unsupported",
        "lessons/01-knight/lesson.md",
        13,
    );
}

#[test]
fn missing_lesson_media_is_reported() {
    let src = without_file(base(), "lessons/01-knight/images/castle.png");
    let report = check_course(&src);
    let errors = errors(&report);
    assert_eq!(errors.len(), 1, "{report}");
    assert_eq!(
        (
            errors[0].file.as_str(),
            errors[0].pos.line,
            errors[0].code()
        ),
        ("lessons/01-knight/lesson.md", 11, "media.missing"),
        "{report}"
    );
    assert!(matches!(
        &errors[0].kind,
        CourseDiagnosticKind::MissingMedia { path }
            if path == "lessons/01-knight/images/castle.png"
    ));
}

#[test]
fn word_audio_with_text_extension_is_unsupported_media() {
    let mut src = with(
        base(),
        "lexicon/words.yaml",
        &replace(WORDS, "audio/words/knight.wav", "audio/words/knight.txt"),
    );
    src = with_file(src, "audio/words/knight.txt");
    src = without_file(src, "audio/words/knight.wav");
    let report = check_course(&src);
    let errors = errors(&report);
    assert_eq!(errors.len(), 1, "{report}");
    assert_eq!(
        (
            errors[0].file.as_str(),
            errors[0].pos.line,
            errors[0].code()
        ),
        ("lexicon/words.yaml", 1, "media.unsupported_format"),
        "{report}"
    );
}

#[test]
fn answer_index_out_of_range_is_reported_at_the_item() {
    let src = with(
        base(),
        "lessons/01-knight/quiz.yaml",
        &replace(QUIZ, "  answer: 1\n", "  answer: 5\n"),
    );
    let report = check_course(&src);
    let errors = errors(&report);
    assert_eq!(errors.len(), 1, "{report}");
    assert_eq!(
        (errors[0].file.as_str(), errors[0].code()),
        ("lessons/01-knight/quiz.yaml", "quiz.answer_out_of_range"),
        "{report}"
    );
    assert_eq!(errors[0].pos, mpt_core::markup::Pos { line: 1, col: 3 });
}

#[test]
#[ignore = "T-401.4: проверка tolerance через quiz::parse_number"]
fn negative_tolerance_is_reported() {
    let src = with(
        base(),
        "lessons/01-knight/quiz.yaml",
        &format!(
            "{QUIZ}- {{ id: m1, type: numeric, prompt: {{ ru: \"2+2\" }}, answer: 4, tolerance: -1, targets: [] }}\n"
        ),
    );
    assert_only_error(
        &src,
        "quiz.negative_tolerance",
        "lessons/01-knight/quiz.yaml",
        13,
    );
}

#[test]
fn non_finite_quiz_answer_is_rejected_by_yaml() {
    let src = with(
        base(),
        "lessons/01-knight/quiz.yaml",
        &format!(
            "{QUIZ}- {{ id: m1, type: numeric, prompt: {{ ru: \"2+2\" }}, answer: .nan, tolerance: 0, targets: [] }}\n"
        ),
    );
    let report = check_course(&src);
    let errors = errors(&report);
    assert_eq!(errors.len(), 1, "{report}");
    assert_eq!(
        (
            errors[0].file.as_str(),
            errors[0].pos.line,
            errors[0].code()
        ),
        ("lessons/01-knight/quiz.yaml", 13, "yaml.invalid"),
        "{report}"
    );
}

#[test]
fn non_finite_exam_pass_ratio_is_reported() {
    let src = with(
        base(),
        "exams/unit-1.yaml",
        &replace(EXAM, "pass_ratio: 0.7", "pass_ratio: .nan"),
    );
    assert_only_error(&src, "value.not_finite", "exams/unit-1.yaml", 6);
}

#[test]
fn exam_pass_ratio_out_of_range_is_reported() {
    let src = with(
        base(),
        "exams/unit-1.yaml",
        &replace(EXAM, "pass_ratio: 0.7", "pass_ratio: 1.5"),
    );
    assert_only_error(&src, "exam.pass_ratio", "exams/unit-1.yaml", 6);
}

#[test]
fn exam_pool_without_matching_quiz_is_reported() {
    let src = with(
        base(),
        "exams/unit-1.yaml",
        &replace(EXAM, "lessons/*/quiz.yaml", "lessons/*/quizz.yaml"),
    );
    assert_only_error(&src, "exam.pool_no_match", "exams/unit-1.yaml", 5);
}

#[test]
fn exam_pick_beyond_available_items_is_reported() {
    let src = with(
        base(),
        "exams/unit-1.yaml",
        &replace(EXAM, "pick: 2", "pick: 5"),
    );
    assert_only_error(&src, "exam.pick_out_of_range", "exams/unit-1.yaml", 5);
}

#[test]
fn unknown_timing_tid_is_reported() {
    let src = with(
        base(),
        "lessons/01-knight/timings.override.yaml",
        &replace(TIMINGS, "s0.w0", "s9.w0"),
    );
    assert_only_error(
        &src,
        "timings.unknown_tid",
        "lessons/01-knight/timings.override.yaml",
        2,
    );
}

#[test]
fn non_finite_timing_end_is_reported() {
    let src = with(
        base(),
        "lessons/01-knight/timings.override.yaml",
        &replace(TIMINGS, "end: 0.5", "end: .inf"),
    );
    assert_only_error(
        &src,
        "value.not_finite",
        "lessons/01-knight/timings.override.yaml",
        2,
    );
}

#[test]
fn prompt_audio_of_term_entry_is_kind_mismatch() {
    let words = format!(
        "{WORDS}- id: mass\n  kind: term\n  headword: {{ ru: \"Масса\" }}\n  definition: {{ ru: \"Количество вещества\" }}\n"
    );
    let quiz = replace(
        &replace(QUIZ, "  prompt_audio: knight", "  prompt_audio: mass"),
        "  targets: [knight]",
        "  targets: [knight, mass]",
    );
    let mut src = with(base(), "lexicon/words.yaml", &words);
    src = with(src, "lessons/01-knight/quiz.yaml", &quiz);
    assert_only_error(&src, "ref.kind_mismatch", "lessons/01-knight/quiz.yaml", 1);
}

#[test]
fn unknown_rule_reference_in_entry_is_reported() {
    let src = with(
        base(),
        "lexicon/words.yaml",
        &replace(WORDS, "  rules: [silent-kn]", "  rules: [nope]"),
    );
    assert_only_error(&src, "ref.unknown_rule", "lexicon/words.yaml", 1);
}

#[test]
fn duplicate_timing_tid_is_reported() {
    let src = with(
        base(),
        "lessons/01-knight/timings.override.yaml",
        &format!("{TIMINGS}  - {{ tid: s0.w0, start: 0.2, end: 0.6 }}\n"),
    );
    assert_only_error(
        &src,
        "timings.duplicate_tid",
        "lessons/01-knight/timings.override.yaml",
        3,
    );
}

#[test]
fn inverted_timing_range_is_reported() {
    let src = with(
        base(),
        "lessons/01-knight/timings.override.yaml",
        &replace(TIMINGS, "start: 0.1, end: 0.5", "start: 0.6, end: 0.5"),
    );
    assert_only_error(
        &src,
        "timings.invalid",
        "lessons/01-knight/timings.override.yaml",
        2,
    );
}

#[test]
fn zero_exam_time_limit_is_reported() {
    let src = with(
        base(),
        "exams/unit-1.yaml",
        &format!("{EXAM}time_limit_min: 0\n"),
    );
    assert_only_error(&src, "exam.time_limit", "exams/unit-1.yaml", 7);
}

#[test]
fn malformed_course_version_is_reported() {
    let src = with(
        base(),
        "course.yaml",
        &replace(COURSE, "version: 1.0.0", "version: 1.0"),
    );
    assert_only_error(&src, "course.invalid_version", "course.yaml", 3);
}

#[test]
fn malformed_course_id_is_reported() {
    let src = with(
        base(),
        "course.yaml",
        &replace(COURSE, "id: org.example.test", "id: Example"),
    );
    assert_only_error(&src, "course.invalid_id", "course.yaml", 2);
}

#[test]
fn inverted_age_range_is_reported() {
    let src = with(
        base(),
        "course.yaml",
        &replace(COURSE, "age: [8, 11]", "age: [11, 8]"),
    );
    assert_only_error(&src, "course.invalid_age", "course.yaml", 8);
}

#[test]
fn alias_colliding_with_another_id_is_duplicate() {
    let src = with(
        base(),
        "lexicon/words.yaml",
        &replace(
            WORDS,
            "  rules: [silent-kn]",
            "  aliases: [sword]\n  rules: [silent-kn]",
        ),
    );
    let report = check_course(&src);
    let errors = errors(&report);
    assert_eq!(errors.len(), 1, "{report}");
    assert_eq!(
        (
            errors[0].file.as_str(),
            errors[0].pos.line,
            errors[0].code()
        ),
        ("lexicon/words.yaml", 9, "id.duplicate"),
        "{report}"
    );
    assert!(matches!(
        &errors[0].kind,
        CourseDiagnosticKind::DuplicateId { first, .. } if first == "lexicon/words.yaml:1:3"
    ));
}

#[test]
fn single_option_reports_too_few_options() {
    let quiz = replace(
        QUIZ,
        "  options: [\"/knaɪt/\", \"/naɪt/\"]\n  answer: 1",
        "  options: [\"/naɪt/\"]\n  answer: 0",
    );
    let src = with(base(), "lessons/01-knight/quiz.yaml", &quiz);
    assert_only_error(
        &src,
        "quiz.too_few_options",
        "lessons/01-knight/quiz.yaml",
        1,
    );
}

#[test]
fn duplicate_option_reports_duplicate_value() {
    let quiz = replace(
        QUIZ,
        "  options: [\"/knaɪt/\", \"/naɪt/\"]\n  answer: 1",
        "  options: [\"/naɪt/\", \"/naɪt/\"]\n  answer: 0",
    );
    let src = with(base(), "lessons/01-knight/quiz.yaml", &quiz);
    assert_only_error(
        &src,
        "quiz.duplicate_value",
        "lessons/01-knight/quiz.yaml",
        1,
    );
}

#[test]
fn empty_accept_list_reports_empty_answer() {
    let src = with(
        base(),
        "lessons/01-knight/quiz.yaml",
        &replace(QUIZ, "  accept: [sword]", "  accept: []"),
    );
    assert_only_error(&src, "quiz.empty_answer", "lessons/01-knight/quiz.yaml", 8);
}

#[test]
fn reading_word_outside_lexicon_is_a_warning() {
    let src = with(
        base(),
        "lessons/01-knight/lesson.md",
        &replace(LESSON, "Knight! Sword!", "Knight! Dragon!"),
    );
    let report = check_course(&src);
    assert_eq!(report.errors(), 0, "{report}");
    assert_eq!(
        codes(&report),
        vec![(
            "lessons/01-knight/lesson.md",
            8,
            "markup.word_not_in_lexicon"
        )]
    );
}

#[test]
fn ambiguous_reading_word_is_a_warning() {
    let words = format!(
        "{WORDS}- id: knight-2\n  kind: word\n  lang: en\n  headword: knight\n  translations: {{ ru: [рыцарь] }}\n"
    );
    let quiz = replace(QUIZ, "  targets: [knight]", "  targets: [knight, knight-2]");
    let mut src = with(base(), "lexicon/words.yaml", &words);
    src = with(src, "lessons/01-knight/quiz.yaml", &quiz);
    let report = check_course(&src);
    assert_eq!(report.errors(), 0, "{report}");
    assert_eq!(
        codes(&report),
        vec![("lessons/01-knight/lesson.md", 8, "markup.ambiguous_word")]
    );
}

#[test]
fn broken_lexicon_yaml_cascades_away_reference_errors() {
    let src = with(base(), "lexicon/words.yaml", "- id: knight\n  kind: nope\n");
    let report = check_course(&src);
    assert_eq!(codes(&report).len(), 1, "{report}");
    let diagnostic = &report.diagnostics[0];
    assert_eq!(
        (diagnostic.file.as_str(), diagnostic.code()),
        ("lexicon/words.yaml", "yaml.invalid"),
        "{report}"
    );
}

#[test]
fn broken_quiz_yaml_cascades_away_practice_errors() {
    let src = with(
        base(),
        "lessons/01-knight/quiz.yaml",
        "- id: q1\n  type: [\n",
    );
    let report = check_course(&src);
    assert_eq!(codes(&report).len(), 1, "{report}");
    let diagnostic = &report.diagnostics[0];
    assert_eq!(
        (diagnostic.file.as_str(), diagnostic.code()),
        ("lessons/01-knight/quiz.yaml", "yaml.invalid"),
        "{report}"
    );
}

#[test]
fn broken_course_yaml_stops_the_whole_check() {
    let src = with(base(), "course.yaml", "format_version: [\n");
    let report = check_course(&src);
    assert_eq!(report.diagnostics.len(), 1, "{report}");
    assert_eq!(report.diagnostics[0].file, "course.yaml");
    assert_eq!(report.diagnostics[0].code(), "yaml.invalid");
}

#[test]
fn formula_parts_make_entries_used() {
    let words = format!(
        "{WORDS}- id: knife\n  kind: word\n  lang: en\n  headword: knife\n  translations: {{ ru: [нож] }}\n- id: knight-formula\n  kind: formula\n  headword: {{ ru: \"Формула\" }}\n  latex: \"k\"\n  parts: {{ k: knight, x: knife }}\n"
    );
    let lesson = replace(
        LESSON,
        "![Замок](images/castle.png)\n",
        "![Замок](images/castle.png)\n\n$$k$$ {f=knight-formula}\n",
    );
    let mut src = with(base(), "lexicon/words.yaml", &words);
    src = with(src, "lessons/01-knight/lesson.md", &lesson);
    let report = check_course(&src);
    assert!(report.diagnostics.is_empty(), "{report}");
}

#[test]
fn check_course_is_deterministic_and_sorted() {
    let mut src = with(
        base(),
        "course.yaml",
        &replace(COURSE, "format_version: 1", "format_version: 2"),
    );
    src = with(
        src,
        "lexicon/words.yaml",
        &replace(
            WORDS,
            "  lang: en\n  headword: knight",
            "  lang: en_US\n  headword: knight",
        ),
    );
    src = with(
        src,
        "lessons/01-knight/quiz.yaml",
        &replace(QUIZ, "  answer: 1\n", "  answer: 5\n"),
    );
    let first = check_course(&src);
    let second = check_course(&src);
    assert_eq!(first, second);

    let keys: Vec<_> = first
        .diagnostics
        .iter()
        .map(|d| (d.file.as_str(), d.pos.line, d.pos.col, d.code()))
        .collect();
    assert!(keys.windows(2).all(|pair| pair[0] <= pair[1]), "{keys:?}");
}

#[test]
fn lesson_media_parent_segments_resolve_within_course() {
    let src = with_file(
        with(
            base(),
            "lessons/01-knight/lesson.md",
            &replace(LESSON, "images/castle.png", "../shared/x.png"),
        ),
        "lessons/shared/x.png",
    );
    let report = check_course(&src);
    assert!(report.diagnostics.is_empty(), "{report}");
}

#[test]
fn lesson_media_escaping_the_course_is_invalid_path() {
    let src = with(
        base(),
        "lessons/01-knight/lesson.md",
        &replace(LESSON, "images/castle.png", "../../../x.png"),
    );
    assert_only_error(&src, "path.invalid", "lessons/01-knight/lesson.md", 11);
}

#[test]
fn voice_language_mismatch_is_reported_at_the_voice_value() {
    let src = with(
        base(),
        "course.yaml",
        &replace(
            COURSE,
            "  voices: { en: en_GB-alba-medium }\n",
            "  voices: { en: en_GB-alba-medium, ru: en_GB-alba-medium }\n",
        ),
    );
    assert_only_error(&src, "tts.voice_lang_mismatch", "course.yaml", 15);
}

#[test]
fn regional_voice_key_does_not_cover_primary_language() {
    let src = with(
        base(),
        "course.yaml",
        &replace(
            COURSE,
            "  voices: { en: en_GB-alba-medium }\n",
            "  voices: { en-GB: en_GB-alba-medium }\n",
        ),
    );
    let report = check_course(&src);
    assert_eq!(report.errors(), 0, "{report}");
    assert_eq!(
        codes(&report),
        vec![("lessons/01-knight/lesson.md", 1, "tts.no_voice")]
    );
    match &report.diagnostics[0].kind {
        CourseDiagnosticKind::NoVoice { lang, count } => {
            assert_eq!(lang, "en");
            assert_eq!(*count, 2);
        }
        other => panic!("unexpected diagnostic: {other:?}"),
    }
    let message = report.diagnostics[0].to_string();
    assert!(message.contains("`en`"), "{message}");
    assert!(message.contains("2 item(s)"), "{message}");
}

fn silent_course() -> CourseSources {
    let mut src = with(
        base(),
        "course.yaml",
        &replace(COURSE, "tts:\n  voices: { en: en_GB-alba-medium }\n", ""),
    );
    src = with(
        src,
        "lexicon/words.yaml",
        &replace(WORDS, "  audio: audio/words/knight.wav\n", ""),
    );
    src
}

#[test]
fn prompt_audio_without_voice_is_reported_and_counted() {
    let report = check_course(&silent_course());
    assert_eq!(report.errors(), 1, "{report}");
    assert_eq!(
        codes(&report),
        vec![
            ("lessons/01-knight/lesson.md", 1, "tts.no_voice"),
            ("lessons/01-knight/quiz.yaml", 1, "tts.prompt_audio_silent"),
        ]
    );
    assert!(matches!(
        &report.diagnostics[0].kind,
        CourseDiagnosticKind::NoVoice { lang, count } if lang == "en" && *count == 3
    ));
}

#[test]
fn rate_percent_range_is_enforced() {
    let src = with(
        base(),
        "course.yaml",
        &replace(
            COURSE,
            "  voices: { en: en_GB-alba-medium }\n",
            "  voices: { en: en_GB-alba-medium }\n  rate_percent: 49\n",
        ),
    );
    assert_only_error(&src, "tts.invalid_rate", "course.yaml", 16);

    for rate in [50, 200] {
        let course = replace(
            COURSE,
            "  voices: { en: en_GB-alba-medium }\n",
            &format!("  voices: {{ en: en_GB-alba-medium }}\n  rate_percent: {rate}\n"),
        );
        let report = check_course(&with(base(), "course.yaml", &course));
        assert!(report.diagnostics.is_empty(), "rate {rate}: {report}");
    }
}

#[test]
fn recorded_reading_audio_is_reported() {
    let mut src = with(
        base(),
        "lessons/01-knight/lesson.md",
        &replace(LESSON, "::: reading", "::: reading {audio=audio/story.wav}"),
    );
    src = with_file(src, "lessons/01-knight/audio/story.wav");
    let report = check_course(&src);
    let errors = errors(&report);
    assert_eq!(errors.len(), 1, "{report}");
    assert_eq!(
        (errors[0].file.as_str(), errors[0].code()),
        ("lessons/01-knight/lesson.md", "reading.recorded_audio"),
        "{report}"
    );
    assert_eq!(errors[0].pos, mpt_core::markup::Pos { line: 7, col: 14 });
    assert!(matches!(
        &errors[0].kind,
        CourseDiagnosticKind::RecordedAudio { path } if path == "audio/story.wav"
    ));
}

#[test]
fn malformed_voice_language_key_skips_mismatch_check() {
    let src = with(
        base(),
        "course.yaml",
        &replace(
            COURSE,
            "  voices: { en: en_GB-alba-medium }\n",
            "  voices: { en: en_GB-alba-medium, e_n: ru_RU-dmitri-medium }\n",
        ),
    );
    assert_only_error(&src, "lang.invalid", "course.yaml", 15);
}

#[test]
fn course_without_tts_or_reading_and_with_word_audio_has_no_diagnostics() {
    let mut src = with(
        base(),
        "course.yaml",
        &replace(COURSE, "tts:\n  voices: { en: en_GB-alba-medium }\n", ""),
    );
    src = with(
        src,
        "lessons/01-knight/lesson.md",
        &replace(LESSON, "::: reading\nKnight! Sword!\n:::\n\n", ""),
    );
    src = with(
        src,
        "lexicon/words.yaml",
        &replace(
            WORDS,
            "  translations: { ru: [меч] }\n",
            "  translations: { ru: [меч] }\n  audio: audio/words/sword.wav\n",
        ),
    );
    src = with_file(src, "audio/words/sword.wav");
    src = without_file(src, "lessons/01-knight/timings.override.yaml");
    let report = check_course(&src);
    assert!(report.diagnostics.is_empty(), "{report}");
}

#[test]
fn unknown_voice_lists_allowed_voices() {
    let src = with(
        base(),
        "course.yaml",
        &replace(COURSE, "en_GB-alba-medium", "en_US-lessac-medium"),
    );
    let report = check_course(&src);
    assert_eq!(report.errors(), 1, "{report}");
    let error = errors(&report)[0];
    assert_eq!(error.code(), "tts.unknown_voice");
    assert!(
        error
            .to_string()
            .contains("en_GB-alba-medium, ru_RU-dmitri-medium"),
        "{error}"
    );
}

#[test]
fn check_course_stays_deterministic_with_tts_diagnostics() {
    let src = silent_course();
    let first = check_course(&src);
    let second = check_course(&src);
    assert_eq!(first, second);
    assert_eq!(first.errors(), 1, "{first}");
}
