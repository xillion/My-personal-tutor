//! Проверка курса целиком: загрузка YAML из снимка, уроки через `parse_lesson`, уникальность
//! id, ссылки, переводы, медиа, экзамены, правки таймкодов, неиспользуемые элементы (ADR-28).

use super::{CourseDiagnostic, CourseSources};

/// Все диагностики курса в произвольном порядке (сортирует [`super::check_course`]).
#[allow(clippy::todo)] // T-103.3
pub(crate) fn check(sources: &CourseSources) -> Vec<CourseDiagnostic> {
    let _ = sources;
    todo!("T-103.3")
}
