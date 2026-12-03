//! Markdown → блоки и инлайны модели (вне `reading`): подмножество CommonMark/GFM формата v1,
//! спаны `[…]{…}`, блочные формулы, контейнеры `theory`/`callout`/`practice` (ADR-27 п. 2–5).

use std::collections::HashSet;
use std::ops::Range;

use pulldown_cmark::{Alignment, CowStr, Event, Parser, Tag, TagEnd};

use super::attrs::{Attr, parse_attrs};
use super::diag::DiagnosticKind;
use super::inline::{RawInline, SpanAttrs};
use super::source::ContainerKind;
use super::{Cx, MAX_NESTING, MediaKind, MediaUse, reading};
use crate::model::{
    Block, CalloutTone, ColumnAlign, EntryKind, EntryRef, Highlight, Inline, TextStyle,
};

/// Расширения `pulldown-cmark` формата v1: GFM-таблицы, `~~зачёркнутый~~`, `$…$`/`$$…$$`.
/// Остальные (сноски, списки задач, атрибуты заголовков, умная пунктуация, metadata-блоки)
/// выключены: `[ ]`, `[^1]` и прочее остаются текстом.
pub(crate) const MARKDOWN_OPTIONS: pulldown_cmark::Options = pulldown_cmark::Options::ENABLE_TABLES
    .union(pulldown_cmark::Options::ENABLE_STRIKETHROUGH)
    .union(pulldown_cmark::Options::ENABLE_MATH);

/// Режим прохода: обычный Markdown или тело `reading` (только абзацы).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Markdown,
    Paragraphs,
}

/// Лист плоского списка инлайнов до span-прохода.
enum Seg {
    /// Текст с полным диапазоном в исходнике (для проверки сущностей и экранирования).
    Text { text: String, range: Range<usize> },
    /// Готовый инлайн без дочернего текста, нуждающегося в span-проходе.
    Node(RawInline),
}

/// Разбирает Markdown из `cx.source[range]` в блоки. Ошибки — в `cx.diags`, картинки — в
/// `cx.media`; при ошибке конструкция пропускается, разбор продолжается.
pub(crate) fn parse_markdown(cx: &mut Cx<'_>, range: Range<usize>) -> Vec<Block> {
    let events = collect_events(cx, &range);
    Walker {
        cx,
        mode: Mode::Markdown,
        events,
        pos: 0,
    }
    .top_blocks()
}

/// Разбирает тело `reading`: только абзацы, каждый — дерево [`RawInline`]. Иные блоки —
/// `ReadingContent` (и пропускаются); ссылки и картинки внутри абзаца — тоже `ReadingContent`.
pub(crate) fn parse_paragraphs(cx: &mut Cx<'_>, range: Range<usize>) -> Vec<Vec<RawInline>> {
    let events = collect_events(cx, &range);
    Walker {
        cx,
        mode: Mode::Paragraphs,
        events,
        pos: 0,
    }
    .paragraphs()
}

/// Превращает контейнер в блок: проверяет атрибуты, разбирает тело. `reading` передаётся в
/// [`super::reading::build_reading`]. `None` — блок не построен (ошибка уже в `cx.diags`).
pub(crate) fn lower_container(
    cx: &mut Cx<'_>,
    kind: ContainerKind,
    attrs: &[Attr],
    body: Range<usize>,
    offset: usize,
) -> Option<Block> {
    match kind {
        ContainerKind::Theory => {
            let mut bad = false;
            for attr in attrs {
                cx.diags.push(cx.idx.diag(
                    attr.offset,
                    DiagnosticKind::UnknownAttribute {
                        key: attr.key.clone(),
                    },
                ));
                bad = true;
            }
            let blocks = parse_markdown(cx, body);
            if blocks.is_empty() {
                cx.diags.push(cx.idx.diag(
                    offset,
                    DiagnosticKind::EmptyContainer {
                        kind: "theory".into(),
                    },
                ));
                return None;
            }
            if bad {
                return None;
            }
            Some(Block::Theory { blocks })
        }
        ContainerKind::Callout => {
            let mut tone = CalloutTone::Info;
            let mut bad = false;
            for attr in attrs {
                match attr.key.as_str() {
                    "tone" => match attr.value.as_str() {
                        "info" => tone = CalloutTone::Info,
                        "tip" => tone = CalloutTone::Tip,
                        "warn" => tone = CalloutTone::Warn,
                        _ => {
                            cx.diags.push(cx.idx.diag(
                                attr.offset,
                                DiagnosticKind::InvalidAttributeValue {
                                    key: "tone".into(),
                                    value: attr.value.clone(),
                                },
                            ));
                            bad = true;
                        }
                    },
                    _ => {
                        cx.diags.push(cx.idx.diag(
                            attr.offset,
                            DiagnosticKind::UnknownAttribute {
                                key: attr.key.clone(),
                            },
                        ));
                        bad = true;
                    }
                }
            }
            let blocks = parse_markdown(cx, body);
            if blocks.is_empty() {
                cx.diags.push(cx.idx.diag(
                    offset,
                    DiagnosticKind::EmptyContainer {
                        kind: "callout".into(),
                    },
                ));
                return None;
            }
            if bad {
                return None;
            }
            Some(Block::Callout { tone, blocks })
        }
        ContainerKind::Practice => {
            let mut bad = false;
            let mut items: Vec<String> = Vec::new();
            let mut has_items = false;
            let mut seen: HashSet<String> = HashSet::new();
            for attr in attrs {
                match attr.key.as_str() {
                    "quiz" => {
                        if attr.value != "quiz.yaml" {
                            cx.diags.push(cx.idx.diag(
                                attr.offset,
                                DiagnosticKind::InvalidAttributeValue {
                                    key: "quiz".into(),
                                    value: attr.value.clone(),
                                },
                            ));
                            bad = true;
                        }
                    }
                    "items" => {
                        has_items = true;
                        for part in attr.value.split(',') {
                            let part = part.trim();
                            if part.is_empty() || !seen.insert(part.to_string()) {
                                cx.diags.push(cx.idx.diag(
                                    attr.offset,
                                    DiagnosticKind::InvalidAttributeValue {
                                        key: "items".into(),
                                        value: attr.value.clone(),
                                    },
                                ));
                                bad = true;
                                continue;
                            }
                            if !cx.ctx.quiz.iter().any(|q| q.id() == part) {
                                cx.diags.push(cx.idx.diag(
                                    attr.offset,
                                    DiagnosticKind::UnknownQuizItem {
                                        id: part.to_string(),
                                    },
                                ));
                                bad = true;
                            } else {
                                items.push(part.to_string());
                            }
                        }
                    }
                    _ => {
                        cx.diags.push(cx.idx.diag(
                            attr.offset,
                            DiagnosticKind::UnknownAttribute {
                                key: attr.key.clone(),
                            },
                        ));
                        bad = true;
                    }
                }
            }
            if !cx.source.get(body.clone()).unwrap_or("").trim().is_empty() {
                cx.diags.push(cx.idx.diag(
                    offset,
                    DiagnosticKind::ContainerBodyNotAllowed {
                        kind: "practice".into(),
                    },
                ));
                bad = true;
            }
            if bad {
                return None;
            }
            if !has_items {
                items = cx.ctx.quiz.iter().map(|q| q.id().to_string()).collect();
            }
            if items.is_empty() {
                cx.diags
                    .push(cx.idx.diag(offset, DiagnosticKind::EmptyPractice));
                return None;
            }
            Some(Block::Practice { items })
        }
        ContainerKind::Reading => {
            let paragraphs = parse_paragraphs(cx, body);
            reading::build_reading(cx, attrs, paragraphs, offset)
        }
    }
}

/// Собирает события `pulldown-cmark` для `cx.source[range]` с абсолютными смещениями.
fn collect_events<'a>(cx: &Cx<'a>, range: &Range<usize>) -> Vec<(Event<'a>, Range<usize>)> {
    let text = cx.source.get(range.clone()).unwrap_or("");
    Parser::new_ext(text, MARKDOWN_OPTIONS)
        .into_offset_iter()
        .map(|(event, r)| (event, range.start + r.start..range.start + r.end))
        .collect()
}

