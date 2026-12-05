//! `QuizItem` → `QuizItemView` (ADR-25 п. 2, ADR-33 п. 2).

use crate::model::{QuizItem, QuizItemView};

/// Вид упражнения для фронтенда без ответов, `targets`, `explain` и id озвучки.
///
/// Плитки `assemble` и колонки `match_pairs` перемешаны генератором
/// `SeededRng::for_key(seed, item.id())`; порядок не совпадает с ответом, если это возможно
/// (ADR-33 п. 2). Варианты `single_choice`/`multi_choice`/`listen_choose` — в порядке
/// упражнения. `template` = `None` (его ставит `cards::card_view`).
#[must_use]
#[allow(clippy::todo)] // реализация — T-401.2
pub fn view(item: &QuizItem, seed: u64) -> QuizItemView {
    let _ = (item, seed);
    todo!()
}
