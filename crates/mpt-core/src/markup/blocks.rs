//! Markdown → блоки и инлайны модели (вне `reading`): подмножество CommonMark/GFM формата v1,
//! спаны `[…]{…}`, блочные формулы, контейнеры `theory`/`callout`/`practice` (ADR-27 п. 2–5).

use std::ops::Range;

use super::Cx;
use super::attrs::Attr;
use super::inline::RawInline;
use super::source::ContainerKind;
use crate::model::Block;

/// Расширения `pulldown-cmark` формата v1: GFM-таблицы, `~~зачёркнутый~~`, `$…$`/`$$…$$`.
/// Остальные (сноски, списки задач, атрибуты заголовков, умная пунктуация, metadata-блоки)
/// выключены: `[ ]`, `[^1]` и прочее остаются текстом.
pub(crate) const MARKDOWN_OPTIONS: pulldown_cmark::Options = pulldown_cmark::Options::ENABLE_TABLES
    .union(pulldown_cmark::Options::ENABLE_STRIKETHROUGH)
    .union(pulldown_cmark::Options::ENABLE_MATH);

/// Разбирает Markdown из `cx.source[range]` в блоки. Ошибки — в `cx.diags`, картинки — в
/// `cx.media`; при ошибке конструкция пропускается, разбор продолжается.
#[allow(clippy::todo)] // T-102.4
pub(crate) fn parse_markdown(cx: &mut Cx<'_>, range: Range<usize>) -> Vec<Block> {
    let _ = (cx, range);
    todo!("T-102.4")
}

/// Разбирает тело `reading`: только абзацы, каждый — дерево [`RawInline`]. Иные блоки —
/// `ReadingContent` (и пропускаются); ссылки и картинки внутри абзаца — тоже `ReadingContent`.
#[allow(clippy::todo)] // T-102.4
pub(crate) fn parse_paragraphs(cx: &mut Cx<'_>, range: Range<usize>) -> Vec<Vec<RawInline>> {
    let _ = (cx, range);
    todo!("T-102.4")
}

/// Превращает контейнер в блок: проверяет атрибуты, разбирает тело. `reading` передаётся в
/// [`super::reading::build_reading`]. `None` — блок не построен (ошибка уже в `cx.diags`).
#[allow(clippy::todo)] // T-102.4
pub(crate) fn lower_container(
    cx: &mut Cx<'_>,
    kind: ContainerKind,
    attrs: &[Attr],
    body: Range<usize>,
    offset: usize,
) -> Option<Block> {
    let _ = (cx, kind, attrs, body, offset);
    todo!("T-102.4")
}