/// Состояние одного прохода по списку событий.
struct Walker<'a, 'c> {
    cx: &'c mut Cx<'a>,
    mode: Mode,
    events: Vec<(Event<'a>, Range<usize>)>,
    pos: usize,
}

impl<'a, 'c> Walker<'a, 'c> {
    // ---- блоки верхнего уровня ----

    fn top_blocks(&mut self) -> Vec<Block> {
        let mut out = Vec::new();
        while let Some((event, range)) = self.events.get(self.pos).cloned() {
            match event {
                Event::End(_) => self.pos += 1,
                Event::Rule => {
                    self.pos += 1;
                    self.report(
                        range.start,
                        DiagnosticKind::Unsupported {
                            what: "thematic break",
                        },
                    );
                }
                Event::Html(_) | Event::InlineHtml(_) => {
                    self.pos += 1;
                    self.report(range.start, DiagnosticKind::Unsupported { what: "html" });
                }
                Event::Start(tag) => {
                    self.pos += 1;
                    if let Some(block) = self.block_start(0, &tag, range) {
                        out.push(block);
                    }
                }
                _ => self.pos += 1,
            }
        }
        out
    }

    fn paragraphs(&mut self) -> Vec<Vec<RawInline>> {
        let mut out = Vec::new();
        while let Some((event, range)) = self.events.get(self.pos).cloned() {
            match event {
                Event::End(_) => self.pos += 1,
                Event::Rule => {
                    self.pos += 1;
                    self.report(
                        range.start,
                        DiagnosticKind::Unsupported {
                            what: "thematic break",
                        },
                    );
                }
                Event::Html(_) | Event::InlineHtml(_) => {
                    self.pos += 1;
                    self.report(range.start, DiagnosticKind::Unsupported { what: "html" });
                }
                Event::Start(tag) => {
                    self.pos += 1;
                    match tag {
                        Tag::Paragraph => {
                            if let Some(p) = self.paragraph_raw(range) {
                                out.push(p);
                            }
                        }
                        Tag::Heading { level, .. } => {
                            self.report(
                                range.start,
                                DiagnosticKind::ReadingContent { what: "headings" },
                            );
                            self.skip_to(TagEnd::Heading(level), range.start);
                        }
                        Tag::List(start) => {
                            self.report(
                                range.start,
                                DiagnosticKind::ReadingContent { what: "lists" },
                            );
                            self.skip_to(TagEnd::List(start.is_some()), range.start);
                        }
                        Tag::Table(_) => {
                            self.report(
                                range.start,
                                DiagnosticKind::ReadingContent { what: "tables" },
                            );
                            self.skip_to(TagEnd::Table, range.start);
                        }
                        _ => self.unsupported_block(&tag, range),
                    }
                }
                _ => self.pos += 1,
            }
        }
        out
    }

    /// Ошибка `Unsupported` для блочного тега и пропуск его содержимого.
    fn unsupported_block(&mut self, tag: &Tag<'_>, range: Range<usize>) {
        match tag {
            Tag::BlockQuote(kind) => {
                self.report(
                    range.start,
                    DiagnosticKind::Unsupported { what: "blockquote" },
                );
                self.skip_to(TagEnd::BlockQuote(*kind), range.start);
            }
            Tag::CodeBlock(_) => {
                self.report(
                    range.start,
                    DiagnosticKind::Unsupported { what: "code block" },
                );
                self.skip_to(TagEnd::CodeBlock, range.start);
            }
            Tag::HtmlBlock => {
                self.report(range.start, DiagnosticKind::Unsupported { what: "html" });
                self.skip_to(TagEnd::HtmlBlock, range.start);
            }
            Tag::FootnoteDefinition(_) => {
                self.report(
                    range.start,
                    DiagnosticKind::Unsupported { what: "footnote" },
                );
                self.skip_to(TagEnd::FootnoteDefinition, range.start);
            }
            Tag::DefinitionList => {
                self.report(
                    range.start,
                    DiagnosticKind::Unsupported {
                        what: "definition list",
                    },
                );
                self.skip_to(TagEnd::DefinitionList, range.start);
            }
            Tag::DefinitionListTitle => {
                self.report(
                    range.start,
                    DiagnosticKind::Unsupported {
                        what: "definition list",
                    },
                );
                self.skip_to(TagEnd::DefinitionListTitle, range.start);
            }
            Tag::DefinitionListDefinition => {
                self.report(
                    range.start,
                    DiagnosticKind::Unsupported {
                        what: "definition list",
                    },
                );
                self.skip_to(TagEnd::DefinitionListDefinition, range.start);
            }
            Tag::MetadataBlock(kind) => {
                self.report(
                    range.start,
                    DiagnosticKind::Unsupported { what: "metadata" },
                );
                self.skip_to(TagEnd::MetadataBlock(*kind), range.start);
            }
            Tag::Superscript => {
                self.report(
                    range.start,
                    DiagnosticKind::Unsupported {
                        what: "superscript",
                    },
                );
                self.skip_to(TagEnd::Superscript, range.start);
            }
            Tag::Subscript => {
                self.report(
                    range.start,
                    DiagnosticKind::Unsupported { what: "subscript" },
                );
                self.skip_to(TagEnd::Subscript, range.start);
            }
            _ => self.skip_to(tag.to_end(), range.start),
        }
    }

    /// Обрабатывает блочный Start (позиция уже после `Start`).
    fn block_start(&mut self, depth: usize, tag: &Tag<'_>, range: Range<usize>) -> Option<Block> {
        match tag {
            Tag::Paragraph => self.paragraph_block(depth, range),
            Tag::Heading { level, .. } => {
                let end = TagEnd::Heading(*level);
                let segs = self.inline_segs(depth, end);
                self.expect_end(end);
                let raw = self.span_pass(segs);
                Some(Block::Heading {
                    level: *level as u8,
                    inlines: lower_inlines(&raw),
                })
            }
            Tag::List(start) => self.list_block(depth, start.is_some(), range),
            Tag::Table(align) => self.table_block(depth, align),
            _ => {
                self.unsupported_block(tag, range);
                None
            }
        }
    }

    fn paragraph_block(&mut self, depth: usize, range: Range<usize>) -> Option<Block> {
        if matches!(self.events.get(self.pos), Some((Event::DisplayMath(_), _))) {
            return self.math_block(range.start);
        }
        let segs = self.inline_segs(depth, TagEnd::Paragraph);
        self.expect_end(TagEnd::Paragraph);
        self.paragraph_from_segs(segs)
    }

    fn paragraph_raw(&mut self, range: Range<usize>) -> Option<Vec<RawInline>> {
        if matches!(self.events.get(self.pos), Some((Event::DisplayMath(_), _))) {
            self.report(
                range.start,
                DiagnosticKind::ReadingContent {
                    what: "display math",
                },
            );
            self.skip_to(TagEnd::Paragraph, range.start);
            return None;
        }
        let segs = self.inline_segs(0, TagEnd::Paragraph);
        self.expect_end(TagEnd::Paragraph);
        let raw = self.span_pass(segs);
        if raw.iter().all(whitespace_only) {
            return None;
        }
        Some(raw)
    }

    /// Общий для абзаца и «плотного» пункта списка: span-проход, картинка-блок, понижение.
    fn paragraph_from_segs(&mut self, segs: Vec<Seg>) -> Option<Block> {
        let raw = self.span_pass(segs);
        if let Some((src, alt)) = image_only(&raw) {
            return Some(Block::Image { src, alt });
        }
        let inlines = lower_inlines(&raw);
        if inlines.is_empty() {
            None
        } else {
            Some(Block::Paragraph { inlines })
        }
    }

    fn list_block(&mut self, depth: usize, ordered: bool, range: Range<usize>) -> Option<Block> {
        if depth >= MAX_NESTING {
            self.report(range.start, DiagnosticKind::TooDeep { max: MAX_NESTING });
            self.skip_to(TagEnd::List(ordered), range.start);
            return None;
        }
        let mut items = Vec::new();
        while let Some((event, _)) = self.events.get(self.pos).cloned() {
            match event {
                Event::Start(Tag::Item) => {
                    self.pos += 1;
                    items.push(self.item_blocks(depth + 1));
                }
                Event::End(TagEnd::List(_)) => {
                    self.pos += 1;
                    break;
                }
                _ => self.pos += 1,
            }
        }
        Some(Block::List { ordered, items })
    }

