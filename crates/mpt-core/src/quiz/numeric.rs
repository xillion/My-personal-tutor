//! Числа `numeric`: разбор ввода ребёнка, сравнение с допуском, показ (ADR-33 п. 3).

/// Разобрать число, введённое ребёнком: `2,5` и `2.5`, знак, пробелы-разделители тысяч,
/// необязательная единица `unit` в конце. `None` — не число (ответ неверный, не ошибка).
#[must_use]
#[allow(clippy::todo)] // реализация — T-401.2
pub fn parse_number(text: &str, unit: Option<&str>) -> Option<f64> {
    let _ = (text, unit);
    todo!()
}

/// `|value - expected| ≤ tolerance + 1e-9 · max(1, |expected|)`; поправка гасит ошибку
/// двоичного представления (`0.1 + 0.2`). Нечисловые значения — `false`.
#[must_use]
#[allow(clippy::todo)] // реализация — T-401.2
pub fn numbers_match(value: f64, expected: f64, tolerance: f64) -> bool {
    let _ = (value, expected, tolerance);
    todo!()
}

/// Кратчайшая точная запись числа (`25`, `2.5`, `-0.125`) без экспоненты; при
/// `decimal_comma` — с запятой (`2,5`).
#[must_use]
#[allow(clippy::todo)] // реализация — T-401.2
pub fn format_number(value: f64, decimal_comma: bool) -> String {
    let _ = (value, decimal_comma);
    todo!()
}
