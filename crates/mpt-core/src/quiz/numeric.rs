//! Числа `numeric` (ADR-33 п. 3): точный разбор ввода ребёнка и ответа автора в
//! рациональное число, сравнение с допуском, проверка требуемой записи, показ ответа.
//!
//! Грамматика, нормализация и таблица примеров — спецификация T-401.4. Арифметика точная:
//! `i128` с проверкой переполнения; переполнение — не число ([`NumberError::Overflow`]).

use crate::model::NumericForm;

/// Наибольшая длина записи числа в символах (после отрезания единицы); длиннее — не число.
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
    #[allow(clippy::todo)] // реализация — T-401.4
    pub fn new(num: i128, den: i128) -> Option<Self> {
        let _ = (num, den);
        todo!()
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
    #[allow(clippy::todo)] // реализация — T-401.4
    pub fn to_f64(self) -> f64 {
        todo!()
    }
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
#[allow(clippy::todo)] // реализация — T-401.4
pub fn parse_number(text: &str, unit: Option<&str>) -> Result<ParsedNumber, NumberError> {
    let _ = (text, unit);
    todo!()
}

/// `|value − expected| ≤ tolerance` точно; при переполнении `i128` — в `f64` с поправкой
/// `1e-12·max(1, |expected|)`.
#[must_use]
#[allow(clippy::todo)] // реализация — T-401.4
pub fn numbers_match(value: Rational, expected: Rational, tolerance: Rational) -> bool {
    let _ = (value, expected, tolerance);
    todo!()
}

/// Запись ребёнка подходит под `form` (и `reduced`) поля.
#[must_use]
#[allow(clippy::todo)] // реализация — T-401.4
pub fn form_matches(parsed: &ParsedNumber, form: NumericForm, reduced: bool) -> bool {
    let _ = (parsed, form, reduced);
    todo!()
}

/// Стиль показа ответа поля: `form` поля, а при `form: any` — запись автора.
#[must_use]
#[allow(clippy::todo)] // реализация — T-401.4
pub fn expected_style(author: Notation, form: NumericForm) -> NumberStyle {
    let _ = (author, form);
    todo!()
}

/// Показать число в стиле `style`: запятая — десятичный разделитель, минус `-`, целая
/// часть от 5 цифр — группами по 3 через U+00A0.
#[must_use]
#[allow(clippy::todo)] // реализация — T-401.4
pub fn format_number(value: Rational, style: NumberStyle) -> String {
    let _ = (value, style);
    todo!()
}
