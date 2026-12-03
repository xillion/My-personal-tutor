//! Проверки отдельных значений YAML без контекста курса: упражнение, экзамен, правка
//! таймкода. Позицию (элемент списка) назначает вызывающий ([`super::course`]).

use super::CourseDiagnosticKind;
use crate::model::{ExamSpec, QuizItem, TimingOverride};

/// Внутренняя согласованность упражнения (без ссылок на словарь): диапазоны ответов,
/// повторы, пустые ответы, конечность и знак чисел `numeric`. Порядок — порядок полей.
#[allow(clippy::todo)] // T-103.2
pub(crate) fn check_quiz_item(item: &QuizItem) -> Vec<CourseDiagnosticKind> {
    let _ = item;
    todo!("T-103.2")
}

/// Числа экзамена: `pass_ratio` (конечно, в `[0, 1]`), `time_limit_min > 0`. Пулы (`from`,
/// `pick`) проверяет [`super::course`]: нужны уроки курса.
#[allow(clippy::todo)] // T-103.2
pub(crate) fn check_exam_values(spec: &ExamSpec) -> Vec<CourseDiagnosticKind> {
    let _ = spec;
    todo!("T-103.2")
}

/// Правка таймкода: `start`, `end` конечны, `0 <= start <= end`.
#[allow(clippy::todo)] // T-103.2
pub(crate) fn check_timing(o: &TimingOverride) -> Option<CourseDiagnosticKind> {
    let _ = o;
    todo!("T-103.2")
}
