//! Уровень исходника: frontmatter, YAML и разбиение тела урока на секции по контейнерам
//! `::: kind {attrs}` … `:::` (ADR-27 п. 3).

use std::ops::Range;

use serde::de::DeserializeOwned;
use serde_saphyr::{DefaultMessageFormatter, MessageFormatter as _};

use super::MAX_SOURCE_BYTES;
use super::attrs::{Attr, parse_attrs};
use super::diag::{Diagnostic, DiagnosticKind, LineIndex, Pos};

/// Части `lesson.md`: YAML frontmatter и тело (байтовые диапазоны в исходнике).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Frontmatter {
    /// YAML между строками `---` (без самих строк).
    pub(crate) yaml: Range<usize>,
    /// Всё после закрывающей строки `---`.
    pub(crate) body: Range<usize>,
}

/// Находит frontmatter: первая строка ровно `---` (допустимы `\r` и хвостовые пробелы, BOM
/// U+FEFF перед ней), закрывающая — следующая строка ровно `---`. `None` — frontmatter нет или
/// он не закрыт.
pub(crate) fn split_frontmatter(source: &str) -> Option<Frontmatter> {
    // BOM U+FEFF в начале пропускается.
    let bom = "\u{FEFF}";
    let start = if source.starts_with(bom) {
        bom.len()
    } else {
        0
    };
    let limit = source.len();

    // Первая строка — ровно `---`.
    let (first, _, first_next) = next_line(source, start, limit);
    if first != "---" {
        return None;
    }
    let yaml_start = first_next;

    // Ищем первую следующую строку ровно `---`.
    let mut cursor = yaml_start;
    while cursor <= limit {
        let (content, _, next) = next_line(source, cursor, limit);
        if content == "---" {
            return Some(Frontmatter {
                yaml: yaml_start..cursor,
                body: next..limit,
            });
        }
        if next == limit {
            return None;
        }
        cursor = next;
    }
    None
}

/// Разбирает YAML в тип формата курса через `serde-saphyr` с лимитами по умолчанию
/// (`Options::default()` включает `Budget`).
///
/// Ошибка — `DiagnosticKind::Yaml` (сообщение без позиции и сниппета) с позицией из `Error::location()` (строка и колонка
/// относительно `yaml`), без позиции — `1:1`. Вход больше [`super::MAX_SOURCE_BYTES`] —
/// `TooLarge` в `1:1` без разбора.
pub fn parse_yaml<T: DeserializeOwned>(yaml: &str) -> Result<T, Diagnostic> {
    let start = Pos { line: 1, col: 1 };
    if yaml.len() > MAX_SOURCE_BYTES {
        return Err(Diagnostic {
            pos: start,
            kind: DiagnosticKind::TooLarge {
                size: yaml.len(),
                max: MAX_SOURCE_BYTES,
            },
        });
    }
    serde_saphyr::from_str(yaml).map_err(|e| {
        let pos = e.location().map_or(start, |l| Pos {
            line: u32::try_from(l.line()).unwrap_or(u32::MAX).max(1),
            col: u32::try_from(l.column()).unwrap_or(u32::MAX).max(1),
        });
        // Сообщение без «at line…» и сниппета: позицию несёт `Diagnostic::pos` (у frontmatter
        // её сдвигает `parse_lesson`). Управляющие символы экранируются, как в `Error::render`.
        let message = DefaultMessageFormatter
            .format_message(e.without_snippet())
            .escape_debug()
            .to_string();
        Diagnostic {
            pos,
            kind: DiagnosticKind::Yaml { message },
        }
    })
}

/// Вид контейнера формата v1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ContainerKind {
    /// `::: reading`.
    Reading,
    /// `::: theory`.
    Theory,
    /// `::: callout`.
    Callout,
    /// `::: practice`.
    Practice,
}

/// Секция тела урока.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Section {
    /// Обычный Markdown между контейнерами (может быть пустым или пробельным).
    Markdown {
        /// Байтовый диапазон в исходнике.
        range: Range<usize>,
    },
    /// Контейнер.
    Container {
        /// Вид.
        kind: ContainerKind,
        /// Атрибуты из строки открытия (пусто, если `{…}` нет).
        attrs: Vec<Attr>,
        /// Тело между строками открытия и закрытия.
        body: Range<usize>,
        /// Смещение первого `:` строки открытия.
        offset: usize,
    },
}

