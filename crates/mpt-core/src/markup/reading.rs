//! Блок `reading`: токенизация, предложения, `tid`, поиск слов в словаре (ADR-05, ADR-27 п. 6–7).

use super::Cx;
use super::attrs::Attr;
use super::inline::RawInline;
use crate::model::Block;

/// Строит `Block::Reading` из атрибутов контейнера и абзацев тела.
///
/// Атрибуты: `audio` (путь → `cx.media`, `AudioRef { src: путь, duration: 0.0 }`), `lang`
/// (по умолчанию `cx.ctx.content_lang`), `shadowing=true|false`. Предложения нумеруются от
/// `cx.next_sentence` (сквозной счётчик урока). `None` — блок не построен (ошибка в `cx.diags`).
#[allow(clippy::todo)] // T-102.5
pub(crate) fn build_reading(
    cx: &mut Cx<'_>,
    attrs: &[Attr],
    paragraphs: Vec<Vec<RawInline>>,
    offset: usize,
) -> Option<Block> {
    let _ = (cx, attrs, paragraphs, offset);
    todo!("T-102.5")
}