    fn item_blocks(&mut self, depth: usize) -> Vec<Block> {
        let mut out = Vec::new();
        while let Some((event, range)) = self.events.get(self.pos).cloned() {
            match event {
                Event::End(TagEnd::Item) => {
                    self.pos += 1;
                    break;
                }
                Event::End(_) => self.pos += 1,
                Event::Rule => {
                    self.pos += 1;
                    self.report(
                        range.start,
                        DiagnosticKind::Unsupported {
                            what: "thematic break",
                        },
                    );
                }
                Event::Html(_) | Event::InlineHtml(_) => {
                    self.pos += 1;
                    self.report(range.start, DiagnosticKind::Unsupported { what: "html" });
                }
                Event::Start(tag) => {
                    if is_inline_start(&tag) {
                        if let Some(b) = self.tight_paragraph(depth) {
                            out.push(b);
                        }
                    } else {
                        self.pos += 1;
                        if let Some(b) = self.block_start(depth, &tag, range) {
                            out.push(b);
                        }
                    }
                }
                _ => {
                    if let Some(b) = self.tight_paragraph(depth) {
                        out.push(b);
                    }
                }
            }
        }
        out
    }

    /// Плотный пункт списка: инлайны напрямую в `Item` становятся абзацем. Содержимое
    /// заканчивается на `End(Item)` или на следующем блочном Start (например, вложенный список).
    fn tight_paragraph(&mut self, depth: usize) -> Option<Block> {
        let segs = self.inline_segs_until_block(depth, TagEnd::Item);
        self.paragraph_from_segs(segs)
    }

    fn table_block(&mut self, depth: usize, align: &[Alignment]) -> Option<Block> {
        let mut head: Vec<Vec<Inline>> = Vec::new();
        let mut rows: Vec<Vec<Vec<Inline>>> = Vec::new();
        // Заголовок GFM: ячейки лежат прямо в `TableHead` (без `TableRow`); строки тела — в
        // `TableRow`.
        let mut in_head = false;
        let mut row: Vec<Vec<Inline>> = Vec::new();
        while let Some((event, _)) = self.events.get(self.pos).cloned() {
            match event {
                Event::Start(Tag::TableHead) => {
                    self.pos += 1;
                    in_head = true;
                }
                Event::End(TagEnd::TableHead) => {
                    self.pos += 1;
                    in_head = false;
                }
                Event::Start(Tag::TableRow) => {
                    self.pos += 1;
                    row = Vec::new();
                }
                Event::End(TagEnd::TableRow) => {
                    self.pos += 1;
                    rows.push(std::mem::take(&mut row));
                }
                Event::Start(Tag::TableCell) => {
                    self.pos += 1;
                    let segs = self.inline_segs(depth, TagEnd::TableCell);
                    self.expect_end(TagEnd::TableCell);
                    let raw = self.span_pass(segs);
                    let cell = lower_inlines(&raw);
                    if in_head {
                        head.push(cell);
                    } else {
                        row.push(cell);
                    }
                }
                Event::End(TagEnd::Table) => {
                    self.pos += 1;
                    break;
                }
                _ => self.pos += 1,
            }
        }
        let align = if align.iter().all(|a| *a == Alignment::None) {
            Vec::new()
        } else {
            align.iter().map(map_align).collect()
        };
        Some(Block::Table { align, head, rows })
    }

    // ---- инлайны ----

    /// Плоский список сегментов до `End(end)` (сам `End` не потребляется).
    fn inline_segs(&mut self, depth: usize, end: TagEnd) -> Vec<Seg> {
        self.inline_segs_impl(depth, end, false)
    }

    /// Как [`Self::inline_segs`], но останавливается и на блочном `Start` (не потребляя его) —
    /// для плотного пункта списка, где за инлайнами может идти вложенный блок.
    fn inline_segs_until_block(&mut self, depth: usize, end: TagEnd) -> Vec<Seg> {
        self.inline_segs_impl(depth, end, true)
    }

    fn inline_segs_impl(&mut self, depth: usize, end: TagEnd, stop_at_block: bool) -> Vec<Seg> {
        let mut out = Vec::new();
        while let Some((event, range)) = self.events.get(self.pos).cloned() {
            if let Event::End(e) = &event {
                if *e == end {
                    break;
                }
                self.pos += 1;
                continue;
            }
            match event {
                Event::Text(t) => {
                    self.pos += 1;
                    out.push(Seg::Text {
                        text: t.into_string(),
                        range,
                    });
                }
                Event::Code(t) => {
                    self.pos += 1;
                    out.push(Seg::Node(RawInline::Code {
                        text: t.into_string(),
                        offset: range.start,
                    }));
                }
                Event::InlineMath(l) => {
                    self.pos += 1;
                    self.check_html_data(&l, range.start);
                    out.push(Seg::Node(RawInline::Math {
                        latex: l.into_string(),
                        offset: range.start,
                    }));
                }
                Event::DisplayMath(_) => {
                    self.pos += 1;
                    match self.mode {
                        Mode::Markdown => {
                            self.report(range.start, DiagnosticKind::DisplayMathInline);
                        }
                        Mode::Paragraphs => {
                            self.report(
                                range.start,
                                DiagnosticKind::ReadingContent {
                                    what: "display math",
                                },
                            );
                        }
                    }
                }
                Event::SoftBreak => {
                    self.pos += 1;
                    out.push(Seg::Node(RawInline::SoftBreak));
                }
                Event::HardBreak => {
                    self.pos += 1;
                    out.push(Seg::Node(RawInline::HardBreak));
                }
                Event::Html(_) | Event::InlineHtml(_) => {
                    self.pos += 1;
                    self.report(range.start, DiagnosticKind::Unsupported { what: "html" });
                }
                Event::FootnoteReference(_) => {
                    self.pos += 1;
                    self.report(
                        range.start,
                        DiagnosticKind::Unsupported { what: "footnote" },
                    );
                }
                Event::TaskListMarker(_) => {
                    self.pos += 1;
                    self.report(
                        range.start,
                        DiagnosticKind::Unsupported { what: "task list" },
                    );
                }
                Event::Start(tag) => {
                    if stop_at_block && !is_inline_start(&tag) {
                        break;
                    }
                    self.pos += 1;
                    if let Some(node) = self.inline_node_from_start(depth, &tag, range) {
                        out.push(Seg::Node(node));
                    }
                }
                _ => self.pos += 1,
            }
        }
        out
    }

    fn inline_node_from_start(
        &mut self,
        depth: usize,
        tag: &Tag<'_>,
        range: Range<usize>,
    ) -> Option<RawInline> {
        match tag {
            Tag::Emphasis => self.style_span(depth, TagEnd::Emphasis, TextStyle::I, range),
            Tag::Strong => self.style_span(depth, TagEnd::Strong, TextStyle::B, range),
            Tag::Strikethrough => {
                self.style_span(depth, TagEnd::Strikethrough, TextStyle::S, range)
            }
            Tag::Link { dest_url, .. } => self.link_node(depth, dest_url, range),
            Tag::Image { dest_url, .. } => self.image_node(depth, dest_url, range),
            Tag::Superscript => {
                self.report(
                    range.start,
                    DiagnosticKind::Unsupported {
                        what: "superscript",
                    },
                );
                self.skip_to(TagEnd::Superscript, range.start);
                None
            }
            Tag::Subscript => {
                self.report(
                    range.start,
                    DiagnosticKind::Unsupported { what: "subscript" },
                );
                self.skip_to(TagEnd::Subscript, range.start);
                None
            }
            _ => {
                self.skip_to(tag.to_end(), range.start);
                None
            }
        }
    }

    fn style_span(
        &mut self,
        depth: usize,
        end: TagEnd,
        style: TextStyle,
        range: Range<usize>,
    ) -> Option<RawInline> {
        if depth >= MAX_NESTING {
            self.report(range.start, DiagnosticKind::TooDeep { max: MAX_NESTING });
            self.skip_to(end, range.start);
            return None;
        }
        let segs = self.inline_segs(depth + 1, end);
        self.expect_end(end);
        let children = self.span_pass(segs);
        Some(RawInline::Span {
            attrs: SpanAttrs {
                style: vec![style],
                ..SpanAttrs::default()
            },
            children,
            range,
        })
    }