/// Делит тело урока (`body` — диапазон в `source`) на секции.
///
/// Строка открытия: с колонки 1 `:::`, пробелы, вид `[a-z]+`, необязательно пробелы и `{…}`,
/// хвостовые пробелы. Строка закрытия: `:::` и хвостовые пробелы. Ошибки (собираются все,
/// разбор продолжается): `UnknownContainer`, `NestedContainer`, `UnclosedContainer`,
/// `StrayContainerClose`, ошибки атрибутов. Сложность — линейная.
pub(crate) fn scan_sections(
    source: &str,
    body: Range<usize>,
    idx: &LineIndex<'_>,
) -> (Vec<Section>, Vec<Diagnostic>) {
    let mut sections = Vec::new();
    let mut diags = Vec::new();
    let limit = body.end.min(source.len());

    let mut md_start = body.start.min(limit);
    let mut cursor = md_start;
    let mut depth = 0usize;
    let mut open: Option<Open> = None;

    while cursor < limit {
        let line_start = cursor;
        let (content, _, next) = next_line(source, line_start, limit);

        if is_opening(content) {
            if depth == 0 {
                if line_start > md_start {
                    sections.push(Section::Markdown {
                        range: md_start..line_start,
                    });
                }
                let opening = parse_opening(content, line_start, idx);
                let skipped = opening.kind.is_none() || !opening.diags.is_empty();
                diags.extend(opening.diags);
                open = Some(Open {
                    kind: opening.kind,
                    kind_str: opening.kind_str,
                    attrs: opening.attrs,
                    offset: line_start,
                    body_start: next,
                    skipped,
                });
                depth = 1;
                md_start = next;
            } else {
                diags.push(idx.diag(line_start, DiagnosticKind::NestedContainer));
                depth += 1;
                if let Some(o) = open.as_mut() {
                    o.skipped = true;
                }
            }
        } else if is_closing(content) {
            if depth == 0 {
                diags.push(idx.diag(line_start, DiagnosticKind::StrayContainerClose));
                if line_start > md_start {
                    sections.push(Section::Markdown {
                        range: md_start..line_start,
                    });
                }
                md_start = next;
            } else {
                depth -= 1;
                if depth == 0 {
                    if let Some(o) = open.take()
                        && !o.skipped
                        && let Some(kind) = o.kind
                    {
                        sections.push(Section::Container {
                            kind,
                            attrs: o.attrs,
                            body: o.body_start..line_start,
                            offset: o.offset,
                        });
                    }
                    md_start = next;
                }
            }
        }
        // Иначе — обычная строка: Markdown (на глубине 0) или тело контейнера.

        cursor = next;
    }

    if depth > 0 {
        if let Some(o) = &open {
            diags.push(idx.diag(
                o.offset,
                DiagnosticKind::UnclosedContainer {
                    kind: o.kind_str.clone(),
                },
            ));
        }
    } else if md_start < limit {
        sections.push(Section::Markdown {
            range: md_start..limit,
        });
    }

    // Диагностики — в порядке документа: незакрытый контейнер позиционируется строкой открытия.
    diags.sort_by_key(|d| d.pos);
    (sections, diags)
}

/// Состояние открытого контейнера верхнего уровня.
struct Open {
    /// Распознанный вид (`None` — неизвестный; такой контейнер пропускается).
    kind: Option<ContainerKind>,
    /// Строка вида для диагностик (`UnclosedContainer`).
    kind_str: String,
    /// Атрибуты строки открытия.
    attrs: Vec<Attr>,
    /// Смещение первого `:` строки открытия.
    offset: usize,
    /// Начало строки после открытия (начало тела).
    body_start: usize,
    /// Контейнер не даёт `Section` (ошибка открытия или вложенность).
    skipped: bool,
}

/// Результат разбора строки открытия.
struct Opening {
    /// Распознанный вид (`None` — неизвестный/пустой).
    kind: Option<ContainerKind>,
    /// Строка вида.
    kind_str: String,
    /// Атрибуты.
    attrs: Vec<Attr>,
    /// Диагностики строки (могут быть пустыми).
    diags: Vec<Diagnostic>,
}

