//! Проверки отдельных значений YAML без контекста курса: упражнение, экзамен, правка
//! таймкода. Позицию (элемент списка) назначает вызывающий ([`super::course`]).

use std::collections::HashSet;

use super::CourseDiagnosticKind;
use crate::model::{
    ExamSpec, NUMERIC_MAX_FIELDS, NumericForm, NumericItem, QuizItem, TimingOverride,
};

/// Внутренняя согласованность упражнения (без ссылок на словарь): диапазоны ответов,
/// повторы, пустые ответы, поля `numeric` (ADR-33 п. 3). Порядок — порядок полей.
pub(crate) fn check_quiz_item(item: &QuizItem) -> Vec<CourseDiagnosticKind> {
    let mut out = Vec::new();
    match item {
        QuizItem::SingleChoice(q) => {
            check_options(&q.options, &mut out);
            if q.answer as usize >= q.options.len() {
                out.push(CourseDiagnosticKind::AnswerOutOfRange {
                    index: q.answer,
                    len: q.options.len(),
                });
            }
        }
        QuizItem::ListenChoose(q) => {
            check_options(&q.options, &mut out);
            if q.answer as usize >= q.options.len() {
                out.push(CourseDiagnosticKind::AnswerOutOfRange {
                    index: q.answer,
                    len: q.options.len(),
                });
            }
        }
        QuizItem::MultiChoice(q) => {
            check_options(&q.options, &mut out);
            if q.answers.is_empty() {
                out.push(CourseDiagnosticKind::EmptyAnswer { field: "answers" });
            }
            for &index in &q.answers {
                if index as usize >= q.options.len() {
                    out.push(CourseDiagnosticKind::AnswerOutOfRange {
                        index,
                        len: q.options.len(),
                    });
                }
            }
            let mut seen = HashSet::new();
            let mut reported = HashSet::new();
            for &index in &q.answers {
                if !seen.insert(index) && reported.insert(index) {
                    out.push(CourseDiagnosticKind::DuplicateValue {
                        field: "answers",
                        value: index.to_string(),
                    });
                }
            }
        }
        QuizItem::TypeAnswer(q) => {
            if q.accept.is_empty() || q.accept.iter().any(|value| is_blank(value)) {
                out.push(CourseDiagnosticKind::EmptyAnswer { field: "accept" });
            }
        }
        QuizItem::Assemble(q) => {
            if q.tokens.is_empty() || q.tokens.iter().any(|value| is_blank(value)) {
                out.push(CourseDiagnosticKind::EmptyAnswer { field: "tokens" });
            }
            if q.distractors.iter().any(|value| is_blank(value)) {
                out.push(CourseDiagnosticKind::EmptyAnswer {
                    field: "distractors",
                });
            }
            let mut reported = HashSet::new();
            for distractor in &q.distractors {
                if q.tokens.contains(distractor) && reported.insert(distractor.as_str()) {
                    out.push(CourseDiagnosticKind::DuplicateValue {
                        field: "distractors",
                        value: distractor.clone(),
                    });
                }
            }
        }
        QuizItem::MatchPairs(q) => {
            if q.pairs.len() < 2 {
                out.push(CourseDiagnosticKind::TooFewOptions {
                    what: "pairs",
                    min: 2,
                    found: q.pairs.len(),
                });
            }
            if q.pairs
                .iter()
                .any(|[left, right]| is_blank(left) || is_blank(right))
            {
                out.push(CourseDiagnosticKind::EmptyAnswer { field: "pairs" });
            }
            report_duplicates(
                q.pairs.iter().map(|[left, _]| left.as_str()),
                "pairs",
                &mut out,
            );
            report_duplicates(
                q.pairs.iter().map(|[_, right]| right.as_str()),
                "pairs",
                &mut out,
            );
        }
        QuizItem::Numeric(q) => check_numeric(q, &mut out),
    }
    out
}