    fn link_node(
        &mut self,
        depth: usize,
        dest_url: &CowStr<'_>,
        range: Range<usize>,
    ) -> Option<RawInline> {
        if depth >= MAX_NESTING {
            self.report(range.start, DiagnosticKind::TooDeep { max: MAX_NESTING });
            self.skip_to(TagEnd::Link, range.start);
            return None;
        }
        let segs = self.inline_segs(depth + 1, TagEnd::Link);
        self.expect_end(TagEnd::Link);
        let children = self.span_pass(segs);
        Some(RawInline::Link {
            href: dest_url.to_string(),
            children,
            offset: range.start,
        })
    }

    fn image_node(
        &mut self,
        depth: usize,
        dest_url: &CowStr<'_>,
        range: Range<usize>,
    ) -> Option<RawInline> {
        if depth >= MAX_NESTING {
            self.report(range.start, DiagnosticKind::TooDeep { max: MAX_NESTING });
            self.skip_to(TagEnd::Image, range.start);
            return None;
        }
        let segs = self.inline_segs(depth + 1, TagEnd::Image);
        self.expect_end(TagEnd::Image);
        let alt = flatten_text(&segs_to_raw(segs));
        let src = dest_url.to_string();
        if is_external(&src) {
            self.report(range.start, DiagnosticKind::ExternalMedia { src });
            return None;
        }
        match self.mode {
            Mode::Markdown => {
                self.cx.media.push(MediaUse {
                    path: src.clone(),
                    kind: MediaKind::Image,
                    pos: self.cx.idx.pos(range.start),
                });
                Some(RawInline::Image {
                    src,
                    alt,
                    offset: range.start,
                })
            }
            Mode::Paragraphs => {
                self.report(
                    range.start,
                    DiagnosticKind::ReadingContent { what: "images" },
                );
                None
            }
        }
    }

    // ---- блочная формула ----

    fn math_block(&mut self, offset: usize) -> Option<Block> {
        let Some((Event::DisplayMath(l), _)) = self.events.get(self.pos).cloned() else {
            return None;
        };
        self.pos += 1;
        let latex = l.into_string();
        let latex = latex.trim().to_string();
        self.check_html_data(&latex, offset);

        let mut tail = String::new();
        let mut tail_off = offset;
        while let Some((event, range)) = self.events.get(self.pos).cloned() {
            match event {
                Event::End(TagEnd::Paragraph) => {
                    self.pos += 1;
                    break;
                }
                Event::Text(t) => {
                    if tail.is_empty() {
                        tail_off = range.start;
                    }
                    tail.push_str(&t);
                    self.pos += 1;
                }
                Event::SoftBreak => {
                    tail.push(' ');
                    self.pos += 1;
                }
                _ => {
                    self.report(offset, DiagnosticKind::DisplayMathInline);
                    self.skip_to(TagEnd::Paragraph, offset);
                    return Some(Block::MathBlock { latex, entry: None });
                }
            }
        }

        let mut entry = None;
        let lead = tail.len() - tail.trim_start().len();
        let attrs_text = tail.trim_start();
        if !attrs_text.is_empty() {
            if attrs_text.starts_with('{') {
                let brace_off = tail_off + lead;
                match parse_attrs(attrs_text, brace_off, &self.cx.idx) {
                    Ok((attrs, consumed)) => {
                        if consumed == attrs_text.trim_end().len() {
                            for attr in &attrs {
                                if attr.key == "f" {
                                    entry = self.resolve_entry("f", &attr.value, attr.offset);
                                } else {
                                    self.report(
                                        attr.offset,
                                        DiagnosticKind::UnknownAttribute {
                                            key: attr.key.clone(),
                                        },
                                    );
                                }
                            }
                        } else {
                            self.report(offset, DiagnosticKind::DisplayMathInline);
                        }
                    }
                    Err(d) => self.cx.diags.push(d),
                }
            } else {
                self.report(offset, DiagnosticKind::DisplayMathInline);
            }
        }
        Some(Block::MathBlock { latex, entry })
    }

    // ---- span-проход `[…]{…}` ----

    fn span_pass(&mut self, segs: Vec<Seg>) -> Vec<RawInline> {
        let mut toks = self.flatten(segs);
        let mut out: Vec<OutItem> = Vec::new();
        // (индекс `[` в out, смещение `[`, экранирована ли `[`)
        let mut stack: Vec<(usize, usize, bool)> = Vec::new();
        let mut k = 0usize;
        while k < toks.len() {
            match toks[k].clone() {
                Tok::Text(text, off) => {
                    out.push(OutItem::Text { text, offset: off });
                    k += 1;
                }
                Tok::Node(node) => {
                    out.push(OutItem::Node(node));
                    k += 1;
                }
                Tok::Open(off) | Tok::OpenEsc(off) => {
                    if stack.len() >= MAX_NESTING {
                        self.report(off, DiagnosticKind::TooDeep { max: MAX_NESTING });
                        k = skip_bracket_span(&toks, k);
                        continue;
                    }
                    out.push(OutItem::Text {
                        text: "[".into(),
                        offset: off,
                    });
                    let escaped = matches!(toks[k], Tok::OpenEsc(_));
                    stack.push((out.len() - 1, off, escaped));
                    k += 1;
                }
                Tok::Brace(off) => {
                    out.push(OutItem::Text {
                        text: "{".into(),
                        offset: off,
                    });
                    k += 1;
                }
                Tok::Close(close_off) => {
                    let next_brace = matches!(toks.get(k + 1), Some(Tok::Brace(_)));
                    if next_brace {
                        if let Some((open_idx, open_off, escaped)) = stack.pop() {
                            if escaped {
                                // `\[…]{…}` — остаётся текстом (без ошибки и без спана).
                                out.push(OutItem::Text {
                                    text: "]".into(),
                                    offset: close_off,
                                });
                                k += 1;
                                continue;
                            }
                            let brace_off = match toks.get(k + 1) {
                                Some(Tok::Brace(o)) => *o,
                                // Не бывает: `next_brace` проверен выше.
                                _ => close_off + 1,
                            };
                            let (attr_text, next_k) = gather_attr_toks(&toks, k + 1);
                            match parse_attrs(&attr_text, brace_off, &self.cx.idx) {
                                Ok((attrs, consumed)) => {
                                    let span_attrs = self.resolve_span_attrs(&attrs);
                                    let children_items = out.split_off(open_idx + 1);
                                    let children = out_to_raw(children_items);
                                    out.pop();
                                    out.push(OutItem::Node(RawInline::Span {
                                        attrs: span_attrs,
                                        children,
                                        range: open_off..brace_off + consumed,
                                    }));
                                    let remainder = attr_text.get(consumed..).unwrap_or("");
                                    let rem_toks = if remainder.is_empty() {
                                        Vec::new()
                                    } else {
                                        self.reflatten_remainder(remainder, brace_off + consumed)
                                    };
                                    // Хвост кладём в конец уже прочитанного окна `k+1..next_k`
                                    // (обычно один текстовый токен) — без сдвига всего вектора.
                                    let gap = next_k - (k + 1);
                                    if rem_toks.len() <= gap {
                                        let at = next_k - rem_toks.len();
                                        for (slot, tok) in toks.iter_mut().skip(at).zip(rem_toks) {
                                            *slot = tok;
                                        }
                                        k = at;
                                    } else {
                                        let _drained = toks.splice(k + 1..next_k, rem_toks);
                                        k += 1;
                                    }
                                }
                                Err(d) => {
                                    self.cx.diags.push(d);
                                    out.push(OutItem::Text {
                                        text: "]".into(),
                                        offset: close_off,
                                    });
                                    out.push(OutItem::Text {
                                        text: attr_text,
                                        offset: brace_off,
                                    });
                                    k = next_k;
                                }
                            }
                        } else {
                            self.report(close_off, DiagnosticKind::UnmatchedSpan);
                            out.push(OutItem::Text {
                                text: "]".into(),
                                offset: close_off,
                            });
                            k += 1;
                        }
                    } else {
                        if !stack.is_empty() {
                            stack.pop();
                        }
                        out.push(OutItem::Text {
                            text: "]".into(),
                            offset: close_off,
                        });
                        k += 1;
                    }
                }
            }
        }
        out_to_raw(out)
    }