/// Разбирает строку открытия контейнера (`content` — содержимое строки без `\n`/`\r`).
fn parse_opening(content: &str, line_start: usize, idx: &LineIndex<'_>) -> Opening {
    let bytes = content.as_bytes();
    let mut diags = Vec::new();

    // После `:::` пропускаем ведущие пробелы/табы.
    let mut p = 3;
    while let Some(&c) = bytes.get(p) {
        if c == b' ' || c == b'\t' {
            p += 1;
        } else {
            break;
        }
    }

    // Вид — наибольший префикс из `[A-Za-z0-9_-]`.
    let kind_start = p;
    while let Some(&c) = bytes.get(p) {
        if c.is_ascii_alphanumeric() || c == b'-' || c == b'_' {
            p += 1;
        } else {
            break;
        }
    }
    let kind_str = content.get(kind_start..p).unwrap_or("").to_string();

    // Пустой вид (`::::`, `::: {x=1}`) — неизвестный контейнер в начале строки.
    if kind_str.is_empty() {
        diags.push(idx.diag(
            line_start,
            DiagnosticKind::UnknownContainer {
                kind: String::new(),
            },
        ));
        return Opening {
            kind: None,
            kind_str,
            attrs: Vec::new(),
            diags,
        };
    }

    // Неизвестный вид (включая `game`) — неизвестный контейнер у начала вида.
    let kind = match kind_str.as_str() {
        "reading" => Some(ContainerKind::Reading),
        "theory" => Some(ContainerKind::Theory),
        "callout" => Some(ContainerKind::Callout),
        "practice" => Some(ContainerKind::Practice),
        _ => None,
    };
    let Some(kind) = kind else {
        diags.push(idx.diag(
            line_start + kind_start,
            DiagnosticKind::UnknownContainer {
                kind: kind_str.clone(),
            },
        ));
        return Opening {
            kind: None,
            kind_str,
            attrs: Vec::new(),
            diags,
        };
    };

    // Пробелы/табы после вида.
    while let Some(&c) = bytes.get(p) {
        if c == b' ' || c == b'\t' {
            p += 1;
        } else {
            break;
        }
    }

    // Конец строки — контейнер без атрибутов.
    if p == bytes.len() {
        return Opening {
            kind: Some(kind),
            kind_str,
            attrs: Vec::new(),
            diags,
        };
    }

    // Блок атрибутов `{…}`.
    if bytes.get(p) == Some(&b'{') {
        let attr_text = content.get(p..).unwrap_or("");
        match parse_attrs(attr_text, line_start + p, idx) {
            Ok((attrs, consumed)) => {
                p += consumed;
                while let Some(&c) = bytes.get(p) {
                    if c == b' ' || c == b'\t' {
                        p += 1;
                    } else {
                        break;
                    }
                }
                if p != bytes.len() {
                    diags.push(idx.diag(
                        line_start + p,
                        DiagnosticKind::InvalidAttributes {
                            reason: "unexpected text after attributes".into(),
                        },
                    ));
                }
                return Opening {
                    kind: Some(kind),
                    kind_str,
                    attrs,
                    diags,
                };
            }
            Err(d) => {
                diags.push(d);
                return Opening {
                    kind: Some(kind),
                    kind_str,
                    attrs: Vec::new(),
                    diags,
                };
            }
        }
    }

    // Иной текст после вида.
    diags.push(idx.diag(
        line_start + p,
        DiagnosticKind::InvalidAttributes {
            reason: "unexpected text after container kind".into(),
        },
    ));
    Opening {
        kind: Some(kind),
        kind_str,
        attrs: Vec::new(),
        diags,
    }
}

/// Разбирает строку от `start` до `limit`: содержимое (без `\n` и одного хвостового `\r`),
/// конец содержимого и начало следующей строки (`limit` — если строка последняя). `start` —
/// граница символа, не больше `limit`.
fn next_line(source: &str, start: usize, limit: usize) -> (&str, usize, usize) {
    let raw = source
        .get(start..limit)
        .and_then(|s| s.find('\n'))
        .map_or(limit, |i| start + i);
    let mut end = raw;
    if end > start && source.as_bytes().get(end - 1) == Some(&b'\r') {
        end -= 1;
    }
    let next = if raw < limit { raw + 1 } else { limit };
    (source.get(start..end).unwrap_or(""), end, next)
}

/// Строка `content` открывает контейнер: с колонки 1 `:::`, хвост после `:::` (с отброшенными
/// краевыми пробелами/табами) непуст.
fn is_opening(content: &str) -> bool {
    content
        .strip_prefix(":::")
        .is_some_and(|rest| !rest.trim_matches([' ', '\t']).is_empty())
}

