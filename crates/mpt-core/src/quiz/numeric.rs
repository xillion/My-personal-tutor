//! Числа `numeric` (ADR-33 п. 3): точный разбор ввода ребёнка и ответа автора в
//! рациональное число, сравнение с допуском, проверка требуемой записи, показ ответа.
//!
//! Грамматика, нормализация и таблица примеров — спецификация T-401.4. Арифметика точная:
//! `i128` с проверкой переполнения; переполнение — не число ([`NumberError::Overflow`]).

use std::collections::HashMap;

use crate::model::NumericForm;

/// Наибольшая длина записи числа в символах (с единицей); длиннее — не число.
pub const MAX_NUMBER_CHARS: usize = 64;

/// Наибольший модуль показателя степени (`1e38`, `10^-38`); больше — [`NumberError::Overflow`].
pub const MAX_EXPONENT: u32 = 38;

/// Рациональное число в несократимом виде: `den > 0`, `gcd(|num|, den) = 1`, ноль — `0/1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rational {
    num: i128,
    den: i128,
}

impl Rational {
    /// Ноль.
    pub const ZERO: Self = Self { num: 0, den: 1 };

    /// `num/den`, сокращённое, знак — у числителя. `None` при `den = 0` или переполнении
    /// (`i128::MIN`).
    #[must_use]
    pub fn new(num: i128, den: i128) -> Option<Self> {
        if den == 0 || num == i128::MIN || den == i128::MIN {
            return None;
        }
        let (num, den) = if den < 0 { (-num, -den) } else { (num, den) };
        let divisor = gcd(num.checked_abs()?, den);
        Some(Self {
            num: num / divisor,
            den: den / divisor,
        })
    }

    /// Целое число.
    #[must_use]
    pub const fn from_integer(value: i128) -> Self {
        Self { num: value, den: 1 }
    }

    /// Числитель (со знаком).
    #[must_use]
    pub const fn numer(self) -> i128 {
        self.num
    }

    /// Знаменатель, > 0.
    #[must_use]
    pub const fn denom(self) -> i128 {
        self.den
    }

    /// Приближение `f64` (запасной путь сравнения с допуском при переполнении).
    #[must_use]
    pub fn to_f64(self) -> f64 {
        self.num as f64 / self.den as f64
    }

    /// Противоположное число; `None`, если `num = i128::MIN`.
    fn negated(self) -> Option<Self> {
        Some(Self {
            num: self.num.checked_neg()?,
            den: self.den,
        })
    }
}

/// Наибольший общий делитель неотрицательных чисел; `gcd(0, n) = n`.
fn gcd(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        let remainder = a % b;
        a = b;
        b = remainder;
    }
    a
}

/// Запись, которой написано число.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Notation {
    /// `42`, `10 000 000`, `-3`.
    Integer,
    /// `2,5`, `.5`, `5.`, `42 000,56`.
    Decimal,
    /// Периодическая дробь `0,(3)`, `1,2(6)`.
    Periodic,
    /// Обыкновенная дробь `1/2`, `-3/4`, `7/3`.
    Fraction,
    /// Смешанное число `1 1/2`, `-2 3/4`.
    Mixed,
    /// Экспонента `1e3`, `1,5e-3`, `1,5·10^3`, `1,5×10³`, `10^-3`.
    Exponent,
}

/// Результат разбора числа.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedNumber {
    /// Значение.
    pub value: Rational,
    /// Запись.
    pub notation: Notation,
    /// Дробь записана несократимой (`Fraction`: `gcd(p, q) = 1`; `Mixed`: дробная часть
    /// несократима). Для остальных записей — `true`.
    pub lowest_terms: bool,
}

/// Почему текст — не число. Для ввода ребёнка — просто неверный ответ; для ответа автора —
/// диагностика `mptc check`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NumberError {
    /// Не по грамматике (в т. ч. пусто, длиннее [`MAX_NUMBER_CHARS`], `inf`, `nan`).
    #[error("not a number")]
    Syntax,
    /// Знаменатель дроби равен нулю.
    #[error("zero denominator")]
    ZeroDenominator,
    /// Не помещается в `i128` или показатель больше [`MAX_EXPONENT`].
    #[error("number is out of range")]
    Overflow,
}

/// Как показать правильный ответ (`AnswerResult.expected`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberStyle {
    /// Десятичная с запятой; непериодическая — конечная, иначе `0,(3)`.
    Decimal,
    /// `p/q` (несократимая; целое — без `/1`).
    Fraction,
    /// `n p/q` при `|value| > 1` и нецелом значении, иначе как `Fraction`.
    Mixed,
    /// `m·10ⁿ` с запятой и надстрочным показателем (`1,5·10⁻³`).
    Exponent,
}

/// Разобрать число ребёнка или автора: необязательная единица `unit` в конце (без учёта
/// регистра, пробел перед ней не обязателен), затем грамматика спецификации T-401.4.
///
/// # Errors
/// [`NumberError`] — не число.
pub fn parse_number(text: &str, unit: Option<&str>) -> Result<ParsedNumber, NumberError> {
    if text.chars().count() > MAX_NUMBER_CHARS {
        return Err(NumberError::Syntax);
    }

    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(NumberError::Syntax);
    }

    // Единица сравнивается без учёта регистра; дальше разбирается нижний регистр,
    // поэтому `E` = `e`.
    let lower = trimmed.to_lowercase();
    let mut number = lower.as_str();
    if let Some(unit) = unit
        && !unit.is_empty()
        && let Some(prefix) = number.strip_suffix(unit.to_lowercase().as_str())
    {
        number = prefix.trim_end();
    }
    if number.is_empty() {
        return Err(NumberError::Syntax);
    }

    let mut negative = false;
    if let Some(first) = number.chars().next()
        && matches!(first, '-' | '+' | '−')
    {
        negative = first != '+';
        number = &number[first.len_utf8()..];
    }
    if number.is_empty() {
        return Err(NumberError::Syntax);
    }

    let mut parsed = parse_unsigned(number)?;
    if negative {
        parsed.value = parsed.value.negated().ok_or(NumberError::Overflow)?;
    }
    Ok(parsed)
}