    /// Плоский поток токенов span-прохода.
    fn flatten(&self, segs: Vec<Seg>) -> Vec<Tok> {
        let mut toks = Vec::new();
        for seg in segs {
            match seg {
                Seg::Node(node) => toks.push(Tok::Node(node)),
                Seg::Text { text, range } => {
                    let src = self.cx.source.get(range.clone()).unwrap_or("");
                    let entity = src != text;
                    toks.extend(self.text_toks(&text, range.start, entity));
                }
            }
        }
        toks
    }

    /// Токены для декодированного текста (хвоста span-прохода), без сущностей.
    fn reflatten_remainder(&self, text: &str, off: usize) -> Vec<Tok> {
        self.text_toks(text, off, false)
    }

    fn text_toks(&self, text: &str, off: usize, entity: bool) -> Vec<Tok> {
        let mut toks = Vec::new();
        let mut run = String::new();
        let mut run_off = 0usize;
        let mut has_run = false;
        for (bi, c) in text.char_indices() {
            let o = off + bi;
            let escaped =
                bi == 0 && off > 0 && self.cx.source.as_bytes().get(off - 1) == Some(&b'\\');
            let is_bracket = !entity && matches!(c, '[' | ']' | '{');
            let active = is_bracket && (!escaped || c == '[');
            if !active {
                if !has_run {
                    run_off = o;
                    has_run = true;
                }
                run.push(c);
                continue;
            }
            if has_run {
                toks.push(Tok::Text(std::mem::take(&mut run), run_off));
                has_run = false;
            }
            match c {
                '[' if escaped => toks.push(Tok::OpenEsc(o)),
                '[' => toks.push(Tok::Open(o)),
                ']' => toks.push(Tok::Close(o)),
                '{' => toks.push(Tok::Brace(o)),
                _ => {}
            }
        }
        if has_run {
            toks.push(Tok::Text(run, run_off));
        }
        toks
    }

    // ---- разрешение атрибутов и проверки ----

    fn resolve_span_attrs(&mut self, attrs: &[Attr]) -> SpanAttrs {
        let mut out = SpanAttrs::default();
        // Второй `w|p|t|f` — ошибка, даже если первый не разрешился (ADR-27 п. 4).
        let mut has_ref = false;
        for attr in attrs {
            match attr.key.as_str() {
                "w" | "p" | "t" | "f" => {
                    if has_ref {
                        self.report(attr.offset, DiagnosticKind::MultipleEntryRefs);
                        continue;
                    }
                    has_ref = true;
                    if let Some(entry) = self.resolve_entry(&attr.key, &attr.value, attr.offset) {
                        out.entry = Some(entry);
                    }
                }
                "rule" => {
                    if self.cx.lex.has_rule(&attr.value) {
                        out.rule = Some(attr.value.clone());
                    } else {
                        self.report(
                            attr.offset,
                            DiagnosticKind::UnknownRule {
                                id: attr.value.clone(),
                            },
                        );
                    }
                }
                "hl" => match parse_highlight(&attr.value) {
                    Some(hl) => out.hl = Some(hl),
                    None => self.report(
                        attr.offset,
                        DiagnosticKind::InvalidAttributeValue {
                            key: "hl".into(),
                            value: attr.value.clone(),
                        },
                    ),
                },
                "style" => match parse_style(&attr.value) {
                    Ok(style) => out.style = style,
                    Err(()) => self.report(
                        attr.offset,
                        DiagnosticKind::InvalidAttributeValue {
                            key: "style".into(),
                            value: attr.value.clone(),
                        },
                    ),
                },
                "lang" => {
                    if is_lang(&attr.value) {
                        out.lang = Some(attr.value.clone());
                    } else {
                        self.report(
                            attr.offset,
                            DiagnosticKind::InvalidAttributeValue {
                                key: "lang".into(),
                                value: attr.value.clone(),
                            },
                        );
                    }
                }
                "say" | "note" => {
                    if attr.value.is_empty() {
                        self.report(
                            attr.offset,
                            DiagnosticKind::InvalidAttributeValue {
                                key: attr.key.clone(),
                                value: attr.value.clone(),
                            },
                        );
                    } else if attr.key == "say" {
                        out.say = Some(attr.value.clone());
                    } else {
                        out.note = Some(attr.value.clone());
                    }
                }
                _ => self.report(
                    attr.offset,
                    DiagnosticKind::UnknownAttribute {
                        key: attr.key.clone(),
                    },
                ),
            }
        }
        out
    }

    /// Разрешает ссылку `w|p|t|f` (и `\htmlData{t=…}` с ключом `htmlData`).
    fn resolve_entry(&mut self, key: &str, id: &str, offset: usize) -> Option<EntryRef> {
        match self.cx.lex.kind(id) {
            None => {
                self.report(offset, DiagnosticKind::UnknownEntry { id: id.to_string() });
                None
            }
            Some(kind) => {
                if !kind_allowed(key, kind) {
                    self.report(
                        offset,
                        DiagnosticKind::EntryKindMismatch {
                            key: key.to_string(),
                            id: id.to_string(),
                            kind,
                        },
                    );
                    None
                } else {
                    Some(self.cx.lex.entry_ref(id, kind))
                }
            }
        }
    }

    /// Проверяет `\htmlData{t=…}` во всех `$…$`/`$$…$$` (ADR-04).
    fn check_html_data(&mut self, latex: &str, offset: usize) {
        let needle = "\\htmlData{";
        let mut from = 0usize;
        while let Some(rel) = latex.get(from..).and_then(|s| s.find(needle)) {
            let open = from + rel + needle.len() - 1;
            let content_start = open + 1;
            let Some(rel_close) = latex.get(content_start..).and_then(|s| s.find('}')) else {
                break;
            };
            let content_end = content_start + rel_close;
            for part in latex[content_start..content_end].split(',') {
                let part = part.trim();
                if let Some((k, v)) = part.split_once('=')
                    && k.trim() == "t"
                {
                    self.resolve_entry("htmlData", v.trim(), offset);
                }
            }
            from = content_end + 1;
        }
    }

    fn report(&mut self, offset: usize, kind: DiagnosticKind) {
        let diag = self.cx.idx.diag(offset, kind);
        self.cx.diags.push(diag);
    }

    /// Потребляет `End(end)`, если он в текущей позиции (иначе — рассинхрон, игнорируем).
    fn expect_end(&mut self, end: TagEnd) {
        if let Some((Event::End(e), _)) = self.events.get(self.pos)
            && *e == end
        {
            self.pos += 1;
        }
    }