/// Поля `numeric`: число полей, `reduced` только с `fraction`, однородность при
/// `ordered: false`, затем `answer`/`tolerance` каждого поля через
/// [`crate::quiz::parse_number`].
fn check_numeric(item: &NumericItem, out: &mut Vec<CourseDiagnosticKind>) {
    if item.answers.is_empty() {
        out.push(CourseDiagnosticKind::EmptyAnswer { field: "answers" });
    } else if item.answers.len() > NUMERIC_MAX_FIELDS {
        out.push(CourseDiagnosticKind::TooManyFields {
            max: NUMERIC_MAX_FIELDS,
            found: item.answers.len(),
        });
    }
    if item
        .answers
        .iter()
        .any(|field| field.reduced && field.form != NumericForm::Fraction)
    {
        out.push(CourseDiagnosticKind::ReducedWithoutFraction);
    }
    if !item.ordered
        && let Some(first) = item.answers.first()
        && item.answers.iter().any(|field| {
            field.unit != first.unit || field.form != first.form || field.reduced != first.reduced
        })
    {
        out.push(CourseDiagnosticKind::UnorderedFieldsDiffer);
    }

    for field in &item.answers {
        check_number_literal(field.answer.as_str(), "answer", false, out);
        if let Some(tolerance) = &field.tolerance {
            check_number_literal(tolerance.as_str(), "tolerance", true, out);
        }
    }
}

/// Число поля `numeric`: `tolerance < 0` → `NegativeTolerance`.
fn check_number_literal(
    text: &str,
    field: &'static str,
    is_tolerance: bool,
    out: &mut Vec<CourseDiagnosticKind>,
) {
    match crate::quiz::parse_number(text, None) {
        Ok(parsed) => {
            if is_tolerance && parsed.value.numer() < 0 {
                out.push(CourseDiagnosticKind::NegativeTolerance);
            }
        }
        Err(crate::quiz::NumberError::ZeroDenominator) => {
            out.push(CourseDiagnosticKind::ZeroDenominator {
                field,
                value: text.to_string(),
            });
        }
        Err(_) => out.push(CourseDiagnosticKind::InvalidNumber {
            field,
            value: text.to_string(),
        }),
    }
}

/// Числа экзамена: `pass_ratio` (конечно, в `[0, 1]`), `time_limit_min > 0`. Пулы (`from`,
/// `pick`) проверяет [`super::course`]: нужны уроки курса.
pub(crate) fn check_exam_values(spec: &ExamSpec) -> Vec<CourseDiagnosticKind> {
    let mut out = Vec::new();
    if !spec.pass_ratio.is_finite() {
        out.push(CourseDiagnosticKind::NotFinite {
            field: "pass_ratio",
        });
    } else if !(0.0..=1.0).contains(&spec.pass_ratio) {
        out.push(CourseDiagnosticKind::PassRatioOutOfRange);
    }
    if spec.time_limit_min == Some(0) {
        out.push(CourseDiagnosticKind::InvalidTimeLimit);
    }
    out
}

/// Правка таймкода: `start`, `end` конечны, `0 <= start <= end`.
pub(crate) fn check_timing(o: &TimingOverride) -> Option<CourseDiagnosticKind> {
    if !o.start.is_finite() {
        return Some(CourseDiagnosticKind::NotFinite { field: "start" });
    }
    if !o.end.is_finite() {
        return Some(CourseDiagnosticKind::NotFinite { field: "end" });
    }
    if o.start < 0.0 || o.start > o.end {
        return Some(CourseDiagnosticKind::InvalidTiming { tid: o.tid.clone() });
    }
    None
}

fn is_blank(value: &str) -> bool {
    value.trim().is_empty()
}

/// Общие проверки `options`: пустые, меньше двух, повторы (по одному на значение).
fn check_options(options: &[String], out: &mut Vec<CourseDiagnosticKind>) {
    if options.iter().any(|value| is_blank(value)) {
        out.push(CourseDiagnosticKind::EmptyAnswer { field: "options" });
    }
    if options.len() < 2 {
        out.push(CourseDiagnosticKind::TooFewOptions {
            what: "options",
            min: 2,
            found: options.len(),
        });
    }
    report_duplicates(options.iter().map(String::as_str), "options", out);
}