/// Разбор без знака: варианты грамматики в порядке спецификации.
fn parse_unsigned(text: &str) -> Result<ParsedNumber, NumberError> {
    if let Some(parsed) = parse_mixed(text)? {
        return Ok(parsed);
    }
    if let Some(parsed) = parse_fraction(text)? {
        return Ok(parsed);
    }
    if let Some(parsed) = parse_periodic(text)? {
        return Ok(parsed);
    }
    if let Some(parsed) = parse_exponent(text)? {
        return Ok(parsed);
    }
    if let Some(parsed) = parse_decimal(text)? {
        return Ok(parsed);
    }
    Err(NumberError::Syntax)
}

/// `DIGITS` — ASCII-цифры, значение с проверкой переполнения.
fn parse_digits(text: &str) -> Result<i128, NumberError> {
    let mut value: i128 = 0;
    for byte in text.bytes() {
        if !byte.is_ascii_digit() {
            return Err(NumberError::Syntax);
        }
        value = value
            .checked_mul(10)
            .and_then(|value| value.checked_add(i128::from(byte - b'0')))
            .ok_or(NumberError::Overflow)?;
    }
    Ok(value)
}

/// `SP` — ровно один из пробелов-разделителей тысяч.
fn is_space(char: char) -> bool {
    matches!(char, ' ' | '\u{00A0}' | '\u{202F}')
}

/// `MUL` — знаки умножения.
fn is_mul(char: char) -> bool {
    matches!(char, '·' | '⋅' | '×' | '*')
}

/// `INTG`: цифры без пробелов или группы `D{1,3} (SP D{3})+`.
fn parse_integer_part(text: &str) -> Result<Option<i128>, NumberError> {
    if text.is_empty() {
        return Ok(None);
    }
    if text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Ok(Some(parse_digits(text)?));
    }

    let groups: Vec<&str> = text.split(is_space).collect();
    if groups.len() < 2 {
        return Ok(None);
    }
    let first = groups[0];
    if first.is_empty() || first.len() > 3 || !first.bytes().all(|byte| byte.is_ascii_digit()) {
        return Ok(None);
    }
    for group in &groups[1..] {
        if group.len() != 3 || !group.bytes().all(|byte| byte.is_ascii_digit()) {
            return Ok(None);
        }
    }
    let digits = groups.concat();
    Ok(Some(parse_digits(&digits)?))
}

/// `DEC`: `INTG [SEP D*]` или `SEP D+`; `None` — не по грамматике.
fn parse_decimal(text: &str) -> Result<Option<ParsedNumber>, NumberError> {
    let mut separator = None;
    for (index, char) in text.char_indices() {
        if matches!(char, ',' | '.') {
            if separator.is_some() {
                return Ok(None);
            }
            separator = Some((index, char.len_utf8()));
        }
    }

    let Some((index, length)) = separator else {
        let Some(integer) = parse_integer_part(text)? else {
            return Ok(None);
        };
        return Ok(Some(ParsedNumber {
            value: Rational::from_integer(integer),
            notation: Notation::Integer,
            lowest_terms: true,
        }));
    };

    let integer_text = &text[..index];
    let fraction_text = &text[index + length..];
    if !fraction_text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Ok(None);
    }

    let (numerator, denominator) = if integer_text.is_empty() {
        if fraction_text.is_empty() {
            return Ok(None);
        }
        let scale = pow10(shift_len(fraction_text.len())?).ok_or(NumberError::Overflow)?;
        let fraction = parse_digits(fraction_text)?;
        (fraction, scale)
    } else {
        let Some(integer) = parse_integer_part(integer_text)? else {
            return Ok(None);
        };
        if fraction_text.is_empty() {
            (integer, 1)
        } else {
            let scale = pow10(shift_len(fraction_text.len())?).ok_or(NumberError::Overflow)?;
            let fraction = parse_digits(fraction_text)?;
            let numerator = integer
                .checked_mul(scale)
                .and_then(|value| value.checked_add(fraction))
                .ok_or(NumberError::Overflow)?;
            (numerator, scale)
        }
    };

    let value = Rational::new(numerator, denominator).ok_or(NumberError::Overflow)?;
    Ok(Some(ParsedNumber {
        value,
        notation: Notation::Decimal,
        lowest_terms: true,
    }))
}

/// `FRAC`: `DIGITS "/" DIGITS`; знаменатель 0 — [`NumberError::ZeroDenominator`].
fn parse_fraction(text: &str) -> Result<Option<ParsedNumber>, NumberError> {
    let Some((numerator_text, denominator_text)) = split_fraction(text) else {
        return Ok(None);
    };
    let denominator = parse_digits(denominator_text)?;
    if denominator == 0 {
        return Err(NumberError::ZeroDenominator);
    }
    let numerator = parse_digits(numerator_text)?;
    let lowest_terms = gcd(numerator, denominator) == 1;
    let value = Rational::new(numerator, denominator).ok_or(NumberError::Overflow)?;
    Ok(Some(ParsedNumber {
        value,
        notation: Notation::Fraction,
        lowest_terms,
    }))
}

/// Разбить `DIGITS "/" DIGITS`; `None` — не дробь (в т. ч. пробелы, несколько `/`).
fn split_fraction(text: &str) -> Option<(&str, &str)> {
    let mut parts = text.split('/');
    let numerator = parts.next()?;
    let denominator = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    if numerator.is_empty()
        || denominator.is_empty()
        || !numerator.bytes().all(|byte| byte.is_ascii_digit())
        || !denominator.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    Some((numerator, denominator))
}