    /// Пропускает события до парного `End(end)` с учётом вложенности однотипных тегов.
    fn skip_to(&mut self, end: TagEnd, _offset: usize) {
        let mut depth = 0usize;
        while let Some((event, _)) = self.events.get(self.pos).cloned() {
            self.pos += 1;
            match event {
                Event::End(e) if e == end => {
                    if depth == 0 {
                        break;
                    }
                    depth -= 1;
                }
                Event::Start(tag) if tag.to_end() == end => depth += 1,
                _ => {}
            }
        }
    }
}

// ---- плоский поток span-прохода ----

/// Токен span-прохода: текст без активных скобок, активная скобка или неделимый узел.
#[derive(Clone)]
enum Tok {
    Text(String, usize),
    Open(usize),
    /// Экранированная `\[`: спаривается с `]`, но остаётся текстом.
    OpenEsc(usize),
    Close(usize),
    Brace(usize),
    Node(RawInline),
}

/// Элемент выходного списка span-прохода (слияние текста — только в конце).
enum OutItem {
    Text { text: String, offset: usize },
    Node(RawInline),
}

/// Собирает текст блока атрибутов, начиная с `{` в `toks[start]`: до первой `}` вне кавычек
/// или переноса строки (дальше `parse_attrs` всё равно не читает) либо до первого `Node`.
/// Токен с концом блока берётся целиком — хвост после `}` вернёт `parse_attrs` через длину.
/// Ограничение длиной блока держит span-проход линейным.
fn gather_attr_toks(toks: &[Tok], start: usize) -> (String, usize) {
    let mut text = String::new();
    let mut k = start;
    let mut quoted = false;
    let mut escape = false;
    while let Some(tok) = toks.get(k) {
        k += 1;
        match tok {
            Tok::Text(s, _) => {
                text.push_str(s);
                let mut done = false;
                for c in s.chars() {
                    if escape {
                        escape = false;
                    } else if c == '\n' || c == '\r' || (c == '}' && !quoted) {
                        done = true;
                        break;
                    } else if c == '"' {
                        quoted = !quoted;
                    } else if c == '\\' && quoted {
                        escape = true;
                    }
                }
                if done {
                    break;
                }
            }
            Tok::Open(_) | Tok::OpenEsc(_) => text.push('['),
            Tok::Close(_) => text.push(']'),
            Tok::Brace(_) => text.push('{'),
            Tok::Node(_) => {
                k -= 1;
                break;
            }
        }
    }
    (text, k)
}

/// Пропускает span `[...]` от `k` (на `Tok::Open`) до парного `]` включительно.
fn skip_bracket_span(toks: &[Tok], mut k: usize) -> usize {
    let mut depth = 0usize;
    while let Some(tok) = toks.get(k) {
        match tok {
            Tok::Open(_) | Tok::OpenEsc(_) => depth += 1,
            Tok::Close(_) => {
                depth -= 1;
                if depth == 0 {
                    return k + 1;
                }
            }
            _ => {}
        }
        k += 1;
    }
    k
}

/// Слияние соседнего текста и преобразование в [`RawInline`].
fn out_to_raw(items: Vec<OutItem>) -> Vec<RawInline> {
    let mut out = Vec::new();
    let mut text: Option<(String, usize)> = None;
    for item in items {
        match item {
            OutItem::Text { text: t, offset } => {
                if let Some((buf, _)) = &mut text {
                    buf.push_str(&t);
                } else {
                    text = Some((t, offset));
                }
            }
            OutItem::Node(node) => {
                if let Some((buf, off)) = text.take() {
                    out.push(RawInline::Text {
                        text: buf,
                        offset: off,
                    });
                }
                out.push(node);
            }
        }
    }
    if let Some((buf, off)) = text.take() {
        out.push(RawInline::Text {
            text: buf,
            offset: off,
        });
    }
    out
}

// ---- свободные помощники ----

fn is_inline_start(tag: &Tag<'_>) -> bool {
    matches!(
        tag,
        Tag::Emphasis
            | Tag::Strong
            | Tag::Strikethrough
            | Tag::Superscript
            | Tag::Subscript
            | Tag::Link { .. }
            | Tag::Image { .. }
    )
}

fn segs_to_raw(segs: Vec<Seg>) -> Vec<RawInline> {
    segs.into_iter()
        .map(|seg| match seg {
            Seg::Text { text, range } => RawInline::Text {
                text,
                offset: range.start,
            },
            Seg::Node(node) => node,
        })
        .collect()
}

/// Плоский текст дерева инлайнов (для `alt` картинки).
fn flatten_text(items: &[RawInline]) -> String {
    let mut s = String::new();
    for item in items {
        match item {
            RawInline::Text { text, .. } | RawInline::Code { text, .. } => s.push_str(text),
            RawInline::Math { latex, .. } => s.push_str(latex),
            RawInline::SoftBreak | RawInline::HardBreak => s.push(' '),
            RawInline::Span { children, .. } | RawInline::Link { children, .. } => {
                s.push_str(&flatten_text(children));
            }
            RawInline::Image { alt, .. } => s.push_str(alt),
        }
    }
    s
}

/// Понижение `RawInline` → [`Inline`] (вне `reading`).
fn lower_inlines(items: &[RawInline]) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    for item in items {
        match item {
            RawInline::Text { text, .. } => {
                if text.is_empty() {
                    continue;
                }
                if let Some(Inline::Text { text: prev }) = out.last_mut() {
                    prev.push_str(text);
                } else {
                    out.push(Inline::Text { text: text.clone() });
                }
            }
            RawInline::SoftBreak => {
                if let Some(Inline::Text { text: prev }) = out.last_mut() {
                    prev.push(' ');
                } else {
                    out.push(Inline::Text { text: " ".into() });
                }
            }
            RawInline::HardBreak => out.push(Inline::Break {}),
            RawInline::Span {
                attrs, children, ..
            } => out.push(Inline::Span {
                entry: attrs.entry.clone(),
                rule: attrs.rule.clone(),
                hl: attrs.hl,
                style: attrs.style.clone(),
                lang: attrs.lang.clone(),
                say: attrs.say.clone(),
                note: attrs.note.clone(),
                children: lower_inlines(children),
            }),
            RawInline::Math { latex, .. } => out.push(Inline::Math {
                latex: latex.clone(),
            }),
            RawInline::Code { text, .. } => out.push(Inline::Code { text: text.clone() }),
            RawInline::Link { href, children, .. } => out.push(Inline::Link {
                href: href.clone(),
                children: lower_inlines(children),
            }),
            RawInline::Image { src, alt, .. } => out.push(Inline::Image {
                src: src.clone(),
                alt: alt.clone(),
            }),
        }
    }
    out
}

/// Абзац ровно из одной картинки (вокруг — только пробельный текст и мягкие переносы).
fn image_only(items: &[RawInline]) -> Option<(String, String)> {
    let mut img: Option<(String, String)> = None;
    for item in items {
        match item {
            RawInline::Image { src, alt, .. } => {
                if img.is_some() {
                    return None;
                }
                img = Some((src.clone(), alt.clone()));
            }
            RawInline::Text { text, .. } if text.trim().is_empty() => {}
            RawInline::SoftBreak => {}
            _ => return None,
        }
    }
    img
}

fn whitespace_only(item: &RawInline) -> bool {
    match item {
        RawInline::Text { text, .. } => text.trim().is_empty(),
        RawInline::SoftBreak => true,
        _ => false,
    }
}

/// Внешний адрес медиа: абсолютный путь или схема `[A-Za-z][A-Za-z0-9+.-]*:` (ADR-21).
fn is_external(src: &str) -> bool {
    if src.starts_with('/') || src.starts_with('\\') {
        return true;
    }
    match src.find(':') {
        Some(pos) => {
            let scheme = &src[..pos];
            scheme
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphabetic)
                && scheme
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-'))
        }
        None => false,
    }
}

fn kind_allowed(key: &str, kind: EntryKind) -> bool {
    use EntryKind::{Constant, Definition, Formula, Law, Phrase, Term, Word};
    match key {
        "w" => kind == Word,
        "p" => kind == Phrase,
        "t" => matches!(kind, Term | Constant | Law | Definition | Formula),
        "f" => matches!(kind, Formula | Law),
        "htmlData" => matches!(kind, Term | Constant | Law | Definition | Formula),
        _ => false,
    }
}

fn parse_highlight(value: &str) -> Option<Highlight> {
    match value {
        "blue" => Some(Highlight::Blue),
        "green" => Some(Highlight::Green),
        "orange" => Some(Highlight::Orange),
        "purple" => Some(Highlight::Purple),
        "red" => Some(Highlight::Red),
        "yellow" => Some(Highlight::Yellow),
        _ => None,
    }
}

fn parse_style(value: &str) -> Result<Vec<TextStyle>, ()> {
    let mut out = Vec::new();
    for part in value.split(',') {
        let style = match part.trim() {
            "b" => TextStyle::B,
            "i" => TextStyle::I,
            "u" => TextStyle::U,
            "s" => TextStyle::S,
            _ => return Err(()),
        };
        if !out.contains(&style) {
            out.push(style);
        }
    }
    Ok(out)
}

