//! `QuizItem` → `QuizItemView` (ADR-25 п. 2, ADR-33 п. 2).

use crate::model::{
    AssembleItem, MatchPairsItem, NumericFieldView, QuizBodyView, QuizItem, QuizItemView,
};
use crate::rng::SeededRng;

/// Вид упражнения для фронтенда без ответов, `targets`, `explain` и id озвучки.
///
/// Плитки `assemble` и колонки `match_pairs` перемешаны генератором
/// `SeededRng::for_key(seed, item.id())`; порядок не совпадает с ответом, если это возможно
/// (ADR-33 п. 2). Варианты `single_choice`/`multi_choice`/`listen_choose` — в порядке
/// упражнения. `template` = `None` (его ставит `cards::card_view`).
#[must_use]
pub fn view(item: &QuizItem, seed: u64) -> QuizItemView {
    let mut rng = SeededRng::for_key(seed, item.id());
    let (prompt, hint, has_prompt_audio, body) = match item {
        QuizItem::SingleChoice(q) => (
            q.prompt.clone(),
            q.hint.clone(),
            q.prompt_audio.is_some(),
            QuizBodyView::SingleChoice {
                options: q.options.clone(),
            },
        ),
        QuizItem::MultiChoice(q) => (
            q.prompt.clone(),
            q.hint.clone(),
            q.prompt_audio.is_some(),
            QuizBodyView::MultiChoice {
                options: q.options.clone(),
            },
        ),
        QuizItem::TypeAnswer(q) => (
            q.prompt.clone(),
            q.hint.clone(),
            q.prompt_audio.is_some(),
            QuizBodyView::TypeAnswer,
        ),
        QuizItem::Assemble(q) => (
            q.prompt.clone(),
            q.hint.clone(),
            q.prompt_audio.is_some(),
            QuizBodyView::Assemble {
                tiles: shuffled_tiles(q, &mut rng),
            },
        ),
        QuizItem::MatchPairs(q) => {
            let (left, right) = shuffled_columns(q, &mut rng);
            (
                q.prompt.clone(),
                q.hint.clone(),
                q.prompt_audio.is_some(),
                QuizBodyView::MatchPairs { left, right },
            )
        }
        QuizItem::Numeric(q) => (
            q.prompt.clone(),
            q.hint.clone(),
            q.prompt_audio.is_some(),
            QuizBodyView::Numeric {
                fields: q
                    .answers
                    .iter()
                    .map(|field| NumericFieldView {
                        label: field.label.clone(),
                        unit: field.unit.clone(),
                        form: field.form,
                        reduced: field.reduced,
                    })
                    .collect(),
            },
        ),
        QuizItem::ListenChoose(q) => (
            q.prompt.clone(),
            q.hint.clone(),
            // `prompt_audio` обязателен, поэтому у `listen_choose` флаг всегда `true`.
            true,
            QuizBodyView::ListenChoose {
                options: q.options.clone(),
            },
        ),
    };
    QuizItemView {
        id: item.id().to_string(),
        prompt,
        has_prompt_audio,
        hint,
        template: None,
        body,
    }
}

/// Плитка вида: текст и пометка «токен i» (`None` — дистрактор).
struct Tile {
    text: String,
    token: Option<usize>,
}

