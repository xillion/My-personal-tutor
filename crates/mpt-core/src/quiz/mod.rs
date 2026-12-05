//! Проверка ответов и вид упражнения для фронтенда (ADR-14, ADR-25 п. 2, ADR-33).
//!
//! - [`check_answer`] — `QuizItem` + `Answer` → `AnswerResult`;
//! - [`view`] — `QuizItem` → `QuizItemView` без ответов, плитки и колонки перемешаны по seed;
//! - [`normalize`] — нормализация текста `type_answer`;
//! - [`parse_number`], [`numbers_match`], [`form_matches`], [`format_number`] — числа
//!   `numeric` (точные рациональные, ADR-33 п. 3).

mod normalize;
mod numeric;
mod view;

pub use normalize::normalize;
pub use numeric::{
    MAX_EXPONENT, MAX_NUMBER_CHARS, Notation, NumberError, NumberStyle, ParsedNumber, Rational,
    expected_style, form_matches, format_number, numbers_match, parse_number,
};
pub use view::view;

use crate::model::{
    Answer, AnswerResult, AssembleItem, LocalizedText, MatchPairsItem, MultiChoiceItem,
    NumericForm, NumericItem, QuizItem, QuizType, TypeAnswerItem,
};

/// Ответ не подходит к упражнению. Ошибка клиента (баг фронтенда или подделка IPC), а не
/// неверный ответ ребёнка: команда сессии отображает её в `app.invalid_argument`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum QuizError {
    /// Тип ответа не совпадает с типом упражнения.
    #[error("answer type {got:?} does not match quiz type {expected:?}")]
    TypeMismatch {
        /// Тип упражнения.
        expected: QuizType,
        /// Тип ответа.
        got: QuizType,
    },
    /// Ответ ссылается на то, чего нет в виде: индекс вне вариантов, повтор индекса, плитка
    /// или текст пары не из вида, пары не покрывают колонки ровно один раз.
    #[error("malformed answer: {0}")]
    MalformedAnswer(&'static str),
}

/// Проверить ответ ребёнка (семантика — ADR-33 п. 3–4, таблица — спецификация T-401.2).
///
/// Всегда заполняет `expected` (правильный ответ в форме `Answer`) и `explanation`
/// (`explain` упражнения); скрывает их при оставшейся попытке сессия (T-403).
///
/// # Errors
/// [`QuizError`], если ответ другого типа или не согласован с видом упражнения.
pub fn check_answer(item: &QuizItem, answer: &Answer) -> Result<AnswerResult, QuizError> {
    let expected_type = item.quiz_type();
    let got_type = answer.quiz_type();
    if expected_type != got_type {
        return Err(QuizError::TypeMismatch {
            expected: expected_type,
            got: got_type,
        });
    }

    let mut fields = Vec::new();
    let (correct, expected) = match (item, answer) {
        (QuizItem::SingleChoice(q), Answer::SingleChoice { index }) => {
            check_choice_index(*index, q.options.len())?;
            (*index == q.answer, Answer::SingleChoice { index: q.answer })
        }
        (QuizItem::ListenChoose(q), Answer::ListenChoose { index }) => {
            check_choice_index(*index, q.options.len())?;
            (*index == q.answer, Answer::ListenChoose { index: q.answer })
        }
        (QuizItem::MultiChoice(q), Answer::MultiChoice { indices }) => {
            check_multi_choice(q, indices)?
        }
        (QuizItem::TypeAnswer(q), Answer::TypeAnswer { text }) => check_text(q, text),
        (QuizItem::Assemble(q), Answer::Assemble { tokens }) => check_assemble(q, tokens)?,
        (QuizItem::MatchPairs(q), Answer::MatchPairs { pairs }) => check_match_pairs(q, pairs)?,
        (QuizItem::Numeric(q), Answer::Numeric { values }) => {
            let (correct, expected, per_field) = check_numeric(q, values)?;
            fields = per_field;
            (correct, expected)
        }
        // Тип уже сверен выше; ветка оставляет функцию без `panic!`/`unreachable!`.
        _ => {
            return Err(QuizError::TypeMismatch {
                expected: expected_type,
                got: got_type,
            });
        }
    };

    Ok(AnswerResult {
        correct,
        expected: Some(expected),
        explanation: explanation(item),
        fields,
    })
}