/// `MIXED`: `DIGITS SP FRAC`, целая ≥ 1, `0 < num < den`.
fn parse_mixed(text: &str) -> Result<Option<ParsedNumber>, NumberError> {
    let mut parts = text.split(is_space);
    let Some(integer_text) = parts.next() else {
        return Ok(None);
    };
    let Some(fraction_text) = parts.next() else {
        return Ok(None);
    };
    if parts.next().is_some()
        || integer_text.is_empty()
        || !integer_text.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Ok(None);
    }
    let Some((numerator_text, denominator_text)) = split_fraction(fraction_text) else {
        return Ok(None);
    };

    let integer = parse_digits(integer_text)?;
    if integer < 1 {
        return Ok(None);
    }
    let denominator = parse_digits(denominator_text)?;
    if denominator == 0 {
        return Err(NumberError::ZeroDenominator);
    }
    let numerator = parse_digits(numerator_text)?;
    if numerator == 0 || numerator >= denominator {
        return Ok(None);
    }

    let lowest_terms = gcd(numerator, denominator) == 1;
    let total = integer
        .checked_mul(denominator)
        .and_then(|value| value.checked_add(numerator))
        .ok_or(NumberError::Overflow)?;
    let value = Rational::new(total, denominator).ok_or(NumberError::Overflow)?;
    Ok(Some(ParsedNumber {
        value,
        notation: Notation::Mixed,
        lowest_terms,
    }))
}

/// `PERIODIC`: `INTG SEP D* "(" D+ ")"`.
fn parse_periodic(text: &str) -> Result<Option<ParsedNumber>, NumberError> {
    if text.matches('(').count() != 1 || text.matches(')').count() != 1 || !text.ends_with(')') {
        return Ok(None);
    }
    let Some(open) = text.find('(') else {
        return Ok(None);
    };
    let close = text.len() - 1;
    let period_text = &text[open + 1..close];
    if period_text.is_empty() || !period_text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Ok(None);
    }

    let head = &text[..open];
    let mut separator = None;
    for (index, char) in head.char_indices() {
        if matches!(char, ',' | '.') {
            if separator.is_some() {
                return Ok(None);
            }
            separator = Some((index, char.len_utf8()));
        }
    }
    let Some((index, length)) = separator else {
        return Ok(None);
    };
    let integer_text = &head[..index];
    let preperiod_text = &head[index + length..];
    if !preperiod_text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Ok(None);
    }
    let Some(integer) = parse_integer_part(integer_text)? else {
        return Ok(None);
    };

    let preperiod = parse_digits(preperiod_text)?;
    let period = parse_digits(period_text)?;
    let preperiod_shift = pow10(shift_len(preperiod_text.len())?).ok_or(NumberError::Overflow)?;
    let period_shift = pow10(shift_len(period_text.len())?).ok_or(NumberError::Overflow)?;
    let period_base = period_shift.checked_sub(1).ok_or(NumberError::Overflow)?;

    // Цифры дробной части до скобки и в скобках: `N_all − N_pre`, затем
    // `I + (N_all − N_pre) / (10^k·(10^p − 1))`.
    let all_digits = preperiod
        .checked_mul(period_shift)
        .and_then(|value| value.checked_add(period))
        .ok_or(NumberError::Overflow)?;
    let repeated = all_digits
        .checked_sub(preperiod)
        .ok_or(NumberError::Overflow)?;
    let denominator = preperiod_shift
        .checked_mul(period_base)
        .ok_or(NumberError::Overflow)?;
    let numerator = integer
        .checked_mul(denominator)
        .and_then(|value| value.checked_add(repeated))
        .ok_or(NumberError::Overflow)?;
    let value = Rational::new(numerator, denominator).ok_or(NumberError::Overflow)?;
    Ok(Some(ParsedNumber {
        value,
        notation: Notation::Periodic,
        lowest_terms: true,
    }))
}

/// `EXP` во всех трёх записях: `DEC e [SIGN] D+`, `[DEC MUL] 10^ [SIGN] D+`,
/// `[DEC MUL] 10 [⁻|⁺] SUP+`.
fn parse_exponent(text: &str) -> Result<Option<ParsedNumber>, NumberError> {
    if let Some(position) = text.find('e') {
        if text[position + 1..].contains('e') {
            return Ok(None);
        }
        let mantissa_text = &text[..position];
        let Some(exponent) = parse_exponent_digits(&text[position + 1..])? else {
            return Ok(None);
        };
        let Some(mantissa) = parse_decimal(mantissa_text)? else {
            return Ok(None);
        };
        let value = apply_exponent(mantissa.value, exponent)?;
        return Ok(Some(ParsedNumber {
            value,
            notation: Notation::Exponent,
            lowest_terms: true,
        }));
    }

    if let Some(position) = text.find('^') {
        if text[position + 1..].contains('^') {
            return Ok(None);
        }
        let Some(exponent) = parse_exponent_digits(&text[position + 1..])? else {
            return Ok(None);
        };
        let Some(mantissa) = parse_power_mantissa(&text[..position])? else {
            return Ok(None);
        };
        let value = apply_exponent(mantissa, exponent)?;
        return Ok(Some(ParsedNumber {
            value,
            notation: Notation::Exponent,
            lowest_terms: true,
        }));
    }

    parse_superscript_exponent(text)
}

/// `[DEC MUL]` перед `10^`; `None` — мантиссы нет/она не по грамматике, `Some(1)` — её нет.
fn parse_power_mantissa(text: &str) -> Result<Option<Rational>, NumberError> {
    let Some(head) = text.strip_suffix("10") else {
        return Ok(None);
    };
    if head.is_empty() {
        return Ok(Some(Rational::from_integer(1)));
    }

    let mut mantissa = head;
    if let Some(last) = mantissa.chars().last()
        && is_space(last)
    {
        mantissa = &mantissa[..mantissa.len() - last.len_utf8()];
    }
    let Some(sign) = mantissa.chars().last() else {
        return Ok(None);
    };
    if !is_mul(sign) {
        return Ok(None);
    }
    mantissa = &mantissa[..mantissa.len() - sign.len_utf8()];
    if let Some(last) = mantissa.chars().last()
        && is_space(last)
    {
        mantissa = &mantissa[..mantissa.len() - last.len_utf8()];
    }
    if mantissa.is_empty() {
        return Ok(None);
    }
    let Some(parsed) = parse_decimal(mantissa)? else {
        return Ok(None);
    };
    Ok(Some(parsed.value))
}