/// Перемешать `tokens` + `distractors` и, если токен-плитки легли в порядке ответа, поменять
/// две первые различающиеся токен-плитки (ADR-33 п. 2).
fn shuffled_tiles(item: &AssembleItem, rng: &mut SeededRng) -> Vec<String> {
    let mut tiles: Vec<Tile> = item
        .tokens
        .iter()
        .enumerate()
        .map(|(index, text)| Tile {
            text: text.clone(),
            token: Some(index),
        })
        .chain(item.distractors.iter().map(|text| Tile {
            text: text.clone(),
            token: None,
        }))
        .collect();
    rng.shuffle(&mut tiles);

    let token_order: Vec<&str> = tiles
        .iter()
        .filter(|tile| tile.token.is_some())
        .map(|tile| tile.text.as_str())
        .collect();
    let expected: Vec<&str> = item.tokens.iter().map(String::as_str).collect();
    if token_order == expected
        && has_two_distinct(&item.tokens)
        && let Some(p0) = tiles.iter().position(|tile| tile.token.is_some())
        && let Some(first_text) = tiles.get(p0).map(|tile| tile.text.clone())
    {
        let p1 = tiles
            .iter()
            .enumerate()
            .skip(p0 + 1)
            .find(|(_, tile)| tile.token.is_some() && tile.text != first_text)
            .map(|(index, _)| index);
        if let Some(p1) = p1 {
            tiles.swap(p0, p1);
        }
    }

    tiles.into_iter().map(|tile| tile.text).collect()
}

/// Есть ли в `tokens` хотя бы два различных текста.
fn has_two_distinct(tokens: &[String]) -> bool {
    tokens
        .first()
        .is_some_and(|first| tokens.iter().any(|token| token != first))
}

/// Перемешать колонки пар и, если пары выстроились как в ответе, попытаться переставить
/// правые элементы (ADR-33 п. 2).
fn shuffled_columns(item: &MatchPairsItem, rng: &mut SeededRng) -> (Vec<String>, Vec<String>) {
    let mut left = Vec::with_capacity(item.pairs.len());
    let mut right = Vec::with_capacity(item.pairs.len());
    for pair in &item.pairs {
        let [left_text, right_text] = pair;
        left.push(left_text.clone());
        right.push(right_text.clone());
    }
    rng.shuffle(&mut left);
    rng.shuffle(&mut right);

    if right.len() > 1 && columns_aligned(&left, &right, &item.pairs) {
        let original = right.clone();
        let mut resolved = false;
        for k in 1..right.len() {
            let same_as_first = right
                .first()
                .zip(right.get(k))
                .is_some_and(|(first, candidate)| first == candidate);
            if same_as_first {
                continue;
            }
            right.swap(0, k);
            if !columns_aligned(&left, &right, &item.pairs) {
                resolved = true;
                break;
            }
        }
        if !resolved {
            right = original;
        }
    }
    (left, right)
}