/// Результат «не знаю» (ответа нет): `correct: false`, `expected` — правильный ответ в той же
/// форме, что даёт [`check_answer`], `explanation` — `explain`; у `numeric` `fields` —
/// `false` на каждое поле, у остальных пусто. Для повторения (T-402, ADR-34) и квизов (T-403).
#[must_use]
pub fn reveal(item: &QuizItem) -> AnswerResult {
    let mut fields = Vec::new();
    let expected = match item {
        QuizItem::SingleChoice(q) => Answer::SingleChoice { index: q.answer },
        QuizItem::ListenChoose(q) => Answer::ListenChoose { index: q.answer },
        QuizItem::MultiChoice(q) => {
            let mut indices = q.answers.clone();
            indices.sort_unstable();
            indices.dedup();
            Answer::MultiChoice { indices }
        }
        QuizItem::TypeAnswer(q) => Answer::TypeAnswer {
            text: q.accept.first().cloned().unwrap_or_default(),
        },
        QuizItem::Assemble(q) => Answer::Assemble {
            tokens: q.tokens.clone(),
        },
        QuizItem::MatchPairs(q) => Answer::MatchPairs {
            pairs: q.pairs.clone(),
        },
        QuizItem::Numeric(q) => {
            fields = vec![false; q.answers.len()];
            // Тот же `expected`, что у `check_answer` с ответом автора: длина значений
            // совпадает с числом полей, поэтому `check_numeric` не может вернуть ошибку.
            let author_values: Vec<String> = q
                .answers
                .iter()
                .map(|field| field.answer.as_str().to_string())
                .collect();
            match check_numeric(q, &author_values) {
                Ok((_, expected, _)) => expected,
                Err(_) => Answer::Numeric { values: Vec::new() },
            }
        }
    };

    AnswerResult {
        correct: false,
        expected: Some(expected),
        explanation: explanation(item),
        fields,
    }
}

/// `explain` упражнения независимо от типа.
fn explanation(item: &QuizItem) -> Option<LocalizedText> {
    match item {
        QuizItem::SingleChoice(q) => q.explain.clone(),
        QuizItem::MultiChoice(q) => q.explain.clone(),
        QuizItem::TypeAnswer(q) => q.explain.clone(),
        QuizItem::Assemble(q) => q.explain.clone(),
        QuizItem::MatchPairs(q) => q.explain.clone(),
        QuizItem::Numeric(q) => q.explain.clone(),
        QuizItem::ListenChoose(q) => q.explain.clone(),
    }
}

/// Индекс варианта в границах `options`.
fn check_choice_index(index: u32, options_len: usize) -> Result<(), QuizError> {
    if index as usize >= options_len {
        return Err(QuizError::MalformedAnswer("choice index is out of range"));
    }
    Ok(())
}

/// `multi_choice`: индексы в границах, без повторов; верно при равенстве множеств.
fn check_multi_choice(
    item: &MultiChoiceItem,
    indices: &[u32],
) -> Result<(bool, Answer), QuizError> {
    let mut selected = Vec::with_capacity(indices.len());
    for &index in indices {
        check_choice_index(index, item.options.len())?;
        if selected.contains(&index) {
            return Err(QuizError::MalformedAnswer("duplicate choice index"));
        }
        selected.push(index);
    }
    selected.sort_unstable();

    let mut expected = item.answers.clone();
    expected.sort_unstable();
    expected.dedup();
    Ok((
        selected == expected,
        Answer::MultiChoice { indices: expected },
    ))
}

/// `type_answer`: нормализованное сравнение; пустой ввод — просто неверный ответ.
fn check_text(item: &TypeAnswerItem, text: &str) -> (bool, Answer) {
    let normalized = normalize(text, &item.normalize);
    let correct = !normalized.is_empty()
        && item
            .accept
            .iter()
            .any(|accepted| normalize(accepted, &item.normalize) == normalized);
    let expected_text = item.accept.first().cloned().unwrap_or_default();
    (
        correct,
        Answer::TypeAnswer {
            text: expected_text,
        },
    )
}

/// `assemble`: плитки должны входить в `tokens + distractors` с учётом кратности.
fn check_assemble(item: &AssembleItem, tokens: &[String]) -> Result<(bool, Answer), QuizError> {
    let mut available: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for text in item.tokens.iter().chain(&item.distractors) {
        *available.entry(text.as_str()).or_default() += 1;
    }
    for text in tokens {
        let Some(count) = available.get_mut(text.as_str()) else {
            return Err(QuizError::MalformedAnswer(
                "assemble tile is not part of the view",
            ));
        };
        if *count == 0 {
            return Err(QuizError::MalformedAnswer(
                "assemble tile is used more than once",
            ));
        }
        *count -= 1;
    }

    Ok((
        tokens == item.tokens.as_slice(),
        Answer::Assemble {
            tokens: item.tokens.clone(),
        },
    ))
}