/// `[DEC MUL] 10 [⁻|⁺] SUP+` — показатель надстрочными цифрами.
fn parse_superscript_exponent(text: &str) -> Result<Option<ParsedNumber>, NumberError> {
    let mut start = text.len();
    for (index, char) in text.char_indices().rev() {
        if superscript_digit(char).is_some() {
            start = index;
        } else {
            break;
        }
    }
    if start == text.len() {
        return Ok(None);
    }

    let superscript = &text[start..];
    let before = &text[..start];
    let (negative, core) = match before.chars().last() {
        Some('⁻') => (true, &before[..before.len() - '⁻'.len_utf8()]),
        Some('⁺') => (false, &before[..before.len() - '⁺'.len_utf8()]),
        _ => (false, before),
    };
    if !core.ends_with("10") {
        return Ok(None);
    }
    let Some(mantissa) = parse_power_mantissa(core)? else {
        return Ok(None);
    };

    let mut exponent: i128 = 0;
    for char in superscript.chars() {
        let Some(digit) = superscript_digit(char) else {
            return Ok(None);
        };
        exponent = exponent
            .checked_mul(10)
            .and_then(|value| value.checked_add(i128::from(digit)))
            .ok_or(NumberError::Overflow)?;
    }
    if negative {
        exponent = exponent.checked_neg().ok_or(NumberError::Overflow)?;
    }
    let value = apply_exponent(mantissa, exponent)?;
    Ok(Some(ParsedNumber {
        value,
        notation: Notation::Exponent,
        lowest_terms: true,
    }))
}

/// `[SIGN] DIGITS` показателя степени; `None` — не по грамматике.
fn parse_exponent_digits(text: &str) -> Result<Option<i128>, NumberError> {
    let (negative, digits) = match text.chars().next() {
        Some(sign @ ('-' | '+' | '−')) => (sign != '+', &text[sign.len_utf8()..]),
        _ => (false, text),
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Ok(None);
    }
    let value = parse_digits(digits)?;
    Ok(Some(if negative { -value } else { value }))
}

/// `мантисса · 10^exponent`; показатель ограничен [`MAX_EXPONENT`].
fn apply_exponent(mantissa: Rational, exponent: i128) -> Result<Rational, NumberError> {
    let limit = i128::from(MAX_EXPONENT);
    if exponent > limit || exponent < -limit {
        return Err(NumberError::Overflow);
    }
    let value = if exponent >= 0 {
        let factor = pow10(shift_len_u32(exponent)?).ok_or(NumberError::Overflow)?;
        let numerator = mantissa
            .num
            .checked_mul(factor)
            .ok_or(NumberError::Overflow)?;
        Rational::new(numerator, mantissa.den)
    } else {
        let factor = pow10(shift_len_u32(-exponent)?).ok_or(NumberError::Overflow)?;
        let denominator = mantissa
            .den
            .checked_mul(factor)
            .ok_or(NumberError::Overflow)?;
        Rational::new(mantissa.num, denominator)
    };
    value.ok_or(NumberError::Overflow)
}

/// `10^n`; `None` при переполнении `i128`.
fn pow10(exponent: u32) -> Option<i128> {
    let mut value: i128 = 1;
    for _ in 0..exponent {
        value = value.checked_mul(10)?;
    }
    Some(value)
}

/// Длина цифровой строки как показатель степени.
fn shift_len(length: usize) -> Result<u32, NumberError> {
    u32::try_from(length).map_err(|_| NumberError::Overflow)
}

/// Неотрицательный `i128` как `u32` (для степени 10).
fn shift_len_u32(value: i128) -> Result<u32, NumberError> {
    u32::try_from(value).map_err(|_| NumberError::Overflow)
}

/// Надстрочная цифра `SUP`.
fn superscript_digit(char: char) -> Option<u32> {
    match char {
        '\u{2070}' => Some(0),
        '\u{00B9}' => Some(1),
        '\u{00B2}' => Some(2),
        '\u{00B3}' => Some(3),
        '\u{2074}' => Some(4),
        '\u{2075}' => Some(5),
        '\u{2076}' => Some(6),
        '\u{2077}' => Some(7),
        '\u{2078}' => Some(8),
        '\u{2079}' => Some(9),
        _ => None,
    }
}

/// `|value − expected| ≤ tolerance` точно; при переполнении `i128` — в `f64` с поправкой
/// `1e-12·max(1, |expected|)`.
#[must_use]
pub fn numbers_match(value: Rational, expected: Rational, tolerance: Rational) -> bool {
    if tolerance == Rational::ZERO {
        return value == expected;
    }

    let exact = (|| {
        let left = value.num.checked_mul(expected.den)?;
        let right = expected.num.checked_mul(value.den)?;
        let difference = left.checked_sub(right)?.checked_abs()?;
        let denominator = value.den.checked_mul(expected.den)?;
        let limit = tolerance.num.checked_mul(denominator)?;
        let scaled = difference.checked_mul(tolerance.den)?;
        Some(scaled <= limit)
    })();
    if let Some(matched) = exact {
        return matched;
    }

    let approximation = value.to_f64();
    let target = expected.to_f64();
    let allowed = tolerance.to_f64();
    (approximation - target).abs() <= allowed + 1e-12 * target.abs().max(1.0)
}

