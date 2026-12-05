//! Проверка ответов и вид упражнения для фронтенда (ADR-14, ADR-25 п. 2, ADR-33).
//!
//! - [`check_answer`] — `QuizItem` + `Answer` → `AnswerResult`;
//! - [`view`] — `QuizItem` → `QuizItemView` без ответов, плитки и колонки перемешаны по seed;
//! - [`normalize`] — нормализация текста `type_answer`;
//! - [`parse_number`], [`numbers_match`], [`format_number`] — числа `numeric`.

mod normalize;
mod numeric;
mod view;

pub use normalize::normalize;
pub use numeric::{format_number, numbers_match, parse_number};
pub use view::view;

use crate::model::{Answer, AnswerResult, QuizItem, QuizType};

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
#[allow(clippy::todo)] // реализация — T-401.2
pub fn check_answer(item: &QuizItem, answer: &Answer) -> Result<AnswerResult, QuizError> {
    let _ = (item, answer);
    todo!()
}
