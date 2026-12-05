//! Числа `numeric`: разбор ввода ребёнка, сравнение с допуском, показ (ADR-33 п. 3).

use std::borrow::Cow;

/// Разобрать число, введённое ребёнком: `2,5` и `2.5`, знак, пробелы-разделители тысяч,
/// необязательная единица `unit` в конце. `None` — не число (ответ неверный, не ошибка).
#[must_use]
pub fn parse_number(text: &str, unit: Option<&str>) -> Option<f64> {
    if text.chars().count() > 64 {
        return None;
    }

    let trimmed = text.trim();
    let mut value: Cow<'_, str> = Cow::Borrowed(trimmed);
    if let Some(unit) = unit
        && !unit.is_empty()
    {
        let unit_lower = unit.to_lowercase();
        let lower = trimmed.to_lowercase();
        if let Some(prefix) = lower.strip_suffix(&unit_lower) {
            value = Cow::Owned(prefix.trim().to_string());
        }
    }

    let mut number = value.as_ref();
    let mut negative = false;
    if let Some(first) = number.chars().next()
        && matches!(first, '-' | '+' | '\u{2212}')
    {
        negative = first != '+';
        number = number.get(first.len_utf8()..).unwrap_or("");
    }

    let (int_part, frac_part) = match number.find([',', '.']) {
        Some(pos) => (
            number.get(..pos).unwrap_or(""),
            number.get(pos + 1..).unwrap_or(""),
        ),
        None => (number, ""),
    };
    if int_part.is_empty() && frac_part.is_empty() {
        return None;
    }
    if !frac_part.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    // `sep frac` (`.5`, `,5`): целой части может не быть.
    let digits = if int_part.is_empty() {
        String::new()
    } else {
        parse_integer_part(int_part)?
    };

    let mut ascii = String::with_capacity(digits.len() + frac_part.len() + 2);
    if negative {
        ascii.push('-');
    }
    ascii.push_str(&digits);
    if !frac_part.is_empty() {
        ascii.push('.');
        ascii.push_str(frac_part);
    }
    ascii
        .parse::<f64>()
        .ok()
        .filter(|parsed| parsed.is_finite())
}

/// Разделители тысяч `d{1,3}(W d{3})+`: пробел, неразрывный и узкий неразрывный пробел.
const THOUSANDS_SEPARATORS: [char; 3] = [' ', '\u{00A0}', '\u{202F}'];

/// Цифры целой части без разделителей или в группах по три; `None` — не по грамматике.
fn parse_integer_part(int: &str) -> Option<String> {
    if int.is_empty() {
        return None;
    }
    if int.bytes().all(|byte| byte.is_ascii_digit()) {
        return Some(int.to_string());
    }

    let mut digits = String::with_capacity(int.len());
    let mut group_len = 0usize;
    let mut groups = 0usize;
    for c in int.chars() {
        if THOUSANDS_SEPARATORS.contains(&c) {
            let valid = if groups == 0 {
                (1..=3).contains(&group_len)
            } else {
                group_len == 3
            };
            if !valid {
                return None;
            }
            groups += 1;
            group_len = 0;
        } else if c.is_ascii_digit() {
            digits.push(c);
            group_len += 1;
        } else {
            return None;
        }
    }
    if groups == 0 || group_len != 3 {
        return None;
    }
    Some(digits)
}

/// `|value - expected| ≤ tolerance + 1e-9 · max(1, |expected|)`; поправка гасит ошибку
/// двоичного представления (`0.1 + 0.2`). Нечисловые значения — `false`.
#[must_use]
pub fn numbers_match(value: f64, expected: f64, tolerance: f64) -> bool {
    value.is_finite()
        && expected.is_finite()
        && (value - expected).abs() <= tolerance.max(0.0) + 1e-9 * expected.abs().max(1.0)
}

/// Кратчайшая точная запись числа (`25`, `2.5`, `-0.125`) без экспоненты; при
/// `decimal_comma` — с запятой (`2,5`).
#[must_use]
pub fn format_number(value: f64, decimal_comma: bool) -> String {
    // Display `f64` не использует экспоненту; `-0.0` печатается как `-0`, а нужен `0`.
    let value = if value == 0.0 { 0.0 } else { value };
    let text = format!("{value}");
    if decimal_comma {
        text.replace('.', ",")
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn parse_number_accepts_the_table() {
        assert_eq!(parse_number("2,5", None), Some(2.5));
        assert_eq!(parse_number("2.5", None), Some(2.5));
        assert_eq!(parse_number(" 2.5 ", None), Some(2.5));
        assert_eq!(parse_number("−3", None), Some(-3.0));
        assert_eq!(parse_number("-3", None), Some(-3.0));
        assert_eq!(parse_number("+3", None), Some(3.0));
        assert_eq!(parse_number(".5", None), Some(0.5));
        assert_eq!(parse_number(",5", None), Some(0.5));
        assert_eq!(parse_number("5.", None), Some(5.0));
        assert_eq!(parse_number("1 000", None), Some(1000.0));
        assert_eq!(parse_number("1\u{a0}000,5", None), Some(1000.5));
        assert_eq!(parse_number("12 345 678", None), Some(12_345_678.0));
        assert_eq!(parse_number("1,000", None), Some(1.0));
    }

    #[test]
    fn parse_number_rejects_non_numbers() {
        for text in [
            "",
            "-",
            ".",
            ",",
            "1e3",
            "1/2",
            "inf",
            "NaN",
            "2,5,1",
            "2.5,1",
            "--1",
            "10 00",
            "1 0",
            "1  000",
            "1 2345",
            "1\u{2009}000",
            "abc",
        ] {
            assert_eq!(parse_number(text, None), None, "{text:?}");
        }
        let too_long = "1".repeat(65);
        assert_eq!(parse_number(&too_long, None), None);
        let longest = format!("1{}", "0".repeat(63));
        assert_eq!(longest.chars().count(), 64);
        assert_eq!(parse_number(&longest, None), Some(1e63));
    }

    #[test]
    fn parse_number_strips_only_a_matching_unit_suffix() {
        assert_eq!(parse_number("25 Дж", Some("Дж")), Some(25.0));
        assert_eq!(parse_number("25дж", Some("Дж")), Some(25.0));
        assert_eq!(parse_number("25 ДЖ", Some("Дж")), Some(25.0));
        assert_eq!(parse_number("25 кг", Some("Дж")), None);
        assert_eq!(parse_number("25 Дж", None), None);
        assert_eq!(parse_number("25", Some("")), Some(25.0));
    }

    #[test]
    fn numbers_match_uses_tolerance_and_is_finite_only() {
        assert!(numbers_match(25.0, 25.0, 0.0));
        assert!(numbers_match(0.1 + 0.2, 0.3, 0.0));
        assert!(numbers_match(24.99, 25.0, 0.01));
        assert!(!numbers_match(24.98, 25.0, 0.01));
        assert!(!numbers_match(f64::NAN, 25.0, 1.0));
        assert!(!numbers_match(25.0, f64::NAN, 1.0));
        assert!(numbers_match(25.0, 25.0, -1.0));
    }

    #[test]
    fn format_number_table() {
        assert_eq!(format_number(25.0, false), "25");
        assert_eq!(format_number(2.5, false), "2.5");
        assert_eq!(format_number(2.5, true), "2,5");
        assert_eq!(format_number(-0.125, false), "-0.125");
        assert_eq!(format_number(-0.125, true), "-0,125");
        assert_eq!(format_number(-0.0, false), "0");
        assert_eq!(format_number(-0.0, true), "0");
    }
}