/// Запись ребёнка подходит под `form` (и `reduced`) поля.
#[must_use]
pub fn form_matches(parsed: &ParsedNumber, form: NumericForm, reduced: bool) -> bool {
    match form {
        NumericForm::Any => true,
        NumericForm::Fraction => {
            matches!(parsed.notation, Notation::Fraction | Notation::Mixed)
                && (!reduced || parsed.lowest_terms)
        }
        NumericForm::Decimal => matches!(
            parsed.notation,
            Notation::Integer | Notation::Decimal | Notation::Periodic | Notation::Exponent
        ),
    }
}

/// Стиль показа ответа поля: `form` поля, а при `form: any` — запись автора.
#[must_use]
pub fn expected_style(author: Notation, form: NumericForm) -> NumberStyle {
    match form {
        NumericForm::Fraction => {
            if author == Notation::Mixed {
                NumberStyle::Mixed
            } else {
                NumberStyle::Fraction
            }
        }
        NumericForm::Decimal => {
            if author == Notation::Exponent {
                NumberStyle::Exponent
            } else {
                NumberStyle::Decimal
            }
        }
        NumericForm::Any => match author {
            Notation::Integer | Notation::Decimal | Notation::Periodic => NumberStyle::Decimal,
            Notation::Fraction => NumberStyle::Fraction,
            Notation::Mixed => NumberStyle::Mixed,
            Notation::Exponent => NumberStyle::Exponent,
        },
    }
}

/// Показать число в стиле `style`: запятая — десятичный разделитель, минус `-`, целая
/// часть от 5 цифр — группами по 3 через U+00A0.
#[must_use]
pub fn format_number(value: Rational, style: NumberStyle) -> String {
    match style {
        NumberStyle::Decimal => decimal_text(value),
        NumberStyle::Fraction => fraction_text(value),
        NumberStyle::Mixed => mixed_text(value),
        NumberStyle::Exponent => exponent_text(value),
    }
}

/// Десятичная запись: конечная дробь или периодическая `0,(3)`.
fn decimal_text(value: Rational) -> String {
    if value.den == 1 {
        return integer_text(value.num);
    }
    let Some(absolute) = value.num.checked_abs() else {
        return fraction_text(value);
    };
    let integer = absolute / value.den;

    if is_finite_decimal(value.den) {
        if let Some(fraction) = finite_decimal_digits(absolute % value.den, value.den) {
            return signed_decimal(value.num < 0, integer, &fraction);
        }
        return fraction_text(value);
    }

    let mut remainder = absolute % value.den;
    let mut digits = Vec::new();
    let mut seen: HashMap<i128, usize> = HashMap::new();
    let mut cycle = None;
    while remainder != 0 {
        if let Some(&start) = seen.get(&remainder) {
            cycle = Some(start);
            break;
        }
        if digits.len() >= MAX_NUMBER_CHARS {
            return fraction_text(value);
        }
        seen.insert(remainder, digits.len());
        let Some(scaled) = remainder.checked_mul(10) else {
            return fraction_text(value);
        };
        remainder = scaled % value.den;
        digits.push(u8::try_from(scaled / value.den).unwrap_or(0));
    }

    let mut out = String::new();
    if value.num < 0 {
        out.push('-');
    }
    out.push_str(&integer_text(integer));
    out.push(',');
    if let Some(start) = cycle {
        for &digit in &digits[..start] {
            out.push(char::from(b'0' + digit));
        }
        out.push('(');
        for &digit in &digits[start..] {
            out.push(char::from(b'0' + digit));
        }
        out.push(')');
    } else {
        for &digit in &digits {
            out.push(char::from(b'0' + digit));
        }
    }
    out
}

/// Цифры конечной десятичной дроби: `rem/den`, где `den = 2^a·5^b`.
///
/// Точное умножение `rem·2^(k−a)·5^(k−b)`, `k = max(a, b)`, цифрами в десятичной
/// системе — без переполнения `i128` даже при длинной записи.
fn finite_decimal_digits(remainder: i128, denominator: i128) -> Option<String> {
    if remainder == 0 {
        return Some(String::new());
    }
    let mut twos = 0u32;
    let mut fives = 0u32;
    let mut rest = denominator;
    while rest % 2 == 0 {
        rest /= 2;
        twos += 1;
    }
    while rest % 5 == 0 {
        rest /= 5;
        fives += 1;
    }
    if rest != 1 {
        return None;
    }
    let scale = twos.max(fives);
    let length = usize::try_from(scale).ok()?;

    let mut digits = Vec::new();
    let mut value = remainder;
    while value > 0 {
        digits.push(u8::try_from(value % 10).ok()?);
        value /= 10;
    }
    for _ in 0..(scale - twos) {
        multiply_digits(&mut digits, 2);
    }
    for _ in 0..(scale - fives) {
        multiply_digits(&mut digits, 5);
    }
    while digits.len() < length {
        digits.push(0);
    }
    let mut out = String::with_capacity(digits.len());
    for &digit in digits.iter().rev() {
        out.push(char::from(b'0' + digit));
    }
    Some(out)
}

/// Умножить десятичные цифры (младшая первой) на `2` или `5`.
fn multiply_digits(digits: &mut Vec<u8>, factor: u16) {
    let mut carry = 0;
    for digit in digits.iter_mut() {
        let value = u16::from(*digit) * factor + carry;
        *digit = u8::try_from(value % 10).unwrap_or(0);
        carry = value / 10;
    }
    while carry > 0 {
        digits.push(u8::try_from(carry % 10).unwrap_or(0));
        carry /= 10;
    }
}

/// Знак, целая часть и цифры дробной части через запятую.
fn signed_decimal(negative: bool, integer: i128, fraction: &str) -> String {
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    out.push_str(&integer_text(integer));
    if !fraction.is_empty() {
        out.push(',');
        out.push_str(fraction);
    }
    out
}

/// `p/q`; при `q = 1` — как десятичное целое.
fn fraction_text(value: Rational) -> String {
    if value.den == 1 {
        return integer_text(value.num);
    }
    let numerator = value.num.to_string();
    let mut out = String::new();
    if value.num < 0 {
        out.push('-');
    }
    out.push_str(numerator.strip_prefix('-').unwrap_or(numerator.as_str()));
    out.push('/');
    out.push_str(&value.den.to_string());
    out
}