/// Повторы среди строк: каждое повторяющееся значение — один раз, при втором вхождении.
fn report_duplicates<'a>(
    values: impl IntoIterator<Item = &'a str>,
    field: &'static str,
    out: &mut Vec<CourseDiagnosticKind>,
) {
    let mut seen = HashSet::new();
    let mut reported = HashSet::new();
    for value in values {
        if !seen.insert(value) && reported.insert(value) {
            out.push(CourseDiagnosticKind::DuplicateValue {
                field,
                value: value.to_string(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markup::parse_yaml;
    use crate::model::{
        AssembleItem, ExamKind, ExamPool, ListenChooseItem, LocalizedText, MatchPairsItem,
        MultiChoiceItem, NumericField, NumericForm, NumericItem, SingleChoiceItem, TimingsOverride,
        TypeAnswerItem,
    };

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    fn single_choice(options: &[&str], answer: u32) -> QuizItem {
        QuizItem::SingleChoice(SingleChoiceItem {
            id: "q1".into(),
            prompt: None,
            prompt_audio: None,
            options: strings(options),
            answer,
            targets: Vec::new(),
            hint: None,
            explain: None,
        })
    }

    fn listen_choose(options: &[&str], answer: u32) -> QuizItem {
        QuizItem::ListenChoose(ListenChooseItem {
            id: "q1".into(),
            prompt: None,
            prompt_audio: "knight".into(),
            options: strings(options),
            answer,
            targets: Vec::new(),
            hint: None,
            explain: None,
        })
    }

    fn multi_choice(options: &[&str], answers: &[u32]) -> QuizItem {
        QuizItem::MultiChoice(MultiChoiceItem {
            id: "q1".into(),
            prompt: None,
            prompt_audio: None,
            options: strings(options),
            answers: answers.to_vec(),
            targets: Vec::new(),
            hint: None,
            explain: None,
        })
    }

    fn type_answer(accept: &[&str]) -> QuizItem {
        QuizItem::TypeAnswer(TypeAnswerItem {
            id: "q1".into(),
            prompt: None,
            prompt_audio: None,
            accept: strings(accept),
            normalize: Vec::new(),
            targets: Vec::new(),
            hint: None,
            explain: None,
        })
    }

    fn assemble(tokens: &[&str], distractors: &[&str]) -> QuizItem {
        QuizItem::Assemble(AssembleItem {
            id: "q1".into(),
            prompt: None,
            prompt_audio: None,
            tokens: strings(tokens),
            distractors: strings(distractors),
            targets: Vec::new(),
            hint: None,
            explain: None,
        })
    }

    fn match_pairs(pairs: &[[&str; 2]]) -> QuizItem {
        QuizItem::MatchPairs(MatchPairsItem {
            id: "q1".into(),
            prompt: None,
            prompt_audio: None,
            pairs: pairs
                .iter()
                .map(|[left, right]| [(*left).to_string(), (*right).to_string()])
                .collect(),
            targets: Vec::new(),
            hint: None,
            explain: None,
        })
    }

    fn field(answer: &str, tolerance: Option<&str>) -> NumericField {
        NumericField {
            answer: answer.into(),
            tolerance: tolerance.map(Into::into),
            unit: None,
            label: None,
            form: NumericForm::Any,
            reduced: false,
        }
    }

    fn numeric_fields(answers: Vec<NumericField>, ordered: bool) -> QuizItem {
        QuizItem::Numeric(NumericItem {
            id: "q1".into(),
            prompt: None,
            prompt_audio: None,
            answers,
            ordered,
            targets: Vec::new(),
            hint: None,
            explain: None,
        })
    }

    fn exam(pass_ratio: f64, time_limit_min: Option<u32>) -> ExamSpec {
        ExamSpec {
            id: "e".into(),
            kind: ExamKind::Major,
            title: LocalizedText::default(),
            pools: vec![ExamPool {
                from: "lessons/*/quiz.yaml".into(),
                pick: 1,
                types: None,
            }],
            shuffle: true,
            pass_ratio,
            time_limit_min,
        }
    }

    #[test]
    fn single_choice_reports_blank_option() {
        assert_eq!(
            check_quiz_item(&single_choice(&["a", " "], 0)),
            vec![CourseDiagnosticKind::EmptyAnswer { field: "options" }]
        );
    }

    #[test]
    fn single_choice_reports_too_few_options() {
        assert_eq!(
            check_quiz_item(&single_choice(&["a"], 0)),
            vec![CourseDiagnosticKind::TooFewOptions {
                what: "options",
                min: 2,
                found: 1,
            }]
        );
    }

    #[test]
    fn single_choice_reports_duplicate_and_out_of_range() {
        assert_eq!(
            check_quiz_item(&single_choice(&["a", "a"], 2)),
            vec![
                CourseDiagnosticKind::DuplicateValue {
                    field: "options",
                    value: "a".into(),
                },
                CourseDiagnosticKind::AnswerOutOfRange { index: 2, len: 2 },
            ]
        );
    }

    #[test]
    fn listen_choose_checks_options_and_answer() {
        assert_eq!(
            check_quiz_item(&listen_choose(&["a", "a"], 1)),
            vec![CourseDiagnosticKind::DuplicateValue {
                field: "options",
                value: "a".into(),
            }]
        );
    }

    #[test]
    fn multi_choice_reports_empty_answers_and_too_few_options() {
        assert_eq!(
            check_quiz_item(&multi_choice(&["a"], &[])),
            vec![
                CourseDiagnosticKind::TooFewOptions {
                    what: "options",
                    min: 2,
                    found: 1,
                },
                CourseDiagnosticKind::EmptyAnswer { field: "answers" },
            ]
        );
    }

    #[test]
    fn multi_choice_reports_out_of_range_then_duplicate_answers() {
        assert_eq!(
            check_quiz_item(&multi_choice(&["a", "b", "c"], &[0, 3, 0])),
            vec![
                CourseDiagnosticKind::AnswerOutOfRange { index: 3, len: 3 },
                CourseDiagnosticKind::DuplicateValue {
                    field: "answers",
                    value: "0".into(),
                },
            ]
        );
    }

    #[test]
    fn type_answer_reports_empty_or_blank_accept() {
        for accept in [&[][..], &["ok", " "][..]] {
            assert_eq!(
                check_quiz_item(&type_answer(accept)),
                vec![CourseDiagnosticKind::EmptyAnswer { field: "accept" }]
            );
        }
    }

    #[test]
    fn assemble_reports_empty_tokens() {
        for tokens in [&[][..], &["I", " "][..]] {
            assert_eq!(
                check_quiz_item(&assemble(tokens, &[])),
                vec![CourseDiagnosticKind::EmptyAnswer { field: "tokens" }]
            );
        }
    }

    #[test]
    fn assemble_reports_blank_and_duplicate_distractors() {
        assert_eq!(
            check_quiz_item(&assemble(&["I", "will"], &["will", " "])),
            vec![
                CourseDiagnosticKind::EmptyAnswer {
                    field: "distractors",
                },
                CourseDiagnosticKind::DuplicateValue {
                    field: "distractors",
                    value: "will".into(),
                },
            ]
        );
    }

    #[test]
    fn match_pairs_reports_too_few_and_blank_side() {
        assert_eq!(
            check_quiz_item(&match_pairs(&[["a", "b"]])),
            vec![CourseDiagnosticKind::TooFewOptions {
                what: "pairs",
                min: 2,
                found: 1,
            }]
        );
        assert_eq!(
            check_quiz_item(&match_pairs(&[["a", ""], ["b", "b"]])),
            vec![CourseDiagnosticKind::EmptyAnswer { field: "pairs" }]
        );
    }

    #[test]
    fn match_pairs_reports_duplicate_left_then_right_sides() {
        assert_eq!(
            check_quiz_item(&match_pairs(&[["a", "x"], ["a", "y"], ["b", "x"]])),
            vec![
                CourseDiagnosticKind::DuplicateValue {
                    field: "pairs",
                    value: "a".into(),
                },
                CourseDiagnosticKind::DuplicateValue {
                    field: "pairs",
                    value: "x".into(),
                },
            ]
        );
    }

    #[test]
    fn numeric_reports_invalid_numbers_and_negative_tolerance() {
        assert_eq!(
            check_quiz_item(&numeric_fields(vec![field("1/0", None)], true)),
            vec![CourseDiagnosticKind::ZeroDenominator {
                field: "answer",
                value: "1/0".into(),
            }]
        );
        assert_eq!(
            check_quiz_item(&numeric_fields(vec![field("1,2,3", Some("x"))], true)),
            vec![
                CourseDiagnosticKind::InvalidNumber {
                    field: "answer",
                    value: "1,2,3".into(),
                },
                CourseDiagnosticKind::InvalidNumber {
                    field: "tolerance",
                    value: "x".into(),
                },
            ]
        );
        assert_eq!(
            check_quiz_item(&numeric_fields(vec![field("1", Some("-0.5"))], true)),
            vec![CourseDiagnosticKind::NegativeTolerance]
        );
    }

    #[test]
    fn numeric_reports_field_structure() {
        assert_eq!(
            check_quiz_item(&numeric_fields(Vec::new(), true)),
            vec![CourseDiagnosticKind::EmptyAnswer { field: "answers" }]
        );
        assert_eq!(
            check_quiz_item(&numeric_fields(vec![field("1", None); 9], true)),
            vec![CourseDiagnosticKind::TooManyFields { max: 8, found: 9 }]
        );
        let mut reduced = field("1/2", None);
        reduced.reduced = true;
        assert_eq!(
            check_quiz_item(&numeric_fields(vec![reduced.clone()], true)),
            vec![CourseDiagnosticKind::ReducedWithoutFraction]
        );
        reduced.form = NumericForm::Fraction;
        assert_eq!(
            check_quiz_item(&numeric_fields(
                vec![reduced.clone(), field("1/3", None)],
                true
            )),
            Vec::new()
        );
        assert_eq!(
            check_quiz_item(&numeric_fields(vec![reduced, field("1/3", None)], false)),
            vec![CourseDiagnosticKind::UnorderedFieldsDiffer]
        );
    }

    #[test]
    fn exam_values_read_non_finite_and_range_from_yaml() {
        let nan: ExamSpec = parse_yaml(
            "id: e\nkind: major\ntitle: { ru: E }\npools: [{ from: x, pick: 1 }]\npass_ratio: .nan\n",
        )
        .expect("nan exam");
        assert_eq!(
            check_exam_values(&nan),
            vec![CourseDiagnosticKind::NotFinite {
                field: "pass_ratio",
            }]
        );
        assert_eq!(
            check_exam_values(&exam(1.5, None)),
            vec![CourseDiagnosticKind::PassRatioOutOfRange]
        );
        assert!(check_exam_values(&exam(1.0, Some(5))).is_empty());
    }

    #[test]
    fn exam_values_report_zero_time_limit() {
        assert_eq!(
            check_exam_values(&exam(0.5, Some(0))),
            vec![CourseDiagnosticKind::InvalidTimeLimit]
        );
    }

    #[test]
    fn timing_reports_non_finite_values_from_yaml() {
        let inf: TimingsOverride =
            parse_yaml("overrides:\n- { tid: s0.w0, start: .inf, end: 2.0 }\n")
                .expect("inf timings");
        assert_eq!(
            inf.overrides.first().and_then(check_timing),
            Some(CourseDiagnosticKind::NotFinite { field: "start" })
        );

        let nan: TimingsOverride =
            parse_yaml("overrides:\n- { tid: s0.w0, start: 1.0, end: .nan }\n")
                .expect("nan timings");
        assert_eq!(
            nan.overrides.first().and_then(check_timing),
            Some(CourseDiagnosticKind::NotFinite { field: "end" })
        );
    }

    #[test]
    fn timing_reports_inverted_range_and_accepts_valid() {
        let invalid = TimingOverride {
            tid: "s0.w0".into(),
            start: -1.0,
            end: 2.0,
        };
        assert_eq!(
            check_timing(&invalid),
            Some(CourseDiagnosticKind::InvalidTiming {
                tid: "s0.w0".into(),
            })
        );
        let valid = TimingOverride {
            tid: "s0.w0".into(),
            start: 0.0,
            end: 1.0,
        };
        assert_eq!(check_timing(&valid), None);
    }
}
