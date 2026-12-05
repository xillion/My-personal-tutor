//! Нормализация ответа `type_answer` (ADR-14, ADR-33 п. 3).

use crate::model::Normalize;

/// Нормализовать текст по набору правил; порядок правил в `rules` не важен, повторы
/// игнорируются. Правила применяются в фиксированном порядке: `apostrophes`, `yo`, `case`,
/// `trim`. Без NFC: составные и предсоставленные символы различаются (как `headword_key`).
#[must_use]
pub fn normalize(text: &str, rules: &[Normalize]) -> String {
    let mut out = text.to_string();
    if rules.contains(&Normalize::Apostrophes) {
        out = out
            .chars()
            .map(|c| match c {
                '\u{2019}' | '\u{2018}' | '\u{02BC}' | '\u{0060}' | '\u{00B4}' | '\u{2032}' => '\'',
                '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{00AB}' | '\u{00BB}' | '\u{2033}' => '"',
                other => other,
            })
            .collect();
    }
    if rules.contains(&Normalize::Yo) {
        out = out
            .chars()
            .map(|c| match c {
                'ё' => 'е',
                'Ё' => 'Е',
                other => other,
            })
            .collect();
    }
    if rules.contains(&Normalize::Case) {
        out = out.to_lowercase();
    }
    if rules.contains(&Normalize::Trim) {
        // `split_whitespace` уже обрезает края и схлопывает каждую серию Unicode
        // `White_Space` — ровно семантика `model::vocab::headword_key`.
        let mut trimmed = String::with_capacity(out.len());
        for word in out.split_whitespace() {
            if !trimmed.is_empty() {
                trimmed.push(' ');
            }
            trimmed.push_str(word);
        }
        out = trimmed;
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    const ALL: [Normalize; 4] = [
        Normalize::Apostrophes,
        Normalize::Yo,
        Normalize::Case,
        Normalize::Trim,
    ];

    #[test]
    fn normalize_table() {
        assert_eq!(normalize("  Don’t   STOP ", &ALL), "don't stop");
        assert_eq!(normalize("«Ёлка»", &ALL), "\"елка\"");
        assert_eq!(normalize(" Ёж ", &[Normalize::Case]), " ёж ");
        assert_eq!(normalize("ЁЖ", &[Normalize::Yo]), "ЕЖ");
        assert_eq!(normalize("a\t\u{a0} b", &[Normalize::Trim]), "a b");
        assert_eq!(normalize(" A’ ", &[]), " A’ ");
        assert_ne!(normalize("e\u{301}", &ALL), normalize("é", &ALL));
    }

    #[test]
    fn normalize_applies_rules_in_fixed_order_regardless_of_list_order() {
        let ordered = [
            Normalize::Apostrophes,
            Normalize::Yo,
            Normalize::Case,
            Normalize::Trim,
        ];
        let shuffled = [
            Normalize::Trim,
            Normalize::Case,
            Normalize::Yo,
            Normalize::Apostrophes,
        ];
        assert_eq!(
            normalize("«Ёлка»", &ordered),
            normalize("«Ёлка»", &shuffled)
        );
        assert_eq!(
            normalize(
                "  A  ",
                &[Normalize::Trim, Normalize::Case, Normalize::Trim]
            ),
            "a"
        );
    }

    #[test]
    fn normalize_apostrophes_maps_every_typographic_mark() {
        let apostrophes = [
            '\u{2019}', '\u{2018}', '\u{02BC}', '\u{0060}', '\u{00B4}', '\u{2032}',
        ]
        .iter()
        .collect::<String>();
        let quotes = [
            '\u{201C}', '\u{201D}', '\u{201E}', '\u{00AB}', '\u{00BB}', '\u{2033}',
        ]
        .iter()
        .collect::<String>();
        assert_eq!(normalize(&apostrophes, &[Normalize::Apostrophes]), "''''''");
        assert_eq!(
            normalize(&quotes, &[Normalize::Apostrophes]),
            "\"\"\"\"\"\""
        );
    }
}