/// `match_pairs`: ответ покрывает колонки ровно один раз; верно при равенстве мультимножеств.
fn check_match_pairs(
    item: &MatchPairsItem,
    answer_pairs: &[[String; 2]],
) -> Result<(bool, Answer), QuizError> {
    let mut answer_left = Vec::with_capacity(answer_pairs.len());
    let mut answer_right = Vec::with_capacity(answer_pairs.len());
    let mut actual = Vec::with_capacity(answer_pairs.len());
    for pair in answer_pairs {
        let [left, right] = pair;
        answer_left.push(left.as_str());
        answer_right.push(right.as_str());
        actual.push((left.as_str(), right.as_str()));
    }

    let mut expected_left = Vec::with_capacity(item.pairs.len());
    let mut expected_right = Vec::with_capacity(item.pairs.len());
    let mut expected = Vec::with_capacity(item.pairs.len());
    for pair in &item.pairs {
        let [left, right] = pair;
        expected_left.push(left.as_str());
        expected_right.push(right.as_str());
        expected.push((left.as_str(), right.as_str()));
    }

    if !same_multiset(answer_left, expected_left) {
        return Err(QuizError::MalformedAnswer(
            "match_pairs left column is not covered exactly once",
        ));
    }
    if !same_multiset(answer_right, expected_right) {
        return Err(QuizError::MalformedAnswer(
            "match_pairs right column is not covered exactly once",
        ));
    }

    actual.sort_unstable();
    expected.sort_unstable();
    Ok((
        actual == expected,
        Answer::MatchPairs {
            pairs: item.pairs.clone(),
        },
    ))
}

/// Равенство мультимножеств строк.
fn same_multiset(mut actual: Vec<&str>, mut expected: Vec<&str>) -> bool {
    if actual.len() != expected.len() {
        return false;
    }
    actual.sort_unstable();
    expected.sort_unstable();
    actual == expected
}

/// `numeric`: по полю — разбор, `form`/`reduced`, допуск; `ordered: false` — наибольшее
/// паросочетание. Нечисло и пустая строка — неверное поле, не ошибка; число значений ≠ числу
/// полей — [`QuizError::MalformedAnswer`]. Возвращает (всё верно, `expected`, верность полей).
fn check_numeric(
    item: &NumericItem,
    values: &[String],
) -> Result<(bool, Answer, Vec<bool>), QuizError> {
    if values.len() != item.answers.len() {
        return Err(QuizError::MalformedAnswer(
            "numeric values do not match fields",
        ));
    }

    struct Prepared {
        author: Option<ParsedNumber>,
        tolerance: Rational,
        unit: Option<String>,
        form: NumericForm,
        reduced: bool,
    }

    let mut prepared = Vec::with_capacity(item.answers.len());
    let mut expected = Vec::with_capacity(item.answers.len());
    for field in &item.answers {
        let author = parse_number(field.answer.as_str(), None).ok();
        let tolerance = field
            .tolerance
            .as_ref()
            .and_then(|text| parse_number(text.as_str(), None).ok())
            .map_or(Rational::ZERO, |parsed| parsed.value);
        match author {
            Some(parsed) => expected.push(format_number(
                parsed.value,
                expected_style(parsed.notation, field.form),
            )),
            // Валидатор не пропустит такой курс; без паники — поле никогда не верно.
            None => expected.push(field.answer.as_str().to_string()),
        }
        prepared.push(Prepared {
            author,
            tolerance,
            unit: field.unit.clone(),
            form: field.form,
            reduced: field.reduced,
        });
    }

    let fits = |input: &str, field: &Prepared| -> bool {
        let Some(author) = field.author else {
            return false;
        };
        let Ok(parsed) = parse_number(input, field.unit.as_deref()) else {
            return false;
        };
        form_matches(&parsed, field.form, field.reduced)
            && numbers_match(parsed.value, author.value, field.tolerance)
    };

    let mut fields = vec![false; values.len()];
    if item.ordered {
        for (index, value) in values.iter().enumerate() {
            fields[index] = fits(value, &prepared[index]);
        }
    } else {
        let size = values.len();
        let mut edges = vec![vec![false; size]; size];
        for (input, value) in values.iter().enumerate() {
            for (field, prepared) in prepared.iter().enumerate() {
                edges[input][field] = fits(value, prepared);
            }
        }
        // Кун: вводы по порядку, поля по порядку; `matched[field]` — ввод поля.
        let mut matched: Vec<Option<usize>> = vec![None; size];
        for input in 0..size {
            let mut visited = vec![false; size];
            let _ = augment(input, &edges, &mut matched, &mut visited);
        }
        for input in matched.into_iter().flatten() {
            fields[input] = true;
        }
    }

    let correct = !fields.is_empty() && fields.iter().all(|field| *field);
    Ok((correct, Answer::Numeric { values: expected }, fields))
}