/// `n p/q` при `|value| > 1` и нецелом значении, иначе как [`fraction_text`].
fn mixed_text(value: Rational) -> String {
    if value.den != 1
        && let Some(absolute) = value.num.checked_abs()
        && absolute > value.den
    {
        let whole = absolute / value.den;
        let remainder = absolute % value.den;
        let mut out = String::new();
        if value.num < 0 {
            out.push('-');
        }
        out.push_str(&whole.to_string());
        out.push(' ');
        out.push_str(&remainder.to_string());
        out.push('/');
        out.push_str(&value.den.to_string());
        return out;
    }
    fraction_text(value)
}

/// `m·10ⁿ` для конечной десятичной дроби; иначе как [`decimal_text`].
fn exponent_text(value: Rational) -> String {
    if value.num == 0 || !is_finite_decimal(value.den) {
        return decimal_text(value);
    }
    let Some(absolute) = value.num.checked_abs() else {
        return decimal_text(value);
    };
    let mut exponent = i32::try_from(decimal_digits(absolute)).unwrap_or(i32::MAX)
        - i32::try_from(decimal_digits(value.den)).unwrap_or(i32::MAX);
    if ratio_less_than_pow10(absolute, value.den, exponent) {
        exponent -= 1;
    }
    if exponent == 0 {
        return decimal_text(value);
    }
    let Some(mantissa) = exponent_mantissa(value, exponent) else {
        return decimal_text(value);
    };
    format!(
        "{}·10{}",
        decimal_text(mantissa),
        superscript_exponent(exponent)
    )
}

/// Мантисса `value / 10^exponent` со знаком; `1 ≤ |mantissa| < 10`.
fn exponent_mantissa(value: Rational, exponent: i32) -> Option<Rational> {
    let absolute = value.num.checked_abs()?;
    let mantissa = if exponent >= 0 {
        let factor = pow10(u32::try_from(exponent).ok()?)?;
        let denominator = value.den.checked_mul(factor)?;
        Rational::new(absolute, denominator)?
    } else {
        let factor = pow10(exponent.unsigned_abs())?;
        let numerator = absolute.checked_mul(factor)?;
        Rational::new(numerator, value.den)?
    };
    if value.num < 0 {
        mantissa.negated()
    } else {
        Some(mantissa)
    }
}

/// `a/b < 10^n` точно; при переполнении ответ очевиден по знаку разрядов.
fn ratio_less_than_pow10(a: i128, b: i128, exponent: i32) -> bool {
    if exponent >= 0 {
        let Ok(exponent) = u32::try_from(exponent) else {
            return true;
        };
        match pow10(exponent).and_then(|factor| b.checked_mul(factor)) {
            Some(limit) => a < limit,
            None => true,
        }
    } else {
        match pow10(exponent.unsigned_abs()).and_then(|factor| a.checked_mul(factor)) {
            Some(limit) => limit < b,
            None => false,
        }
    }
}

/// Конечная десятичная дробь: знаменатель — `2^a·5^b`.
fn is_finite_decimal(mut denominator: i128) -> bool {
    while denominator % 2 == 0 {
        denominator /= 2;
    }
    while denominator % 5 == 0 {
        denominator /= 5;
    }
    denominator == 1
}

/// Количество десятичных цифр неотрицательного числа.
fn decimal_digits(mut value: i128) -> u32 {
    let mut digits = 1;
    while value >= 10 {
        value /= 10;
        digits += 1;
    }
    digits
}

/// Целое с группами по 3 цифры через U+00A0, если цифр не меньше 5.
fn integer_text(value: i128) -> String {
    let text = value.to_string();
    let (sign, digits) = match text.strip_prefix('-') {
        Some(digits) => ("-", digits),
        None => ("", text.as_str()),
    };
    format!("{sign}{}", group_digits(digits))
}

/// Группы по 3 цифры с U+00A0; короче 5 цифр — без групп.
fn group_digits(digits: &str) -> String {
    if digits.len() < 5 {
        return digits.to_owned();
    }
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    let first = digits.len() % 3;
    let mut index = 0;
    if first != 0 {
        out.push_str(&digits[..first]);
        index = first;
    }
    while index < digits.len() {
        if !out.is_empty() {
            out.push('\u{00A0}');
        }
        out.push_str(&digits[index..index + 3]);
        index += 3;
    }
    out
}