/// Строка `content` закрывает контейнер: ровно `:::` (с отброшенными хвостовыми пробелами/табами
/// и `\r`).
fn is_closing(content: &str) -> bool {
    content.trim_end_matches([' ', '\t', '\r']) == ":::"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::LessonFrontmatter;

    fn p(line: u32, col: u32) -> Pos {
        Pos { line, col }
    }

    /// Сканирует `source` целиком как тело (без frontmatter).
    fn scan(source: &str) -> (Vec<Section>, Vec<Diagnostic>) {
        let idx = LineIndex::new(source);
        scan_sections(source, 0..source.len(), &idx)
    }

    /// Удобочитаемое описание секций (вид, атрибуты, текст тела/Markdown) для проверок.
    fn describe(source: &str, sections: &[Section]) -> Vec<String> {
        sections
            .iter()
            .map(|s| match s {
                Section::Markdown { range } => {
                    format!("md={:?}", source.get(range.clone()).unwrap_or(""))
                }
                Section::Container {
                    kind, attrs, body, ..
                } => {
                    let a: Vec<String> = attrs
                        .iter()
                        .map(|x| format!("{}={}", x.key, x.value))
                        .collect();
                    format!(
                        "{kind:?}[{}]={:?}",
                        a.join(" "),
                        source.get(body.clone()).unwrap_or("")
                    )
                }
            })
            .collect()
    }

    fn codes(diags: &[Diagnostic]) -> Vec<(u32, u32, &str)> {
        diags
            .iter()
            .map(|d| (d.pos.line, d.pos.col, d.kind.code()))
            .collect()
    }

    // ---- split_frontmatter ----

    #[test]
    fn split_frontmatter_reads_yaml_and_body_ranges() {
        let fm = split_frontmatter("---\nid: a\n---\nBody").unwrap();
        assert_eq!(fm.yaml, 4..10);
        assert_eq!(fm.body, 14..18);
    }

    #[test]
    fn split_frontmatter_skips_bom_and_handles_crlf() {
        let fm = split_frontmatter("\u{FEFF}---\r\nid: a\r\n---\r\n").unwrap();
        assert_eq!(fm.yaml, 8..15);
        assert_eq!(fm.body, 20..20);
    }

    #[test]
    fn split_frontmatter_empty_yaml_and_body() {
        let fm = split_frontmatter("---\n---\n").unwrap();
        assert_eq!(fm.yaml, 4..4);
        assert_eq!(fm.body, 8..8);
    }

    #[test]
    fn split_frontmatter_none_without_closing_line() {
        assert_eq!(split_frontmatter("---\nid: a\n"), None);
    }

    #[test]
    fn split_frontmatter_none_without_opening_line() {
        assert_eq!(split_frontmatter("# Title"), None);
    }

    // ---- scan_sections ----

    #[test]
    fn scan_splits_markdown_and_reading_container() {
        let src = "Intro\n::: reading {lang=en}\nText.\n:::\nOutro\n";
        let (sections, diags) = scan(src);
        assert!(diags.is_empty());
        assert_eq!(
            sections,
            vec![
                Section::Markdown { range: 0..6 },
                Section::Container {
                    kind: ContainerKind::Reading,
                    attrs: vec![Attr {
                        key: "lang".into(),
                        value: "en".into(),
                        offset: 19,
                    }],
                    body: 28..34,
                    offset: 6,
                },
                Section::Markdown { range: 38..44 },
            ]
        );
    }

    #[test]
    fn scan_two_containers_with_markdown_between() {
        let src = "::: reading\nA\n:::\nMid\n::: theory\nB\n:::\n";
        let (sections, diags) = scan(src);
        assert!(diags.is_empty());
        assert_eq!(
            describe(src, &sections),
            vec![
                "Reading[]=\"A\\n\"".to_string(),
                "md=\"Mid\\n\"".to_string(),
                "Theory[]=\"B\\n\"".to_string(),
            ]
        );
    }

    #[test]
    fn scan_nested_container_reports_one_error_and_no_sections() {
        let src = "::: theory\n::: callout\nx\n:::\n:::\n";
        let (sections, diags) = scan(src);
        assert!(sections.is_empty());
        assert_eq!(codes(&diags), vec![(2, 1, "markup.nested_container")]);
    }

    #[test]
    fn scan_unknown_game_container_is_skipped() {
        let src = "::: game {id=robot}\nx\n:::\n";
        let (sections, diags) = scan(src);
        assert!(sections.is_empty());
        assert_eq!(codes(&diags), vec![(1, 5, "markup.unknown_container")]);
        assert!(matches!(
            &diags[0].kind,
            DiagnosticKind::UnknownContainer { kind } if kind == "game"
        ));
    }

    #[test]
    fn scan_stray_close_drops_line_and_splits_markdown() {
        let src = "a\n:::\nb\n";
        let (sections, diags) = scan(src);
        assert_eq!(codes(&diags), vec![(2, 1, "markup.stray_container_close")]);
        assert_eq!(
            sections,
            vec![
                Section::Markdown { range: 0..2 },
                Section::Markdown { range: 6..8 },
            ]
        );
    }

    #[test]
    fn scan_unclosed_container_reports_at_opening_line() {
        let src = "::: reading\nText\n";
        let (sections, diags) = scan(src);
        assert!(sections.is_empty());
        assert_eq!(codes(&diags), vec![(1, 1, "markup.unclosed_container")]);
        assert!(matches!(
            &diags[0].kind,
            DiagnosticKind::UnclosedContainer { kind } if kind == "reading"
        ));
    }

    #[test]
    fn scan_crlf_container_is_recognized() {
        let src = "::: reading {lang=en}\r\nText.\r\n:::\r\nOutro\r\n";
        let (sections, diags) = scan(src);
        assert!(diags.is_empty());
        assert_eq!(
            describe(src, &sections),
            vec![
                "Reading[lang=en]=\"Text.\\r\\n\"".to_string(),
                "md=\"Outro\\r\\n\"".to_string(),
            ]
        );
    }

    #[test]
    fn scan_reports_empty_kind_and_invalid_attrs() {
        // Пустой вид (`::::`) — `UnknownContainer` в начале строки; контейнер закрыт.
        let empty = "::::\n:::\n";
        let (sections, diags) = scan(empty);
        assert!(sections.is_empty());
        assert_eq!(codes(&diags), vec![(1, 1, "markup.unknown_container")]);

        // Незакрытый блок атрибутов: ошибка в конце строки (где ожидалась `}`).
        let bad = "::: reading {a=1\nx\n:::\n";
        let (sections, diags) = scan(bad);
        assert!(sections.is_empty());
        assert_eq!(codes(&diags), vec![(1, 17, "markup.invalid_attrs")]);
    }

    #[test]
    fn scan_reports_unexpected_text_after_kind_and_attributes() {
        let (_, diags) = scan("::: reading foo\nx\n:::\n");
        assert_eq!(codes(&diags), vec![(1, 13, "markup.invalid_attrs")]);
        assert!(matches!(
            &diags[0].kind,
            DiagnosticKind::InvalidAttributes { reason } if reason == "unexpected text after container kind"
        ));

        let (_, diags) = scan("::: reading {a=1} foo\nx\n:::\n");
        assert_eq!(codes(&diags), vec![(1, 19, "markup.invalid_attrs")]);
        assert!(matches!(
            &diags[0].kind,
            DiagnosticKind::InvalidAttributes { reason } if reason == "unexpected text after attributes"
        ));
    }

    // ---- parse_yaml (существующие тесты) ----

    #[test]
    fn parse_yaml_reads_frontmatter() {
        let f: LessonFrontmatter = parse_yaml("id: knight\ntitle: { ru: Рыцарь }\n").unwrap();
        assert_eq!(f.id, "knight");
    }

    #[test]
    fn parse_yaml_reports_unknown_field_with_position() {
        let err = parse_yaml::<LessonFrontmatter>("id: knight\ntitle: { ru: x }\nextra: 1\n")
            .unwrap_err();
        assert_eq!(err.kind.code(), "yaml.invalid");
        assert_eq!(err.pos.line, 3, "{err}");
        assert!(!err.to_string().contains("at line"), "{err}");
    }

    proptest::proptest! {
        #[test]
        fn frontmatter_and_sections_do_not_panic_on_any_string(s in proptest::prelude::any::<String>()) {
            if let Some(fm) = split_frontmatter(&s) {
                proptest::prop_assert!(fm.yaml.start <= fm.yaml.end);
                proptest::prop_assert!(fm.yaml.end <= fm.body.start);
                proptest::prop_assert!(fm.body.end <= s.len());
            }

            let idx = LineIndex::new(&s);
            let (sections, _diags) = scan_sections(&s, 0..s.len(), &idx);
            let mut prev_end = 0usize;
            for section in &sections {
                let (start, end) = match section {
                    Section::Markdown { range } => (range.start, range.end),
                    Section::Container { body, .. } => (body.start, body.end),
                };
                proptest::prop_assert!(start <= end);
                proptest::prop_assert!(end <= s.len());
                proptest::prop_assert!(start >= prev_end);
                prev_end = end;
            }
        }
    }
}