/// Найти увеличивающую цепь Куна для ввода `input`.
fn augment(
    input: usize,
    edges: &[Vec<bool>],
    matched: &mut [Option<usize>],
    visited: &mut [bool],
) -> bool {
    for field in 0..edges[input].len() {
        if !edges[input][field] || visited[field] {
            continue;
        }
        visited[field] = true;
        let available = match matched[field] {
            Some(other) => augment(other, edges, matched, visited),
            None => true,
        };
        if available {
            matched[field] = Some(input);
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use crate::model::{
        ListenChooseItem, LocalizedText, MultiChoiceItem, Normalize, NumericField, NumericForm,
        NumericItem, SingleChoiceItem,
    };

    fn localized(text: &str) -> LocalizedText {
        let mut map = LocalizedText::new();
        map.insert("ru".to_string(), text.to_string());
        map
    }

    fn single_choice() -> QuizItem {
        QuizItem::SingleChoice(SingleChoiceItem {
            id: "q1".to_string(),
            prompt: Some(localized("Как читается слово?")),
            prompt_audio: Some("knight".to_string()),
            options: vec![
                "/knaɪt/".to_string(),
                "/naɪt/".to_string(),
                "/kniːt/".to_string(),
            ],
            answer: 1,
            targets: vec!["knight".to_string()],
            hint: Some(localized("Вспомни правило про kn")),
            explain: Some(localized("k перед n не читается")),
        })
    }

    fn listen_choose() -> QuizItem {
        QuizItem::ListenChoose(ListenChooseItem {
            id: "q6".to_string(),
            prompt: None,
            prompt_audio: "knife".to_string(),
            options: vec![
                "knife".to_string(),
                "knight".to_string(),
                "night".to_string(),
            ],
            answer: 0,
            targets: vec!["knife".to_string()],
            hint: None,
            explain: Some(localized("knife")),
        })
    }

    fn multi_choice() -> QuizItem {
        QuizItem::MultiChoice(MultiChoiceItem {
            id: "q5".to_string(),
            prompt: Some(localized("Где буква k не читается?")),
            prompt_audio: None,
            options: vec![
                "knight".to_string(),
                "kite".to_string(),
                "knife".to_string(),
            ],
            answers: vec![2, 0],
            targets: vec!["knight".to_string(), "knife".to_string()],
            hint: None,
            explain: Some(localized("knight и knife")),
        })
    }

    fn type_answer(accept: &[&str], normalize: &[Normalize]) -> QuizItem {
        QuizItem::TypeAnswer(TypeAnswerItem {
            id: "q2".to_string(),
            prompt: Some(localized("Переведи: меч")),
            prompt_audio: None,
            accept: accept.iter().map(|text| (*text).to_string()).collect(),
            normalize: normalize.to_vec(),
            targets: vec!["sword".to_string()],
            hint: None,
            explain: Some(localized("sword — меч")),
        })
    }

    fn assemble() -> QuizItem {
        QuizItem::Assemble(AssembleItem {
            id: "q3".to_string(),
            prompt: Some(localized("Собери фразу: Я никогда не сдамся")),
            prompt_audio: None,
            tokens: vec![
                "I".to_string(),
                "will".to_string(),
                "never".to_string(),
                "give".to_string(),
                "up".to_string(),
            ],
            distractors: vec!["gave".to_string(), "not".to_string()],
            targets: vec!["never-give-up".to_string()],
            hint: None,
            explain: Some(localized("never give up")),
        })
    }

    fn match_pairs() -> QuizItem {
        QuizItem::MatchPairs(MatchPairsItem {
            id: "q4".to_string(),
            prompt: None,
            prompt_audio: None,
            pairs: vec![
                ["knight".to_string(), "рыцарь".to_string()],
                ["sword".to_string(), "меч".to_string()],
                ["knife".to_string(), "нож".to_string()],
            ],
            targets: vec![
                "knight".to_string(),
                "sword".to_string(),
                "knife".to_string(),
            ],
            hint: None,
            explain: Some(localized("пары")),
        })
    }

    fn numeric(answer: &str, tolerance: &str) -> QuizItem {
        QuizItem::Numeric(NumericItem {
            id: "m1".to_string(),
            prompt: Some(localized("Найди E_k.")),
            prompt_audio: None,
            answers: vec![NumericField {
                answer: answer.into(),
                tolerance: Some(tolerance.into()),
                unit: Some("Дж".to_string()),
                label: None,
                form: NumericForm::Any,
                reduced: false,
            }],
            ordered: true,
            targets: vec!["kinetic-energy".to_string()],
            hint: None,
            explain: Some(localized("E_k = mv²/2")),
        })
    }

    fn numeric_answers(answers: &[&str], ordered: bool) -> QuizItem {
        QuizItem::Numeric(NumericItem {
            id: "m1".to_string(),
            prompt: None,
            prompt_audio: None,
            answers: answers
                .iter()
                .map(|answer| NumericField {
                    answer: (*answer).into(),
                    tolerance: None,
                    unit: None,
                    label: None,
                    form: NumericForm::Any,
                    reduced: false,
                })
                .collect(),
            ordered,
            targets: Vec::new(),
            hint: None,
            explain: Some(localized("числа")),
        })
    }

    fn with_form(mut item: QuizItem, form: NumericForm) -> QuizItem {
        let QuizItem::Numeric(numeric) = &mut item else {
            panic!("expected numeric");
        };
        numeric.answers[0].form = form;
        item
    }

    fn with_tolerance(mut item: QuizItem, tolerance: &str) -> QuizItem {
        let QuizItem::Numeric(numeric) = &mut item else {
            panic!("expected numeric");
        };
        numeric.answers[0].tolerance = Some(tolerance.into());
        item
    }

    fn with_unit(mut item: QuizItem, unit: &str) -> QuizItem {
        let QuizItem::Numeric(numeric) = &mut item else {
            panic!("expected numeric");
        };
        numeric.answers[0].unit = Some(unit.to_string());
        item
    }

    fn values(texts: &[&str]) -> Answer {
        Answer::Numeric {
            values: texts.iter().map(|text| (*text).to_string()).collect(),
        }
    }

    fn expected(texts: &[&str]) -> Option<Answer> {
        Some(values(texts))
    }

    fn all_items() -> Vec<QuizItem> {
        let all = [
            Normalize::Apostrophes,
            Normalize::Yo,
            Normalize::Case,
            Normalize::Trim,
        ];
        vec![
            single_choice(),
            listen_choose(),
            multi_choice(),
            type_answer(&["sword", "a sword"], &all),
            assemble(),
            match_pairs(),
            numeric("25", "0.01"),
        ]
    }

    #[test]
    fn single_choice_and_listen_choose_check() {
        let item = single_choice();
        let correct = check_answer(&item, &Answer::SingleChoice { index: 1 }).unwrap();
        assert!(correct.correct);
        assert_eq!(correct.expected, Some(Answer::SingleChoice { index: 1 }));
        assert_eq!(
            correct.explanation,
            Some(localized("k перед n не читается"))
        );

        let wrong = check_answer(&item, &Answer::SingleChoice { index: 0 }).unwrap();
        assert!(!wrong.correct);
        assert_eq!(wrong.expected, Some(Answer::SingleChoice { index: 1 }));
        assert!(matches!(
            check_answer(&item, &Answer::SingleChoice { index: 3 }),
            Err(QuizError::MalformedAnswer(_))
        ));

        let item = listen_choose();
        assert!(
            check_answer(&item, &Answer::ListenChoose { index: 0 })
                .unwrap()
                .correct
        );
        let wrong = check_answer(&item, &Answer::ListenChoose { index: 2 }).unwrap();
        assert!(!wrong.correct);
        assert_eq!(wrong.expected, Some(Answer::ListenChoose { index: 0 }));
        assert!(matches!(
            check_answer(&item, &Answer::ListenChoose { index: 3 }),
            Err(QuizError::MalformedAnswer(_))
        ));
    }

    #[test]
    fn multi_choice_checks() {
        let item = multi_choice();
        let correct = check_answer(
            &item,
            &Answer::MultiChoice {
                indices: vec![0, 2],
            },
        )
        .unwrap();
        assert!(correct.correct);
        assert_eq!(
            correct.expected,
            Some(Answer::MultiChoice {
                indices: vec![0, 2]
            })
        );
        assert!(correct.explanation.is_some());

        let missing = check_answer(&item, &Answer::MultiChoice { indices: vec![0] }).unwrap();
        assert!(!missing.correct);
        assert_eq!(
            missing.expected,
            Some(Answer::MultiChoice {
                indices: vec![0, 2]
            })
        );

        let empty = check_answer(&item, &Answer::MultiChoice { indices: vec![] }).unwrap();
        assert!(!empty.correct);

        assert!(matches!(
            check_answer(
                &item,
                &Answer::MultiChoice {
                    indices: vec![0, 0, 2]
                }
            ),
            Err(QuizError::MalformedAnswer(_))
        ));
        assert!(matches!(
            check_answer(&item, &Answer::MultiChoice { indices: vec![3] }),
            Err(QuizError::MalformedAnswer(_))
        ));
    }

    #[test]
    fn type_answer_checks() {
        let all = [
            Normalize::Apostrophes,
            Normalize::Yo,
            Normalize::Case,
            Normalize::Trim,
        ];
        let item = type_answer(&["sword", "a sword"], &all);
        let correct = check_answer(
            &item,
            &Answer::TypeAnswer {
                text: "  A  Sword ".to_string(),
            },
        )
        .unwrap();
        assert!(correct.correct);
        assert_eq!(
            correct.expected,
            Some(Answer::TypeAnswer {
                text: "sword".to_string()
            })
        );
        assert!(correct.explanation.is_some());

        let blank = check_answer(
            &item,
            &Answer::TypeAnswer {
                text: "   ".to_string(),
            },
        )
        .unwrap();
        assert!(!blank.correct);

        let wrong = check_answer(
            &item,
            &Answer::TypeAnswer {
                text: "shield".to_string(),
            },
        )
        .unwrap();
        assert!(!wrong.correct);

        // Без правила `yo` ё и е различаются; `case` при этом работает (пример 2).
        let item = type_answer(&["ёж"], &[Normalize::Case]);
        let wrong = check_answer(
            &item,
            &Answer::TypeAnswer {
                text: "ЕЖ".to_string(),
            },
        )
        .unwrap();
        assert!(!wrong.correct);
        let correct = check_answer(
            &item,
            &Answer::TypeAnswer {
                text: "ЁЖ".to_string(),
            },
        )
        .unwrap();
        assert!(correct.correct);
    }

    #[test]
    fn assemble_checks() {
        let item = assemble();
        let answer = |tokens: &[&str]| Answer::Assemble {
            tokens: tokens.iter().map(|text| (*text).to_string()).collect(),
        };

        let correct = check_answer(&item, &answer(&["I", "will", "never", "give", "up"])).unwrap();
        assert!(correct.correct);
        assert_eq!(
            correct.expected,
            Some(answer(&["I", "will", "never", "give", "up"]))
        );
        assert!(correct.explanation.is_some());

        assert!(
            !check_answer(&item, &answer(&["I", "will", "not", "give", "up"]))
                .unwrap()
                .correct
        );
        let empty = check_answer(&item, &answer(&[])).unwrap();
        assert!(!empty.correct);

        assert!(matches!(
            check_answer(&item, &answer(&["I", "I", "will"])),
            Err(QuizError::MalformedAnswer(_))
        ));
        assert!(matches!(
            check_answer(&item, &answer(&["unknown"])),
            Err(QuizError::MalformedAnswer(_))
        ));
        assert!(matches!(
            check_answer(&item, &answer(&["gave", "gave"])),
            Err(QuizError::MalformedAnswer(_))
        ));
    }

    #[test]
    fn match_pairs_checks() {
        let item = match_pairs();
        let pairs = |values: &[[&str; 2]]| Answer::MatchPairs {
            pairs: values
                .iter()
                .map(|[left, right]| [(*left).to_string(), (*right).to_string()])
                .collect(),
        };

        let correct = check_answer(
            &item,
            &pairs(&[["knight", "рыцарь"], ["sword", "меч"], ["knife", "нож"]]),
        )
        .unwrap();
        assert!(correct.correct);
        assert_eq!(
            correct.expected,
            Some(pairs(&[
                ["knight", "рыцарь"],
                ["sword", "меч"],
                ["knife", "нож"],
            ]))
        );

        // Порядок пар не важен.
        assert!(
            check_answer(
                &item,
                &pairs(&[["knife", "нож"], ["knight", "рыцарь"], ["sword", "меч"],]),
            )
            .unwrap()
            .correct
        );

        let wrong = check_answer(
            &item,
            &pairs(&[["knight", "меч"], ["sword", "рыцарь"], ["knife", "нож"]]),
        )
        .unwrap();
        assert!(!wrong.correct);

        assert!(matches!(
            check_answer(
                &item,
                &pairs(&[["knight", "рыцарь"], ["knight", "меч"], ["knife", "нож"],]),
            ),
            Err(QuizError::MalformedAnswer(_))
        ));
        assert!(matches!(
            check_answer(&item, &pairs(&[])),
            Err(QuizError::MalformedAnswer(_))
        ));

        // Дубликаты текстов: пары различаются только правой частью (пример 6).
        let item = QuizItem::MatchPairs(MatchPairsItem {
            id: "q7".to_string(),
            prompt: None,
            prompt_audio: None,
            pairs: vec![
                ["a".to_string(), "x".to_string()],
                ["a".to_string(), "y".to_string()],
            ],
            targets: Vec::new(),
            hint: None,
            explain: None,
        });
        assert!(
            check_answer(&item, &pairs(&[["a", "y"], ["a", "x"]]))
                .unwrap()
                .correct
        );
    }

    #[test]
    fn numeric_checks() {
        let item = numeric("25", "0.01");
        let answer = |text: &str| Answer::Numeric {
            values: vec![text.to_string()],
        };
        assert!(check_answer(&item, &answer("25,005 дж")).unwrap().correct);
        assert!(check_answer(&item, &answer("25")).unwrap().correct);
        let wrong = check_answer(&item, &answer("двадцать пять")).unwrap();
        assert!(!wrong.correct);
        assert_eq!(wrong.fields, vec![false]);
        assert_eq!(wrong.expected, expected(&["25"]));
        assert!(wrong.explanation.is_some());
        assert!(!check_answer(&item, &answer("")).unwrap().correct);

        let item = numeric("2.5", "0");
        assert!(check_answer(&item, &answer("2,5")).unwrap().correct);
        let wrong = check_answer(&item, &answer("2.4")).unwrap();
        assert!(!wrong.correct);
        // Ответ показывается с запятой независимо от ввода (ADR-33 п. 4, T-401.4).
        assert_eq!(wrong.expected, expected(&["2,5"]));
    }

    #[test]
    fn numeric_accepts_equivalent_writings_and_expected_style() {
        // Пример 1 и 1b.
        let item = numeric_answers(&["3/2"], true);
        let correct = check_answer(&item, &values(&["1 1/2"])).unwrap();
        assert!(correct.correct);
        assert_eq!(correct.expected, expected(&["3/2"]));

        let item = with_form(numeric_answers(&["1 1/2"], true), NumericForm::Fraction);
        let correct = check_answer(&item, &values(&["3/2"])).unwrap();
        assert!(correct.correct);
        assert_eq!(correct.expected, expected(&["1 1/2"]));
        assert!(!check_answer(&item, &values(&["1,5"])).unwrap().correct);

        // Пример 2 и 2b.
        let item = with_form(numeric_answers(&["1/3"], true), NumericForm::Decimal);
        let correct = check_answer(&item, &values(&["0,(3)"])).unwrap();
        assert!(correct.correct);
        assert_eq!(correct.expected, expected(&["0,(3)"]));
        assert!(!check_answer(&item, &values(&["0,33"])).unwrap().correct);
        assert!(!check_answer(&item, &values(&["1/3"])).unwrap().correct);

        let item = with_tolerance(item, "0.01");
        assert!(check_answer(&item, &values(&["0,33"])).unwrap().correct);

        // Пример 3 и 3b.
        let mut reduced = with_form(numeric_answers(&["1/2"], true), NumericForm::Fraction);
        let QuizItem::Numeric(numeric) = &mut reduced else {
            panic!("expected numeric");
        };
        numeric.answers[0].reduced = true;
        assert!(!check_answer(&reduced, &values(&["2/4"])).unwrap().correct);
        assert!(check_answer(&reduced, &values(&["1/2"])).unwrap().correct);
        assert!(!check_answer(&reduced, &values(&["0,5"])).unwrap().correct);

        let item = numeric_answers(&["1/2"], true);
        for text in ["2/4", "0.5", ",5"] {
            assert!(
                check_answer(&item, &values(&[text])).unwrap().correct,
                "{text}"
            );
        }

        // Пример 8.
        let item = numeric_answers(&["0.3"], true);
        assert!(check_answer(&item, &values(&["0,3"])).unwrap().correct);
        let item = numeric_answers(&["1/3"], true);
        assert!(
            !check_answer(&item, &values(&["0,3333333333"]))
                .unwrap()
                .correct
        );
    }

    #[test]
    fn numeric_strips_units_and_formats_exponents() {
        // Пример 4.
        let item = with_unit(
            with_form(numeric_answers(&["1,5·10^-3"], true), NumericForm::Decimal),
            "м",
        );
        for text in [
            "1,5·10^-3 м",
            "0,0015м",
            "1,5e-3",
            "1,5×10⁻³ М",
            "1,5 * 10^-3",
        ] {
            let result = check_answer(&item, &values(&[text])).unwrap();
            assert!(result.correct, "{text}");
            assert_eq!(result.expected, expected(&["1,5·10⁻³"]), "{text}");
        }
        assert!(
            !check_answer(&item, &values(&["1,5·10^-2 м"]))
                .unwrap()
                .correct
        );

        // Пример 5: YAML-число 1e7 приходит строкой `10000000`.
        let item = with_unit(numeric_answers(&["10000000"], true), "м");
        for text in [
            "10 000 000",
            "10\u{00A0}000\u{00A0}000",
            "10\u{202F}000\u{202F}000",
            "10000000",
        ] {
            let result = check_answer(&item, &values(&[text])).unwrap();
            assert!(result.correct, "{text}");
            assert_eq!(
                result.expected,
                expected(&["10\u{00A0}000\u{00A0}000"]),
                "{text}"
            );
        }
        assert!(
            !check_answer(&item, &values(&["10 0000 000"]))
                .unwrap()
                .correct
        );
    }

    #[test]
    fn numeric_unordered_uses_a_maximum_matching() {
        // Пример 6.
        let item = numeric_answers(&["2", "3"], false);
        let correct = check_answer(&item, &values(&["3", "2"])).unwrap();
        assert!(correct.correct);
        assert_eq!(correct.fields, vec![true, true]);

        // Пример 6b.
        let wrong = check_answer(&item, &values(&["2", "2"])).unwrap();
        assert!(!wrong.correct);
        assert_eq!(wrong.fields, vec![true, false]);

        // Пример 6c.
        assert!(matches!(
            check_answer(&item, &values(&["2"])),
            Err(QuizError::MalformedAnswer(_))
        ));

        // Пример 6d.
        let item = numeric_answers(&["2", "2"], false);
        assert!(check_answer(&item, &values(&["2", "2"])).unwrap().correct);

        // Пример 6e: при `ordered` порядок важен.
        let item = numeric_answers(&["2", "3"], true);
        let wrong = check_answer(&item, &values(&["3", "2"])).unwrap();
        assert!(!wrong.correct);
        assert_eq!(wrong.fields, vec![false, false]);
    }

    #[test]
    fn type_mismatch_is_an_error() {
        let item = single_choice();
        assert_eq!(
            check_answer(
                &item,
                &Answer::TypeAnswer {
                    text: "sword".to_string()
                }
            ),
            Err(QuizError::TypeMismatch {
                expected: QuizType::SingleChoice,
                got: QuizType::TypeAnswer,
            })
        );
        let item = numeric("25", "0");
        assert!(matches!(
            check_answer(&item, &Answer::SingleChoice { index: 0 }),
            Err(QuizError::TypeMismatch {
                expected: QuizType::Numeric,
                got: QuizType::SingleChoice,
            })
        ));
    }

    #[test]
    fn expected_answer_from_result_is_correct_for_every_type() {
        for item in all_items() {
            let wrong = match &item {
                QuizItem::SingleChoice(_) => Answer::SingleChoice { index: 0 },
                QuizItem::ListenChoose(_) => Answer::ListenChoose { index: 2 },
                QuizItem::MultiChoice(_) => Answer::MultiChoice { indices: vec![] },
                QuizItem::TypeAnswer(_) => Answer::TypeAnswer {
                    text: String::new(),
                },
                QuizItem::Assemble(_) => Answer::Assemble { tokens: vec![] },
                QuizItem::MatchPairs(q) => {
                    let mut left = Vec::with_capacity(q.pairs.len());
                    let mut right = Vec::with_capacity(q.pairs.len());
                    for [left_text, right_text] in &q.pairs {
                        left.push(left_text.clone());
                        right.push(right_text.clone());
                    }
                    if let Some(first) = right.first().cloned() {
                        right.rotate_left(1);
                        debug_assert!(right.contains(&first));
                    }
                    Answer::MatchPairs {
                        pairs: left
                            .into_iter()
                            .zip(right)
                            .map(|(left, right)| [left, right])
                            .collect(),
                    }
                }
                QuizItem::Numeric(_) => Answer::Numeric {
                    values: vec![String::new()],
                },
            };
            let result = check_answer(&item, &wrong).unwrap();
            assert!(result.explanation.is_some(), "{}", item.id());
            let expected = result.expected.expect("check_answer always fills expected");
            assert!(
                check_answer(&item, &expected).unwrap().correct,
                "expected answer is not correct for {}",
                item.id()
            );
        }
    }

    #[test]
    fn reveal_returns_the_same_expected_answer_for_every_type() {
        for item in all_items() {
            let revealed = reveal(&item);
            assert!(!revealed.correct, "{}", item.id());
            assert_eq!(revealed.explanation, explanation(&item), "{}", item.id());
            let expected = revealed
                .expected
                .clone()
                .expect("reveal always fills expected");
            let checked = check_answer(&item, &expected).unwrap();
            assert_eq!(revealed.expected, checked.expected, "{}", item.id());
            assert!(checked.correct, "{}", item.id());
            if let QuizItem::Numeric(q) = &item {
                assert_eq!(revealed.fields, vec![false; q.answers.len()]);
            } else {
                assert!(revealed.fields.is_empty(), "{}", item.id());
            }
        }
    }
}