/// Показатель степени надстрочными цифрами: `⁻` для отрицательного.
fn superscript_exponent(exponent: i32) -> String {
    let mut out = String::new();
    if exponent < 0 {
        out.push('\u{207B}');
    }
    for digit in exponent.unsigned_abs().to_string().chars() {
        out.push(match digit {
            '0' => '\u{2070}',
            '1' => '\u{00B9}',
            '2' => '\u{00B2}',
            '3' => '\u{00B3}',
            '4' => '\u{2074}',
            '5' => '\u{2075}',
            '6' => '\u{2076}',
            '7' => '\u{2077}',
            '8' => '\u{2078}',
            _ => '\u{2079}',
        });
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    fn rat(num: i128, den: i128) -> Rational {
        Rational::new(num, den).expect("valid rational")
    }

    #[test]
    fn rational_is_normalized_and_rejects_impossible_values() {
        assert_eq!(rat(2, 4), rat(1, 2));
        assert_eq!(rat(-2, -4), rat(1, 2));
        assert_eq!(rat(2, -4), rat(-1, 2));
        assert_eq!(rat(0, 5), Rational::ZERO);
        assert_eq!(Rational::new(1, 0), None);
        assert_eq!(Rational::new(i128::MIN, 1), None);
        assert_eq!(Rational::new(1, i128::MIN), None);
        assert_eq!(rat(-1, 2).to_f64(), -0.5);
    }

    #[test]
    fn parse_number_accepts_the_table() {
        let cases: &[(&str, Option<&str>, i128, i128, Notation)] = &[
            ("2,5", None, 5, 2, Notation::Decimal),
            ("2.5", None, 5, 2, Notation::Decimal),
            (" 2.5 ", None, 5, 2, Notation::Decimal),
            ("−3", None, -3, 1, Notation::Integer),
            ("-3", None, -3, 1, Notation::Integer),
            ("+3", None, 3, 1, Notation::Integer),
            (".5", None, 1, 2, Notation::Decimal),
            (",5", None, 1, 2, Notation::Decimal),
            ("5.", None, 5, 1, Notation::Decimal),
            ("1 000", None, 1000, 1, Notation::Integer),
            ("1\u{00A0}000,5", None, 2001, 2, Notation::Decimal),
            ("12 345 678", None, 12_345_678, 1, Notation::Integer),
            ("1,000", None, 1, 1, Notation::Decimal),
            ("0,(3)", None, 1, 3, Notation::Periodic),
            ("1,2(6)", None, 19, 15, Notation::Periodic),
            ("1/2", None, 1, 2, Notation::Fraction),
            ("-3/4", None, -3, 4, Notation::Fraction),
            ("1 1/2", None, 3, 2, Notation::Mixed),
            ("-1 1/2", None, -3, 2, Notation::Mixed),
            ("10^3", None, 1000, 1, Notation::Exponent),
            ("10³", None, 1000, 1, Notation::Exponent),
            ("1e3", None, 1000, 1, Notation::Exponent),
            ("1E3", None, 1000, 1, Notation::Exponent),
            ("1e−3", None, 1, 1000, Notation::Exponent),
            ("1,5·10^-3", None, 3, 2000, Notation::Exponent),
            ("1,5×10³", None, 1500, 1, Notation::Exponent),
            ("1,5 * 10^-3", None, 3, 2000, Notation::Exponent),
            ("42 000,56", None, 4_200_056, 100, Notation::Decimal),
            ("-0", None, 0, 1, Notation::Integer),
            ("25 Дж", Some("Дж"), 25, 1, Notation::Integer),
            ("25дж", Some("Дж"), 25, 1, Notation::Integer),
            ("25 ДЖ", Some("Дж"), 25, 1, Notation::Integer),
            ("1,5·10^-3 м", Some("м"), 3, 2000, Notation::Exponent),
            ("25", Some(""), 25, 1, Notation::Integer),
        ];
        for &(text, unit, num, den, notation) in cases {
            let parsed = parse_number(text, unit).unwrap();
            assert_eq!(parsed.value, rat(num, den), "{text:?}");
            assert_eq!(parsed.notation, notation, "{text:?}");
        }
    }

    #[test]
    fn parse_number_reports_errors() {
        let too_long = "1".repeat(65);
        let too_many_digits = "9".repeat(41);
        let cases: &[(&str, NumberError)] = &[
            ("1/0", NumberError::ZeroDenominator),
            ("1 1/0", NumberError::ZeroDenominator),
            ("1e39", NumberError::Overflow),
            ("10^-39", NumberError::Overflow),
            (too_many_digits.as_str(), NumberError::Overflow),
            (too_long.as_str(), NumberError::Syntax),
            ("", NumberError::Syntax),
            ("   ", NumberError::Syntax),
            ("1 3/2", NumberError::Syntax),
            ("0 1/2", NumberError::Syntax),
            ("1 0/2", NumberError::Syntax),
            ("1/-2", NumberError::Syntax),
            ("1/2/3", NumberError::Syntax),
            ("1,2,3", NumberError::Syntax),
            ("inf", NumberError::Syntax),
            ("nan", NumberError::Syntax),
            ("--1", NumberError::Syntax),
            ("- 1", NumberError::Syntax),
            ("1 1 /2", NumberError::Syntax),
            ("1 / 2", NumberError::Syntax),
            ("1 0000", NumberError::Syntax),
            ("10 0000 000", NumberError::Syntax),
            ("1 000/3", NumberError::Syntax),
            ("e3", NumberError::Syntax),
            ("1e", NumberError::Syntax),
            ("1,2(6", NumberError::Syntax),
            ("10 0000", NumberError::Syntax),
            ("-", NumberError::Syntax),
            (".", NumberError::Syntax),
            (",", NumberError::Syntax),
            ("2,5,1", NumberError::Syntax),
            ("2.5,1", NumberError::Syntax),
            ("10 00", NumberError::Syntax),
            ("1 0", NumberError::Syntax),
            ("1  000", NumberError::Syntax),
            ("1 2345", NumberError::Syntax),
            ("1\u{2009}000", NumberError::Syntax),
            ("abc", NumberError::Syntax),
            ("NaN", NumberError::Syntax),
        ];
        for &(text, error) in cases {
            assert_eq!(parse_number(text, None), Err(error), "{text:?}");
        }
    }

    #[test]
    fn parse_number_strips_only_a_matching_unit_suffix() {
        assert_eq!(parse_number("25 кг", Some("Дж")), Err(NumberError::Syntax));
        assert_eq!(parse_number("25 Дж", None), Err(NumberError::Syntax));
        assert_eq!(parse_number("25", Some("Дж")).unwrap().value, rat(25, 1));
    }

    #[test]
    fn numbers_match_uses_tolerance() {
        assert!(numbers_match(rat(5, 2), rat(5, 2), Rational::ZERO));
        assert!(numbers_match(rat(25, 1), rat(25, 1), Rational::ZERO));
        assert!(numbers_match(rat(2499, 100), rat(25, 1), rat(1, 100)));
        assert!(!numbers_match(rat(2498, 100), rat(25, 1), rat(1, 100)));
        assert!(numbers_match(rat(1, 3), rat(1, 3), rat(1, 100)));
        assert!(!numbers_match(rat(2, 3), rat(1, 3), rat(1, 100)));
        // Переполнение точной арифметики — запасной путь `f64`.
        assert!(numbers_match(
            rat(i128::MAX, 3),
            rat(i128::MAX - 2, 3),
            rat(1, 1)
        ));
    }

    #[test]
    fn form_and_expected_style_table() {
        let half = parse_number("1/2", None).unwrap();
        let two_quarters = parse_number("2/4", None).unwrap();
        let mixed = parse_number("1 1/2", None).unwrap();
        let integer = parse_number("42", None).unwrap();
        let decimal = parse_number("2,5", None).unwrap();
        let periodic = parse_number("0,(3)", None).unwrap();
        let exponent = parse_number("1e3", None).unwrap();

        assert!(form_matches(&half, NumericForm::Any, false));
        assert!(form_matches(&half, NumericForm::Fraction, true));
        assert!(form_matches(&mixed, NumericForm::Fraction, true));
        assert!(!form_matches(&two_quarters, NumericForm::Fraction, true));
        assert!(form_matches(&two_quarters, NumericForm::Fraction, false));
        assert!(!form_matches(&half, NumericForm::Decimal, false));
        for parsed in [&integer, &decimal, &periodic, &exponent] {
            assert!(form_matches(parsed, NumericForm::Decimal, false));
        }

        assert_eq!(
            expected_style(Notation::Fraction, NumericForm::Any),
            NumberStyle::Fraction
        );
        assert_eq!(
            expected_style(Notation::Mixed, NumericForm::Any),
            NumberStyle::Mixed
        );
        assert_eq!(
            expected_style(Notation::Integer, NumericForm::Any),
            NumberStyle::Decimal
        );
        assert_eq!(
            expected_style(Notation::Exponent, NumericForm::Decimal),
            NumberStyle::Exponent
        );
        assert_eq!(
            expected_style(Notation::Fraction, NumericForm::Decimal),
            NumberStyle::Decimal
        );
        assert_eq!(
            expected_style(Notation::Mixed, NumericForm::Fraction),
            NumberStyle::Mixed
        );
        assert_eq!(
            expected_style(Notation::Fraction, NumericForm::Fraction),
            NumberStyle::Fraction
        );
    }

    #[test]
    fn format_number_table() {
        assert_eq!(format_number(rat(1, 8), NumberStyle::Decimal), "0,125");
        assert_eq!(format_number(rat(19, 15), NumberStyle::Decimal), "1,2(6)");
        assert_eq!(format_number(rat(-5, 2), NumberStyle::Decimal), "-2,5");
        assert_eq!(format_number(rat(1, 40), NumberStyle::Decimal), "0,025");
        assert_eq!(format_number(rat(3, 20), NumberStyle::Decimal), "0,15");
        assert_eq!(
            format_number(rat(1, 1024), NumberStyle::Decimal),
            "0,0009765625"
        );
        assert_eq!(format_number(rat(1, 7), NumberStyle::Decimal), "0,(142857)");
        assert_eq!(
            format_number(rat(10_000_000, 1), NumberStyle::Decimal),
            "10\u{00A0}000\u{00A0}000"
        );
        assert_eq!(format_number(rat(4000, 1), NumberStyle::Decimal), "4000");
        assert_eq!(
            format_number(rat(10_000, 1), NumberStyle::Decimal),
            "10\u{00A0}000"
        );
        assert_eq!(
            format_number(rat(-100_000, 1), NumberStyle::Decimal),
            "-100\u{00A0}000"
        );

        assert_eq!(format_number(rat(3, 2), NumberStyle::Fraction), "3/2");
        assert_eq!(format_number(rat(2, 1), NumberStyle::Fraction), "2");

        assert_eq!(format_number(rat(7, 3), NumberStyle::Mixed), "2 1/3");
        assert_eq!(format_number(rat(1, 2), NumberStyle::Mixed), "1/2");
        assert_eq!(format_number(rat(4, 2), NumberStyle::Mixed), "2");
        assert_eq!(format_number(rat(-3, 2), NumberStyle::Mixed), "-1 1/2");
        assert_eq!(format_number(rat(0, 1), NumberStyle::Exponent), "0");
        assert_eq!(format_number(rat(1, 1000), NumberStyle::Exponent), "1·10⁻³");
        assert_eq!(
            format_number(rat(1500, 1), NumberStyle::Exponent),
            "1,5·10³"
        );
        let large = parse_number("6022·10^20", None).unwrap().value;
        assert_eq!(format_number(large, NumberStyle::Exponent), "6,022·10²³");
    }

    #[test]
    fn format_and_parse_roundtrip() {
        let values = [
            rat(0, 1),
            rat(1, 1),
            rat(-1, 1),
            rat(1, 2),
            rat(-3, 2),
            rat(7, 3),
            rat(19, 15),
            rat(1, 7),
            rat(-1, 7),
            rat(1, 8),
            rat(5, 2),
            rat(10_000_000, 1),
            rat(-100_000, 1),
            rat(1, 1000),
            rat(1500, 1),
            parse_number("6022·10^20", None).unwrap().value,
        ];
        let styles = [
            NumberStyle::Decimal,
            NumberStyle::Fraction,
            NumberStyle::Mixed,
            NumberStyle::Exponent,
        ];
        for value in values {
            for style in styles {
                let text = format_number(value, style);
                let parsed = parse_number(&text, None)
                    .unwrap_or_else(|error| panic!("{value:?} {style:?} {text:?}: {error}"));
                assert_eq!(parsed.value, value, "{style:?} {text:?}");
            }
        }
    }

    #[test]
    fn periodic_formula_matches_specification() {
        assert_eq!(parse_number("1,2(6)", None).unwrap().value, rat(19, 15));
        assert_eq!(parse_number("0,(3)", None).unwrap().value, rat(1, 3));
        assert_eq!(parse_number("1,(3)", None).unwrap().value, rat(4, 3));
        assert_eq!(parse_number("0,0(3)", None).unwrap().value, rat(1, 30));
    }
}