fn is_lang(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn map_align(align: &Alignment) -> ColumnAlign {
    match align {
        Alignment::None => ColumnAlign::None,
        Alignment::Left => ColumnAlign::Left,
        Alignment::Center => ColumnAlign::Center,
        Alignment::Right => ColumnAlign::Right,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markup::parse_yaml;
    use crate::markup::{LessonContext, Pos, Severity, parse_lesson};
    use crate::model::{LexiconEntry, QuizItem, Rule};

    fn ctx_fixture() -> (Vec<LexiconEntry>, Vec<Rule>, Vec<QuizItem>) {
        let entries: Vec<LexiconEntry> = parse_yaml(
            r#"
- id: knight
  kind: word
  lang: en
  headword: knight
  translations: { ru: [рыцарь] }
- id: sword
  kind: word
  lang: en
  headword: sword
  translations: { ru: [меч] }
- id: lead-verb
  kind: word
  lang: en
  headword: lead
  translations: { ru: [вести] }
- id: lead-metal
  kind: word
  lang: en
  headword: lead
  translations: { ru: [свинец] }
- id: never-give-up
  kind: phrase
  lang: en
  headword: "never give up"
  translations: { ru: ["не сдаваться"] }
- id: mass
  kind: term
  headword: { ru: масса }
  definition: { ru: "Мера инертности." }
- id: kinetic-energy
  kind: formula
  headword: { ru: "кинетическая энергия" }
  latex: 'E_k = \frac{m v^2}{2}'
"#,
        )
        .unwrap();
        let rules: Vec<Rule> = parse_yaml(
            r#"
- id: silent-kn
  title: { ru: "Немая K" }
  explanation: { ru: "k перед n не читается." }
"#,
        )
        .unwrap();
        let quiz: Vec<QuizItem> = parse_yaml(
            r#"
- id: q1
  type: single_choice
  options: [a, b]
  answer: 0
  targets: [knight]
- id: q2
  type: single_choice
  options: [c, d]
  answer: 1
  targets: [sword]
"#,
        )
        .unwrap();
        (entries, rules, quiz)
    }

    fn parse(body: &str) -> Result<crate::markup::ParsedLesson, Vec<crate::markup::Diagnostic>> {
        let (entries, rules, quiz) = ctx_fixture();
        let ctx = LessonContext {
            course_id: "org.example.test",
            content_lang: "en",
            entries: &entries,
            rules: &rules,
            quiz: &quiz,
        };
        let src = format!("---\nid: l1\ntitle: {{ ru: Тест }}\n---\n{body}");
        parse_lesson(&src, &ctx)
    }

    fn blocks(body: &str) -> Vec<Block> {
        parse(body).unwrap().lesson.blocks
    }

    /// Ошибки в виде `(code, line, col)`.
    fn errors(body: &str) -> Vec<(&'static str, u32, u32)> {
        let Err(diags) = parse(body) else {
            return Vec::new();
        };
        diags
            .iter()
            .filter(|d| d.severity() == Severity::Error)
            .map(|d| (d.kind.code(), d.pos.line, d.pos.col))
            .collect()
    }

    fn pos(line: u32, col: u32) -> Pos {
        Pos { line, col }
    }

    fn entry_ref(kind: EntryKind, uid: &str) -> EntryRef {
        EntryRef {
            kind,
            uid: uid.to_string(),
        }
    }

    // ---- блоки ----

    #[test]
    fn heading_keeps_level_and_text() {
        assert_eq!(
            blocks("## Правило: немая K\n"),
            vec![Block::Heading {
                level: 2,
                inlines: vec![Inline::Text {
                    text: "Правило: немая K".into()
                }],
            }]
        );
    }

    #[test]
    fn paragraph_with_rule_span() {
        assert_eq!(
            blocks("Буквы [kn]{rule=silent-kn} в начале.\n"),
            vec![Block::Paragraph {
                inlines: vec![
                    Inline::Text {
                        text: "Буквы ".into()
                    },
                    Inline::Span {
                        entry: None,
                        rule: Some("silent-kn".into()),
                        hl: None,
                        style: vec![],
                        lang: None,
                        say: None,
                        note: None,
                        children: vec![Inline::Text { text: "kn".into() }],
                    },
                    Inline::Text {
                        text: " в начале.".into()
                    },
                ],
            }]
        );
    }

    #[test]
    fn table_reports_unknown_entry_at_key() {
        assert_eq!(
            errors("| Слово | Перевод |\n|---|---|\n| [knife]{w=knife} | нож |\n"),
            vec![("markup.unknown_entry", 7, 11)]
        );
    }

    #[test]
    fn emphasis_strong_strikethrough_become_styled_spans() {
        assert_eq!(
            blocks("*Hi* **there** ~~x~~\n"),
            vec![Block::Paragraph {
                inlines: vec![
                    Inline::Span {
                        entry: None,
                        rule: None,
                        hl: None,
                        style: vec![TextStyle::I],
                        lang: None,
                        say: None,
                        note: None,
                        children: vec![Inline::Text { text: "Hi".into() }],
                    },
                    Inline::Text { text: " ".into() },
                    Inline::Span {
                        entry: None,
                        rule: None,
                        hl: None,
                        style: vec![TextStyle::B],
                        lang: None,
                        say: None,
                        note: None,
                        children: vec![Inline::Text {
                            text: "there".into()
                        }],
                    },
                    Inline::Text { text: " ".into() },
                    Inline::Span {
                        entry: None,
                        rule: None,
                        hl: None,
                        style: vec![TextStyle::S],
                        lang: None,
                        say: None,
                        note: None,
                        children: vec![Inline::Text { text: "x".into() }],
                    },
                ],
            }]
        );
    }

    #[test]
    fn math_block_resolves_formula_ref() {
        assert_eq!(
            blocks("$$\nE_k = \\frac{m v^2}{2}\n$$ {f=kinetic-energy}\n"),
            vec![Block::MathBlock {
                latex: "E_k = \\frac{m v^2}{2}".into(),
                entry: Some(entry_ref(
                    EntryKind::Formula,
                    "org.example.test/kinetic-energy"
                )),
            }]
        );
    }

    #[test]
    fn image_paragraph_becomes_image_block_and_records_media() {
        let parsed = parse("![Замок](images/castle.png)\n").unwrap();
        assert_eq!(
            parsed.lesson.blocks,
            vec![Block::Image {
                src: "images/castle.png".into(),
                alt: "Замок".into(),
            }]
        );
        assert_eq!(
            parsed.media,
            vec![MediaUse {
                path: "images/castle.png".into(),
                kind: MediaKind::Image,
                pos: pos(5, 1),
            }]
        );
    }

    #[test]
    fn blockquote_is_unsupported() {
        assert_eq!(errors("> quote\n"), vec![("markup.unsupported", 5, 1)]);
    }

    #[test]
    fn lists_map_ordered_flag_and_tight_items() {
        assert_eq!(
            blocks("- a\n- b\n"),
            vec![Block::List {
                ordered: false,
                items: vec![
                    vec![Block::Paragraph {
                        inlines: vec![Inline::Text { text: "a".into() }],
                    }],
                    vec![Block::Paragraph {
                        inlines: vec![Inline::Text { text: "b".into() }],
                    }],
                ],
            }]
        );
        assert_eq!(
            blocks("1. x\n2. y\n"),
            vec![Block::List {
                ordered: true,
                items: vec![
                    vec![Block::Paragraph {
                        inlines: vec![Inline::Text { text: "x".into() }],
                    }],
                    vec![Block::Paragraph {
                        inlines: vec![Inline::Text { text: "y".into() }],
                    }],
                ],
            }]
        );
    }

    #[test]
    fn link_maps_href_and_children() {
        assert_eq!(
            blocks("[site](https://example.com)\n"),
            vec![Block::Paragraph {
                inlines: vec![Inline::Link {
                    href: "https://example.com".into(),
                    children: vec![Inline::Text {
                        text: "site".into()
                    }],
                }],
            }]
        );
    }

    #[test]
    fn inline_code_and_math_map_to_leaves() {
        assert_eq!(
            blocks("`x` and $y$\n"),
            vec![Block::Paragraph {
                inlines: vec![
                    Inline::Code { text: "x".into() },
                    Inline::Text {
                        text: " and ".into()
                    },
                    Inline::Math { latex: "y".into() },
                ],
            }]
        );
    }

    #[test]
    fn soft_break_merges_and_hard_break_is_break() {
        assert_eq!(
            blocks("a\nb  \nc\n"),
            vec![Block::Paragraph {
                inlines: vec![
                    Inline::Text { text: "a b".into() },
                    Inline::Break {},
                    Inline::Text { text: "c".into() },
                ],
            }]
        );
    }

    // ---- спаны ----

    #[test]
    fn nested_spans_wrap_inner_then_outer() {
        assert_eq!(
            blocks("[[knight]{w=knight} rode]{note=\"x\"}\n"),
            vec![Block::Paragraph {
                inlines: vec![Inline::Span {
                    entry: None,
                    rule: None,
                    hl: None,
                    style: vec![],
                    lang: None,
                    say: None,
                    note: Some("x".into()),
                    children: vec![
                        Inline::Span {
                            entry: Some(entry_ref(EntryKind::Word, "org.example.test/knight")),
                            rule: None,
                            hl: None,
                            style: vec![],
                            lang: None,
                            say: None,
                            note: None,
                            children: vec![Inline::Text {
                                text: "knight".into()
                            }],
                        },
                        Inline::Text {
                            text: " rode".into()
                        },
                    ],
                }],
            }]
        );
    }

    #[test]
    fn quoted_attribute_value_may_contain_brace_and_brackets() {
        let note = |v: &str| Inline::Span {
            entry: None,
            rule: None,
            hl: None,
            style: vec![],
            lang: None,
            say: None,
            note: Some(v.into()),
            children: vec![Inline::Text { text: "x".into() }],
        };
        assert_eq!(
            blocks("[x]{note=\"a}[b]\"} and [x]{note=y}.\n"),
            vec![Block::Paragraph {
                inlines: vec![
                    note("a}[b]"),
                    Inline::Text {
                        text: " and ".into()
                    },
                    note("y"),
                    Inline::Text { text: ".".into() },
                ],
            }]
        );
    }

    #[test]
    fn second_ref_is_reported_even_if_first_is_unresolved() {
        assert_eq!(
            errors("[x]{w=nope p=never-give-up}\n"),
            vec![
                ("markup.unknown_entry", 5, 5),
                ("markup.multiple_refs", 5, 12)
            ]
        );
    }

    #[test]
    fn span_works_inside_table_cell() {
        assert_eq!(
            blocks("| A |\n|---|\n| [knight]{w=knight} |\n"),
            vec![Block::Table {
                align: vec![],
                head: vec![vec![Inline::Text { text: "A".into() }]],
                rows: vec![vec![vec![Inline::Span {
                    entry: Some(entry_ref(EntryKind::Word, "org.example.test/knight")),
                    rule: None,
                    hl: None,
                    style: vec![],
                    lang: None,
                    say: None,
                    note: None,
                    children: vec![Inline::Text {
                        text: "knight".into()
                    }],
                }]]],
            }]
        );
    }

    #[test]
    fn escaped_bracket_stays_text() {
        assert_eq!(
            blocks("\\[knight]{w=knight}\n"),
            vec![Block::Paragraph {
                inlines: vec![Inline::Text {
                    text: "[knight]{w=knight}".into()
                }],
            }]
        );
    }

    #[test]
    fn bare_brackets_stay_text() {
        assert_eq!(
            blocks("[x]\n"),
            vec![Block::Paragraph {
                inlines: vec![Inline::Text { text: "[x]".into() }],
            }]
        );
    }

    #[test]
    fn unmatched_span_reports_error() {
        assert_eq!(
            errors("]{w=knight}\n"),
            vec![("markup.unmatched_span", 5, 1)]
        );
    }

    #[test]
    fn word_key_on_term_is_kind_mismatch() {
        assert_eq!(
            errors("[word]{w=mass}\n"),
            vec![("markup.ref_kind_mismatch", 5, 8)]
        );
    }

    #[test]
    fn multiple_entry_refs_reports_at_second_key() {
        assert_eq!(
            errors("[x]{w=knight p=never-give-up}\n"),
            vec![("markup.multiple_refs", 5, 14)]
        );
    }

    #[test]
    fn attribute_values_resolve_and_validate() {
        assert_eq!(
            blocks("[x]{w=knight hl=blue style=b,u lang=en say=\"a\" note=\"b\"}\n"),
            vec![Block::Paragraph {
                inlines: vec![Inline::Span {
                    entry: Some(entry_ref(EntryKind::Word, "org.example.test/knight")),
                    rule: None,
                    hl: Some(Highlight::Blue),
                    style: vec![TextStyle::B, TextStyle::U],
                    lang: Some("en".into()),
                    say: Some("a".into()),
                    note: Some("b".into()),
                    children: vec![Inline::Text { text: "x".into() }],
                }],
            }]
        );
    }

    #[test]
    fn invalid_attribute_values_report_errors() {
        assert_eq!(
            errors("[x]{hl=pink style=b,x lang=\"\" note=\"\"}\n"),
            vec![
                ("markup.invalid_attr_value", 5, 5),
                ("markup.invalid_attr_value", 5, 13),
                ("markup.invalid_attr_value", 5, 23),
                ("markup.invalid_attr_value", 5, 31),
            ]
        );
    }

    #[test]
    fn unknown_attribute_and_unknown_rule_and_unknown_entry() {
        assert_eq!(
            errors("[x]{bogus=1}\n"),
            vec![("markup.unknown_attr", 5, 5)]
        );
        assert_eq!(
            errors("[x]{rule=nope}\n"),
            vec![("markup.unknown_rule", 5, 5)]
        );
        assert_eq!(
            errors("[x]{w=nope}\n"),
            vec![("markup.unknown_entry", 5, 5)]
        );
    }

    // ---- `\htmlData` и формулы ----

    #[test]
    fn html_data_resolves_known_and_unknown_entries() {
        assert_eq!(
            errors("$\\htmlData{t=nope}{m}$\n"),
            vec![("markup.unknown_entry", 5, 1)]
        );
        // Известный термин не даёт ошибок.
        assert!(parse("$\\htmlData{t=mass}{m}$\n").is_ok());
    }

    #[test]
    fn display_math_inside_text_is_error() {
        assert_eq!(
            errors("text $$x$$ after\n"),
            vec![("markup.display_math_inline", 5, 6)]
        );
    }

    #[test]
    fn math_block_with_unknown_attribute_key() {
        assert_eq!(
            errors("$$x$$ {bogus=1}\n"),
            vec![("markup.unknown_attr", 5, 8)]
        );
    }

    // ---- картинки ----

    #[test]
    fn external_image_is_dropped_and_reported() {
        assert_eq!(
            errors("![x](https://example.com/a.png)\n"),
            vec![("markup.external_media", 5, 1)]
        );
        assert_eq!(
            errors("![x](/abs/a.png)\n"),
            vec![("markup.external_media", 5, 1)]
        );
        assert_eq!(
            errors("![x](C:\\a.png)\n"),
            vec![("markup.external_media", 5, 1)]
        );
    }

    // ---- контейнеры ----

    #[test]
    fn theory_container_collects_blocks() {
        assert_eq!(
            blocks("::: theory\nТекст\n:::\n"),
            vec![Block::Theory {
                blocks: vec![Block::Paragraph {
                    inlines: vec![Inline::Text {
                        text: "Текст".into()
                    }],
                }],
            }]
        );
    }

    #[test]
    fn callout_defaults_to_info_and_resolves_tone() {
        assert_eq!(
            blocks("::: callout\nСовет\n:::\n"),
            vec![Block::Callout {
                tone: CalloutTone::Info,
                blocks: vec![Block::Paragraph {
                    inlines: vec![Inline::Text {
                        text: "Совет".into()
                    }],
                }],
            }]
        );
        assert_eq!(
            blocks("::: callout {tone=warn}\nСовет\n:::\n"),
            vec![Block::Callout {
                tone: CalloutTone::Warn,
                blocks: vec![Block::Paragraph {
                    inlines: vec![Inline::Text {
                        text: "Совет".into()
                    }],
                }],
            }]
        );
    }

    #[test]
    fn practice_with_items_and_without() {
        assert_eq!(
            blocks("::: practice {items=q2}\n:::\n"),
            vec![Block::Practice {
                items: vec!["q2".into()]
            }]
        );
        assert_eq!(
            blocks("::: practice\n:::\n"),
            vec![Block::Practice {
                items: vec!["q1".into(), "q2".into()],
            }]
        );
    }

    #[test]
    fn practice_reports_unknown_quiz_item() {
        assert_eq!(
            errors("::: practice {items=q9}\n:::\n"),
            vec![("markup.unknown_quiz_item", 5, 15)]
        );
    }

    #[test]
    fn empty_theory_and_callout_are_reported() {
        assert_eq!(
            errors("::: theory\n:::\n"),
            vec![("markup.empty_container", 5, 1)]
        );
        assert_eq!(
            errors("::: callout\n:::\n"),
            vec![("markup.empty_container", 5, 1)]
        );
    }

    #[test]
    fn nesting_deeper_than_limit_reports_one_too_deep() {
        let mut body = String::new();
        for i in 0..40 {
            for _ in 0..i {
                body.push_str("  ");
            }
            body.push_str("- x\n");
        }
        let errs = errors(&body);
        assert_eq!(errs.len(), 1);
        assert_eq!(errs[0].0, "markup.too_deep");
    }
}
