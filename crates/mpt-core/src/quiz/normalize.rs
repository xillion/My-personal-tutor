//! Нормализация ответа `type_answer` (ADR-14, ADR-33 п. 3).

use crate::model::Normalize;

/// Нормализовать текст по набору правил; порядок правил в `rules` не важен, повторы
/// игнорируются. Правила применяются в фиксированном порядке: `apostrophes`, `yo`, `case`,
/// `trim`. Без NFC: составные и предсоставленные символы различаются (как `headword_key`).
#[must_use]
#[allow(clippy::todo)] // реализация — T-401.2
pub fn normalize(text: &str, rules: &[Normalize]) -> String {
    let _ = (text, rules);
    todo!()
}
