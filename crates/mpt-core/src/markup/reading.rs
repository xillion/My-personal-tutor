//! Блок `reading`: токенизация, предложения, `tid`, поиск слов в словаре (ADR-05, ADR-27 п. 6–7).

use super::attrs::Attr;
use super::diag::DiagnosticKind;
use super::inline::{RawInline, SpanAttrs};
use super::lexindex::WordLookup;
use super::{Cx, MediaKind, MediaUse};
use crate::model::{AudioRef, Block, EntryRef, Inline, Sentence};
use crate::tokenize::{Piece, TokenKind, normalize, sentence_ends, tokenize};

/// Строит `Block::Reading` из атрибутов контейнера и абзацев тела.
///
/// Атрибуты: `audio` (путь → `cx.media`, `AudioRef { src: путь, duration: 0.0 }`), `lang`
/// (по умолчанию `cx.ctx.content_lang`), `shadowing=true|false`. Предложения нумеруются от
/// `cx.next_sentence` (сквозной счётчик урока). `None` — блок не построен (ошибка в `cx.diags`).
pub(crate) fn build_reading(
    cx: &mut Cx<'_>,
    attrs: &[Attr],
    paragraphs: Vec<Vec<RawInline>>,
    offset: usize,
) -> Option<Block> {
    let mut audio: Option<AudioRef> = None;
    let mut lang = cx.ctx.content_lang.to_string();
    let mut shadowing = false;
    let mut bad = false;

    for attr in attrs {
        match attr.key.as_str() {
            "audio" => {
                if attr.value.is_empty() {
                    cx.diags.push(cx.idx.diag(
                        attr.offset,
                        DiagnosticKind::InvalidAttributeValue {
                            key: "audio".into(),
                            value: attr.value.clone(),
                        },
                    ));
                    bad = true;
                } else if is_external(&attr.value) {
                    cx.diags.push(cx.idx.diag(
                        attr.offset,
                        DiagnosticKind::ExternalMedia {
                            src: attr.value.clone(),
                        },
                    ));
                    bad = true;
                } else {
                    cx.media.push(MediaUse {
                        path: attr.value.clone(),
                        kind: MediaKind::Audio,
                        pos: cx.idx.pos(attr.offset),
                    });
                    audio = Some(AudioRef {
                        src: attr.value.clone(),
                        duration: 0.0,
                    });
                }
            }
            "lang" => {
                if crate::validate::is_well_formed_lang(&attr.value) {
                    lang = attr.value.clone();
                } else {
                    cx.diags.push(cx.idx.diag(
                        attr.offset,
                        DiagnosticKind::InvalidAttributeValue {
                            key: "lang".into(),
                            value: attr.value.clone(),
                        },
                    ));
                    bad = true;
                }
            }
            "shadowing" => match attr.value.as_str() {
                "true" => shadowing = true,
                "false" => shadowing = false,
                _ => {
                    cx.diags.push(cx.idx.diag(
                        attr.offset,
                        DiagnosticKind::InvalidAttributeValue {
                            key: "shadowing".into(),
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

    // Границы спанов проверяются до понижения: ошибка не мешает разобрать тело.
    for paragraph in &paragraphs {
        check_span_boundaries(cx, paragraph);
    }

    let mut sentences: Vec<Sentence> = Vec::new();
    for (index, paragraph) in paragraphs.iter().enumerate() {
        let items = flatten(cx, paragraph);
        let pieces: Vec<Piece<'_>> = items.iter().map(item_piece).collect();
        let ends = sentence_ends(&pieces, &lang);
        let mut prev_end: Option<usize> = None;
        let mut produced = 0usize;

        for &end in &ends {
            let start = prev_end.map_or(0, |i| i.saturating_add(1));
            let slice = items.get(start..=end).unwrap_or(&[]);
            let inlines = trim_spaces(slice);
            if !inlines.is_empty() {
                let id = format!("s{}", cx.next_sentence);
                cx.next_sentence = cx.next_sentence.saturating_add(1);
                let mut word_index = 0u32;
                let mut lowered = Vec::new();
                lower_items(
                    cx,
                    inlines,
                    &id,
                    &mut word_index,
                    &lang,
                    false,
                    &mut lowered,
                );
                sentences.push(Sentence {
                    id,
                    t: None,
                    // Флаг — только у первого предложения не первого абзаца блока.
                    paragraph: index > 0 && produced == 0,
                    inlines: lowered,
                });
                produced = produced.saturating_add(1);
            }
            prev_end = Some(end);
        }
    }

    if sentences.is_empty() {
        cx.diags.push(cx.idx.diag(
            offset,
            DiagnosticKind::EmptyContainer {
                kind: "reading".into(),
            },
        ));
        return None;
    }
    if bad {
        return None;
    }
    Some(Block::Reading {
        lang,
        audio,
        shadowing,
        sentences,
    })
}

/// Элемент абзаца после токенизации: слово, пробел, знак, перенос, спан, формула или код.
#[derive(Debug)]
enum Item {
    /// Слово-токен с абсолютным смещением в исходнике.
    Word { text: String, offset: usize },
    /// Пробел (в том числе мягкий перенос).
    Space,
    /// Знаки препинания (соседние уже слиты токенизатором).
    Punct(String),
    /// Жёсткий перенос.
    Break,
    /// Спан `[…]{…}` или выделение: для предложений неделим.
    Span {
        /// Атрибуты спана.
        attrs: SpanAttrs,
        /// Дочерние элементы.
        children: Vec<Item>,
        /// Первый символ первого `Text` в поддереве — для определения начала предложения.
        first: Option<char>,
    },
    /// Строчная формула.
    Math(String),
    /// Код.
    Code(String),
}

/// Разворачивает верхний уровень абзаца в [`Item`].
fn flatten(cx: &mut Cx<'_>, raws: &[RawInline]) -> Vec<Item> {
    let mut out = Vec::new();
    for raw in raws {
        match raw {
            RawInline::Text { text, offset } => push_tokens(&mut out, text, *offset),
            RawInline::SoftBreak => out.push(Item::Space),
            RawInline::HardBreak => out.push(Item::Break),
            RawInline::Span {
                attrs, children, ..
            } => out.push(Item::Span {
                attrs: attrs.clone(),
                children: flatten(cx, children),
                first: first_text_char(children),
            }),
            RawInline::Math { latex, .. } => out.push(Item::Math(latex.clone())),
            RawInline::Code { text, .. } => out.push(Item::Code(text.clone())),
            // По контракту `parse_paragraphs` ссылки и картинки в `reading` не пропускает.
            // Ветки защитные: не паникуем и сообщаем, если контракт когда-нибудь нарушится.
            RawInline::Link { offset, .. } => {
                cx.diags.push(
                    cx.idx
                        .diag(*offset, DiagnosticKind::ReadingContent { what: "links" }),
                );
            }
            RawInline::Image { offset, .. } => {
                cx.diags.push(
                    cx.idx
                        .diag(*offset, DiagnosticKind::ReadingContent { what: "images" }),
                );
            }
        }
    }
    out
}

/// Токенизирует текст и дополняет элементы, сохраняя абсолютные смещения слов.
fn push_tokens(out: &mut Vec<Item>, text: &str, offset: usize) {
    for token in tokenize(text) {
        match token.kind {
            TokenKind::Word => out.push(Item::Word {
                text: token.text(text).to_string(),
                offset: offset.saturating_add(token.start),
            }),
            TokenKind::Space => out.push(Item::Space),
            TokenKind::Punct => out.push(Item::Punct(token.text(text).to_string())),
        }
    }
}

/// Первый символ первого `Text` в дереве (в глубину); `None`, если текста нет.
fn first_text_char(items: &[RawInline]) -> Option<char> {
    for item in items {
        match item {
            RawInline::Text { text, .. } => {
                if let Some(c) = text.chars().next() {
                    return Some(c);
                }
            }
            RawInline::Span { children, .. } | RawInline::Link { children, .. } => {
                if let Some(c) = first_text_char(children) {
                    return Some(c);
                }
            }
            _ => {}
        }
    }
    None
}

/// Элемент [`Piece`] для `sentence_ends`: перенос считается пробелом, спан — атомом.
fn item_piece(item: &Item) -> Piece<'_> {
    match item {
        Item::Word { text, .. } => Piece::Word(text),
        Item::Space | Item::Break => Piece::Space,
        Item::Punct(text) => Piece::Punct(text),
        Item::Span { first, .. } => Piece::Atom { first: *first },
        Item::Math(_) | Item::Code(_) => Piece::Atom { first: None },
    }
}

/// Убирает пробельные элементы по краям предложения; пробелы между предложениями не хранятся.
fn trim_spaces(items: &[Item]) -> &[Item] {
    let start = items
        .iter()
        .position(|item| !matches!(item, Item::Space))
        .unwrap_or(items.len());
    let end = items
        .iter()
        .rposition(|item| !matches!(item, Item::Space))
        .map_or(start, |i| i.saturating_add(1));
    items.get(start..end).unwrap_or(&[])
}

/// Понижает элементы предложения в [`Inline`], раздавая `tid` словам в порядке документа.
fn lower_items(
    cx: &mut Cx<'_>,
    items: &[Item],
    sid: &str,
    word_index: &mut u32,
    lang: &str,
    in_entry: bool,
    out: &mut Vec<Inline>,
) {
    for item in items {
        match item {
            Item::Word { text, offset } => {
                let tid = format!("{sid}.w{word_index}");
                *word_index = word_index.saturating_add(1);
                let entry = lookup(cx, text, *offset, lang, in_entry);
                out.push(Inline::Word {
                    tid,
                    text: text.clone(),
                    t: None,
                    entry,
                });
            }
            Item::Space => {
                if !matches!(out.last(), Some(Inline::Space {})) {
                    out.push(Inline::Space {});
                }
            }
            Item::Punct(text) => out.push(Inline::Punct { text: text.clone() }),
            Item::Break => out.push(Inline::Break {}),
            Item::Span {
                attrs, children, ..
            } => {
                let child_lang = attrs.lang.as_deref().unwrap_or(lang);
                let child_in_entry = in_entry || attrs.entry.is_some();
                let mut child_out = Vec::new();
                lower_items(
                    cx,
                    children,
                    sid,
                    word_index,
                    child_lang,
                    child_in_entry,
                    &mut child_out,
                );
                out.push(Inline::Span {
                    entry: attrs.entry.clone(),
                    rule: attrs.rule.clone(),
                    hl: attrs.hl,
                    style: attrs.style.clone(),
                    lang: attrs.lang.clone(),
                    say: attrs.say.clone(),
                    note: attrs.note.clone(),
                    children: child_out,
                });
            }
            Item::Math(latex) => out.push(Inline::Math {
                latex: latex.clone(),
            }),
            Item::Code(text) => out.push(Inline::Code { text: text.clone() }),
        }
    }
}

/// Ищет неразмеченное слово в словаре; внутри спана с `w|p|t|f` ссылки нет.
///
/// Предупреждение выдаётся один раз на нормализованную форму за урок.
fn lookup(
    cx: &mut Cx<'_>,
    text: &str,
    offset: usize,
    lang: &str,
    in_entry: bool,
) -> Option<EntryRef> {
    if in_entry || !text.chars().any(char::is_alphabetic) {
        return None;
    }
    let normalized = normalize(text);
    match cx.lex.lookup_word(lang, &normalized) {
        WordLookup::Found(entry) => Some(entry),
        WordLookup::Ambiguous(ids) => {
            if cx.warned_words.insert(normalized.clone()) {
                cx.diags.push(cx.idx.diag(
                    offset,
                    DiagnosticKind::AmbiguousWord {
                        word: normalized,
                        ids,
                    },
                ));
            }
            None
        }
        WordLookup::Missing => {
            if cx.warned_words.insert(normalized.clone()) {
                cx.diags.push(cx.idx.diag(
                    offset,
                    DiagnosticKind::WordNotInLexicon { word: normalized },
                ));
            }
            None
        }
    }
}

/// Проверяет, что каждый спан на любой глубине не рассекает слово.
fn check_span_boundaries(cx: &mut Cx<'_>, raws: &[RawInline]) {
    for raw in raws {
        match raw {
            RawInline::Span {
                children, range, ..
            } => {
                let before = cx
                    .source
                    .get(..range.start)
                    .and_then(|s| s.chars().next_back());
                let after = cx.source.get(range.end..).and_then(|s| s.chars().next());
                if before.is_some_and(char::is_alphanumeric)
                    || after.is_some_and(char::is_alphanumeric)
                {
                    cx.diags
                        .push(cx.idx.diag(range.start, DiagnosticKind::SpanSplitsWord));
                }
                check_span_boundaries(cx, children);
            }
            RawInline::Link { children, .. } => check_span_boundaries(cx, children),
            _ => {}
        }
    }
}

/// Внешний адрес медиа: абсолютный путь или схема `[A-Za-z][A-Za-z0-9+.-]*:` (ADR-21).
fn is_external(src: &str) -> bool {
    if src.starts_with('/') || src.starts_with('\\') {
        return true;
    }
    src.find(':').is_some_and(|pos| {
        src.get(..pos).is_some_and(|scheme| {
            scheme
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphabetic)
                && scheme
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-'))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markup::{
        Diagnostic, LessonContext, ParsedLesson, Pos, Severity, parse_lesson, parse_yaml,
    };
    use crate::model::{EntryKind, Highlight, LexiconEntry, QuizItem, Rule, TextStyle};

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

    fn parse(body: &str) -> Result<ParsedLesson, Vec<Diagnostic>> {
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

    fn lesson(body: &str) -> ParsedLesson {
        parse(body).unwrap()
    }

    fn first_block(body: &str) -> Block {
        lesson(body)
            .lesson
            .blocks
            .into_iter()
            .next()
            .expect("block")
    }

    fn reading(body: &str) -> Option<(String, Option<AudioRef>, bool, Vec<Sentence>)> {
        match first_block(body) {
            Block::Reading {
                lang,
                audio,
                shadowing,
                sentences,
            } => Some((lang, audio, shadowing, sentences)),
            _ => None,
        }
    }

    fn reading_blocks(body: &str) -> Vec<Block> {
        lesson(body)
            .lesson
            .blocks
            .into_iter()
            .filter(|block| matches!(block, Block::Reading { .. }))
            .collect()
    }

    fn errors(body: &str) -> Vec<(&'static str, u32, u32)> {
        match parse(body) {
            Ok(_) => Vec::new(),
            Err(diags) => diags
                .iter()
                .filter(|d| d.severity() == Severity::Error)
                .map(|d| (d.kind.code(), d.pos.line, d.pos.col))
                .collect(),
        }
    }

    fn warnings(body: &str) -> Vec<Diagnostic> {
        lesson(body).warnings
    }

    fn entry_ref(kind: EntryKind, id: &str) -> EntryRef {
        EntryRef {
            kind,
            uid: format!("org.example.test/{id}"),
        }
    }

    fn word(tid: &str, text: &str) -> Inline {
        Inline::Word {
            tid: tid.into(),
            text: text.into(),
            t: None,
            entry: None,
        }
    }

    fn span(
        entry: Option<EntryRef>,
        hl: Option<Highlight>,
        style: Vec<TextStyle>,
        children: Vec<Inline>,
    ) -> Inline {
        Inline::Span {
            entry,
            rule: None,
            hl,
            style,
            lang: None,
            say: None,
            note: None,
            children,
        }
    }

    fn space() -> Inline {
        Inline::Space {}
    }

    fn punct(text: &str) -> Inline {
        Inline::Punct { text: text.into() }
    }

    /// Текст инлайнов: слово/знак как есть, пробел — `" "` (инвариант §1.2).
    fn inline_text(inlines: &[Inline]) -> String {
        let mut out = String::new();
        for inline in inlines {
            match inline {
                Inline::Text { text }
                | Inline::Word { text, .. }
                | Inline::Punct { text }
                | Inline::Code { text } => out.push_str(text),
                Inline::Space {} => out.push(' '),
                Inline::Break {} => {}
                Inline::Span { children, .. } | Inline::Link { children, .. } => {
                    out.push_str(&inline_text(children));
                }
                Inline::Math { latex } => out.push_str(latex),
                Inline::Image { alt, .. } => out.push_str(alt),
            }
        }
        out
    }

    #[test]
    fn section_1_2_example_builds_exact_ast() {
        let body = "::: reading {audio=audio/story.wav lang=en}\n\
The [knight]{w=knight hl=blue} drew his [sword]{w=sword} and said:\n\
\"[I will never give up]{p=never-give-up style=i}!\"\n\
:::\n";
        let expected = Block::Reading {
            lang: "en".into(),
            audio: Some(AudioRef {
                src: "audio/story.wav".into(),
                duration: 0.0,
            }),
            shadowing: false,
            sentences: vec![Sentence {
                id: "s0".into(),
                t: None,
                paragraph: false,
                inlines: vec![
                    word("s0.w0", "The"),
                    space(),
                    span(
                        Some(entry_ref(EntryKind::Word, "knight")),
                        Some(Highlight::Blue),
                        Vec::new(),
                        vec![word("s0.w1", "knight")],
                    ),
                    space(),
                    word("s0.w2", "drew"),
                    space(),
                    word("s0.w3", "his"),
                    space(),
                    span(
                        Some(entry_ref(EntryKind::Word, "sword")),
                        None,
                        Vec::new(),
                        vec![word("s0.w4", "sword")],
                    ),
                    space(),
                    word("s0.w5", "and"),
                    space(),
                    word("s0.w6", "said"),
                    punct(":"),
                    space(),
                    punct("\""),
                    span(
                        Some(entry_ref(EntryKind::Phrase, "never-give-up")),
                        None,
                        vec![TextStyle::I],
                        vec![
                            word("s0.w7", "I"),
                            space(),
                            word("s0.w8", "will"),
                            space(),
                            word("s0.w9", "never"),
                            space(),
                            word("s0.w10", "give"),
                            space(),
                            word("s0.w11", "up"),
                        ],
                    ),
                    punct("!\""),
                ],
            }],
        };
        assert_eq!(first_block(body), expected);

        let lesson = lesson(body);
        let missing: Vec<&str> = lesson
            .warnings
            .iter()
            .filter_map(|d| match &d.kind {
                DiagnosticKind::WordNotInLexicon { word } => Some(word.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(missing, vec!["the", "drew", "his", "and", "said"]);
        assert_eq!(lesson.media.len(), 1);
        assert_eq!(lesson.media[0].path, "audio/story.wav");
        assert_eq!(lesson.media[0].kind, MediaKind::Audio);
        assert_eq!(lesson.media[0].pos, Pos { line: 5, col: 14 });
    }

    #[test]
    fn sentence_ids_are_lesson_wide_across_reading_blocks() {
        let body = "::: reading\nHello. Bye.\n:::\n\n::: reading\nHi.\n:::\n";
        let blocks = reading_blocks(body);
        let ids: Vec<Vec<&str>> = blocks
            .iter()
            .map(|block| match block {
                Block::Reading { sentences, .. } => {
                    sentences.iter().map(|s| s.id.as_str()).collect()
                }
                _ => Vec::new(),
            })
            .collect();
        assert_eq!(ids, vec![vec!["s0", "s1"], vec!["s2"]]);
    }

    #[test]
    fn paragraph_flag_marks_first_sentence_of_new_paragraph() {
        let body = "::: reading\nOne.\n\nTwo.\n:::\n";
        let (_, _, _, sentences) = reading(body).expect("reading");
        let flags: Vec<bool> = sentences.iter().map(|s| s.paragraph).collect();
        assert_eq!(flags, vec![false, true]);
        let ids: Vec<&str> = sentences.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, vec!["s0", "s1"]);
    }

    #[test]
    fn abbreviation_keeps_one_sentence() {
        let body = "::: reading\nMr. Smith came.\n:::\n";
        let (_, _, _, sentences) = reading(body).expect("reading");
        assert_eq!(sentences.len(), 1);
        let words: Vec<&str> = sentences
            .first()
            .expect("sentence")
            .inlines
            .iter()
            .filter_map(|i| match i {
                Inline::Word { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(words, vec!["Mr", "Smith", "came"]);
    }

    #[test]
    fn span_is_atomic_for_sentence_splitting() {
        let body = "::: reading\n[Stop. Go]{note=\"x\"} now.\n:::\n";
        let (_, _, _, sentences) = reading(body).expect("reading");
        assert_eq!(sentences.len(), 1);
        let inlines = &sentences[0].inlines;
        assert!(matches!(inlines.first(), Some(Inline::Span { .. })));
        assert_eq!(inline_text(inlines), "Stop. Go now.");
    }

    #[test]
    fn words_inside_entry_spans_have_no_lookup() {
        let body = "::: reading\n[knight]{w=knight} [never give up]{p=never-give-up}\n:::\n";
        let (_, _, _, sentences) = reading(body).expect("reading");
        let inlines = &sentences[0].inlines;
        let spans: Vec<&Inline> = inlines
            .iter()
            .filter(|i| matches!(i, Inline::Span { .. }))
            .collect();
        assert_eq!(spans.len(), 2);
        for span in &spans {
            let Inline::Span {
                entry, children, ..
            } = span
            else {
                continue;
            };
            assert!(entry.is_some());
            for child in children {
                if let Inline::Word { entry, .. } = child {
                    assert_eq!(*entry, None);
                }
            }
        }
    }

    #[test]
    fn unmarked_knight_is_found_in_lexicon() {
        let body = "::: reading\nI saw a knight.\n:::\n";
        let (_, _, _, sentences) = reading(body).expect("reading");
        let knight = sentences[0]
            .inlines
            .iter()
            .find_map(|i| match i {
                Inline::Word { text, entry, .. } if text == "knight" => Some(entry.clone()),
                _ => None,
            })
            .expect("knight word");
        assert_eq!(knight, Some(entry_ref(EntryKind::Word, "knight")));
    }

    #[test]
    fn ambiguous_lead_warns_once() {
        let body = "::: reading\nlead lead.\n:::\n";
        let warnings = warnings(body);
        let ambiguous: Vec<(&str, &[String])> = warnings
            .iter()
            .filter_map(|d| match &d.kind {
                DiagnosticKind::AmbiguousWord { word, ids } => {
                    Some((word.as_str(), ids.as_slice()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(ambiguous.len(), 1);
        assert_eq!(ambiguous[0].0, "lead");
        assert_eq!(ambiguous[0].1, ["lead-verb", "lead-metal"]);
    }

    #[test]
    fn missing_word_warns_once_per_normalized_form() {
        let body = "::: reading\nthe the.\n:::\n";
        let warnings = warnings(body);
        let missing: Vec<&str> = warnings
            .iter()
            .filter_map(|d| match &d.kind {
                DiagnosticKind::WordNotInLexicon { word } => Some(word.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(missing, vec!["the"]);
    }

    #[test]
    fn numbers_are_not_looked_up() {
        let body = "::: reading\n3.14\n:::\n";
        let (_, _, _, sentences) = reading(body).expect("reading");
        assert_eq!(sentences.len(), 1);
        let (text, entry) = sentences[0]
            .inlines
            .iter()
            .find_map(|i| match i {
                Inline::Word { text, entry, .. } => Some((text.as_str(), entry.clone())),
                _ => None,
            })
            .expect("word");
        assert_eq!(text, "3.14");
        assert_eq!(entry, None);
        assert!(warnings(body).is_empty());
    }

    #[test]
    fn span_splitting_word_is_error() {
        let body = "::: reading\n[kn]{rule=silent-kn}ight\n\n**K**night\n:::\n";
        let errors = errors(body);
        assert_eq!(
            errors,
            vec![
                ("markup.span_splits_word", 6, 1),
                ("markup.span_splits_word", 8, 1),
            ]
        );
    }

    #[test]
    fn audio_reference_and_media_entry() {
        let body = "::: reading {audio=audio/story.wav}\nHello.\n:::\n";
        let (_, audio, _, _) = reading(body).expect("reading");
        assert_eq!(
            audio,
            Some(AudioRef {
                src: "audio/story.wav".into(),
                duration: 0.0,
            })
        );
        let lesson = lesson(body);
        assert_eq!(lesson.media.len(), 1);
        assert_eq!(lesson.media[0].path, "audio/story.wav");
        assert_eq!(lesson.media[0].kind, MediaKind::Audio);
        assert_eq!(lesson.media[0].pos, Pos { line: 5, col: 14 });
    }

    #[test]
    fn invalid_shadowing_is_error() {
        let body = "::: reading {shadowing=maybe}\nHello.\n:::\n";
        assert_eq!(errors(body), vec![("markup.invalid_attr_value", 5, 14)]);
    }

    #[test]
    fn lang_must_be_well_formed_bcp47() {
        assert_eq!(
            errors("::: reading {lang=en_US}\nHello.\n:::\n"),
            vec![("markup.invalid_attr_value", 5, 14)]
        );
        assert_eq!(
            errors("[x]{lang=x-foo}\n"),
            vec![("markup.invalid_attr_value", 5, 5)]
        );
        let (lang, ..) = reading("::: reading {lang=zh-Hant-TW}\nHello.\n:::\n").expect("reading");
        assert_eq!(lang, "zh-Hant-TW");
    }

    #[test]
    fn external_audio_is_error() {
        let body = "::: reading {audio=https://example.com/a.mp3}\nHello.\n:::\n";
        assert_eq!(errors(body), vec![("markup.external_media", 5, 14)]);
    }

    #[test]
    fn empty_reading_is_error() {
        let body = "::: reading\n:::\n";
        assert_eq!(errors(body), vec![("markup.empty_container", 5, 1)]);
    }

    #[test]
    fn heading_in_reading_is_content_error() {
        let body = "::: reading\n# Title\n:::\n";
        assert_eq!(
            errors(body),
            vec![
                ("markup.empty_container", 5, 1),
                ("markup.reading_content", 6, 1),
            ]
        );
    }

    #[test]
    fn hard_break_is_break_inline() {
        let body = "::: reading\nLine one\\\nline two.\n:::\n";
        let (_, _, _, sentences) = reading(body).expect("reading");
        assert_eq!(sentences.len(), 1);
        assert!(matches!(sentences[0].inlines[3], Inline::Break {}));
        assert_eq!(inline_text(&sentences[0].inlines), "Line oneline two.");
    }

    #[test]
    fn whitespace_invariant_holds_for_plain_paragraphs() {
        let p1 = "I don't know 3.14 and 1,000.";
        let p2 = "«Привет», rock’n’roll!";
        let p3 = "Emoji 👍🏽 ok.";
        let body = format!("::: reading\n{p1}\n\n{p2}\n\n{p3}\n:::\n");
        let (_, _, _, sentences) = reading(&body).expect("reading");
        let got = sentences
            .iter()
            .map(|s| inline_text(&s.inlines))
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(got, format!("{p1} {p2} {p3}"));
    }
}