/// Мультимножество пар `(left[k], right[k])` равно мультимножеству `pairs`.
fn columns_aligned(left: &[String], right: &[String], pairs: &[[String; 2]]) -> bool {
    if left.len() != pairs.len() || right.len() != pairs.len() {
        return false;
    }
    let mut expected = Vec::with_capacity(pairs.len());
    for pair in pairs {
        let [left_text, right_text] = pair;
        expected.push((left_text.as_str(), right_text.as_str()));
    }
    let mut actual: Vec<(&str, &str)> = left
        .iter()
        .zip(right)
        .map(|(left_text, right_text)| (left_text.as_str(), right_text.as_str()))
        .collect();
    expected.sort_unstable();
    actual.sort_unstable();
    actual == expected
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use std::collections::HashSet;

    use serde_json::Value;

    use super::*;
    use crate::model::{
        ListenChooseItem, LocalizedText, MultiChoiceItem, NumericField, NumericForm, NumericItem,
        SingleChoiceItem, TypeAnswerItem,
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
            answers: vec![0, 2],
            targets: vec!["knight".to_string(), "knife".to_string()],
            hint: None,
            explain: Some(localized("knight и knife")),
        })
    }

    fn type_answer() -> QuizItem {
        QuizItem::TypeAnswer(TypeAnswerItem {
            id: "q2".to_string(),
            prompt: Some(localized("Переведи: меч")),
            prompt_audio: None,
            accept: vec!["sword".to_string(), "a sword".to_string()],
            normalize: vec![
                crate::model::Normalize::Case,
                crate::model::Normalize::Trim,
                crate::model::Normalize::Apostrophes,
                crate::model::Normalize::Yo,
            ],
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

    fn numeric() -> QuizItem {
        QuizItem::Numeric(NumericItem {
            id: "m1".to_string(),
            prompt: Some(localized("Найди E_k.")),
            prompt_audio: None,
            answers: vec![NumericField {
                answer: "25".into(),
                tolerance: Some("0.01".into()),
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

    fn all_items() -> Vec<QuizItem> {
        vec![
            single_choice(),
            multi_choice(),
            type_answer(),
            assemble(),
            match_pairs(),
            numeric(),
            listen_choose(),
        ]
    }

    const FORBIDDEN_KEYS: [&str; 12] = [
        "answer",
        "answers",
        "accept",
        "targets",
        "explain",
        "tokens",
        "pairs",
        "promptAudio",
        "prompt_audio",
        "normalize",
        "tolerance",
        "distractors",
    ];

    fn find_forbidden_key(value: &Value) -> Option<String> {
        match value {
            Value::Object(map) => {
                for key in map.keys() {
                    if FORBIDDEN_KEYS.contains(&key.as_str()) {
                        return Some(key.clone());
                    }
                }
                map.values().find_map(find_forbidden_key)
            }
            Value::Array(items) => items.iter().find_map(find_forbidden_key),
            _ => None,
        }
    }

    fn collect_strings(value: &Value, out: &mut Vec<String>) {
        match value {
            Value::String(text) => out.push(text.clone()),
            Value::Array(items) => {
                for item in items {
                    collect_strings(item, out);
                }
            }
            Value::Object(map) => {
                for item in map.values() {
                    collect_strings(item, out);
                }
            }
            _ => {}
        }
    }

    fn allowed_strings(item: &QuizItem) -> Vec<String> {
        match item {
            QuizItem::SingleChoice(q) => q.options.clone(),
            QuizItem::MultiChoice(q) => q.options.clone(),
            QuizItem::ListenChoose(q) => q.options.clone(),
            QuizItem::Assemble(q) => q.tokens.iter().chain(&q.distractors).cloned().collect(),
            QuizItem::MatchPairs(q) => q
                .pairs
                .iter()
                .flat_map(|[left, right]| [left.clone(), right.clone()])
                .collect(),
            QuizItem::TypeAnswer(_) | QuizItem::Numeric(_) => Vec::new(),
        }
    }

    fn secret_strings(item: &QuizItem) -> Vec<String> {
        let mut secrets = item.targets().to_vec();
        match item {
            QuizItem::SingleChoice(q) => secrets.extend(q.prompt_audio.clone()),
            QuizItem::MultiChoice(q) => secrets.extend(q.prompt_audio.clone()),
            QuizItem::TypeAnswer(q) => secrets.extend(q.prompt_audio.clone()),
            QuizItem::Assemble(q) => secrets.extend(q.prompt_audio.clone()),
            QuizItem::MatchPairs(q) => secrets.extend(q.prompt_audio.clone()),
            QuizItem::Numeric(q) => secrets.extend(q.prompt_audio.clone()),
            QuizItem::ListenChoose(q) => secrets.push(q.prompt_audio.clone()),
        }
        secrets
    }

    #[test]
    fn view_json_has_no_answer_fields() {
        for item in all_items() {
            let view = view(&item, 7);
            let value = serde_json::to_value(&view).unwrap();
            assert_eq!(find_forbidden_key(&value), None, "{}", item.id());

            let mut strings = Vec::new();
            collect_strings(&value, &mut strings);
            let allowed = allowed_strings(&item);
            for secret in secret_strings(&item) {
                let leaked = strings
                    .iter()
                    .any(|text| text == &secret && !allowed.contains(text));
                assert!(!leaked, "{} leaks {secret:?}", item.id());
            }
        }
    }

    #[test]
    fn view_common_fields_match_the_item() {
        let item = single_choice();
        let QuizItem::SingleChoice(single) = &item else {
            panic!("expected single_choice");
        };
        let rendered = view(&item, 1);
        assert_eq!(rendered.id, "q1");
        assert_eq!(rendered.prompt, single.prompt);
        assert_eq!(rendered.hint, single.hint);
        assert!(rendered.has_prompt_audio);
        assert_eq!(rendered.template, None);
        let QuizBodyView::SingleChoice { options } = &rendered.body else {
            panic!("expected single_choice body");
        };
        assert_eq!(options, &single.options);

        let listen = listen_choose();
        assert!(view(&listen, 1).has_prompt_audio);
        let quiet = type_answer();
        assert!(!view(&quiet, 1).has_prompt_audio);
        let numeric = numeric();
        let QuizBodyView::Numeric { fields } = &view(&numeric, 1).body else {
            panic!("expected numeric body");
        };
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].unit.as_deref(), Some("Дж"));
    }

    #[test]
    fn tile_order_never_matches_answer() {
        let item = assemble();
        let QuizItem::Assemble(assemble) = &item else {
            panic!("expected assemble");
        };
        for seed in 0..200 {
            let view = view(&item, seed);
            let QuizBodyView::Assemble { tiles } = &view.body else {
                panic!("expected assemble body");
            };
            let visible_tokens: Vec<String> = tiles
                .iter()
                .filter(|tile| assemble.tokens.contains(tile))
                .cloned()
                .collect();
            assert_ne!(
                visible_tokens, assemble.tokens,
                "assemble order is the answer at seed {seed}"
            );
        }

        let item = match_pairs();
        let QuizItem::MatchPairs(pairs) = &item else {
            panic!("expected match_pairs");
        };
        for seed in 0..200 {
            let view = view(&item, seed);
            let QuizBodyView::MatchPairs { left, right } = &view.body else {
                panic!("expected match_pairs body");
            };
            assert!(
                !columns_aligned(left, right, &pairs.pairs),
                "pair columns are the answer at seed {seed}"
            );
        }
    }

    #[test]
    fn same_seed_gives_same_view_and_seeds_vary() {
        let item = assemble();
        assert_eq!(view(&item, 42), view(&item, 42));

        let mut orders = HashSet::new();
        for seed in 0..20 {
            let view = view(&item, seed);
            let QuizBodyView::Assemble { tiles } = view.body else {
                panic!("expected assemble body");
            };
            orders.insert(tiles);
        }
        assert!(orders.len() >= 2);

        let item = match_pairs();
        let mut orders = HashSet::new();
        for seed in 0..20 {
            let view = view(&item, seed);
            let QuizBodyView::MatchPairs { left, right } = view.body else {
                panic!("expected match_pairs body");
            };
            orders.insert((left, right));
        }
        assert!(orders.len() >= 2);
    }

    #[test]
    fn tiles_and_columns_are_permutations_of_the_source() {
        let item = assemble();
        let QuizItem::Assemble(assemble) = &item else {
            panic!("expected assemble");
        };
        let mut expected: Vec<String> = assemble
            .tokens
            .iter()
            .chain(&assemble.distractors)
            .cloned()
            .collect();
        expected.sort_unstable();
        for seed in 0..20 {
            let view = view(&item, seed);
            let QuizBodyView::Assemble { tiles } = view.body else {
                panic!("expected assemble body");
            };
            let mut actual = tiles;
            actual.sort_unstable();
            assert_eq!(actual, expected);
        }

        let item = match_pairs();
        let QuizItem::MatchPairs(pairs) = &item else {
            panic!("expected match_pairs");
        };
        let mut expected_left: Vec<String> =
            pairs.pairs.iter().map(|[left, _]| left.clone()).collect();
        let mut expected_right: Vec<String> =
            pairs.pairs.iter().map(|[_, right]| right.clone()).collect();
        expected_left.sort_unstable();
        expected_right.sort_unstable();
        for seed in 0..20 {
            let view = view(&item, seed);
            let QuizBodyView::MatchPairs {
                mut left,
                mut right,
            } = view.body
            else {
                panic!("expected match_pairs body");
            };
            left.sort_unstable();
            right.sort_unstable();
            assert_eq!(left, expected_left);
            assert_eq!(right, expected_right);
        }
    }
}
