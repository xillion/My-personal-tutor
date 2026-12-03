//! Диагностики разбора исходников с позицией `line:col` и индекс строк.

use std::fmt;

use crate::model::EntryKind;

/// Позиция в исходном файле: строка и колонка, обе с 1. Колонка — в символах Unicode
/// (скалярных значениях) от начала строки, не в байтах.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pos {
    /// Строка, с 1.
    pub line: u32,
    /// Колонка в символах, с 1.
    pub col: u32,
}

impl fmt::Display for Pos {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.col)
    }
}

/// Серьёзность диагностики.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    /// Ошибка: урок не собирается.
    Error,
    /// Предупреждение: урок собирается.
    Warning,
}

impl Severity {
    /// Стабильное имя: `error` или `warning` (вывод `mptc check`, T-103).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Диагностика: позиция и вид. `Display` — `line:col: code: message`; имя файла добавляет
/// вызывающий (`mptc`, T-103).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{pos}: {code}: {kind}", code = kind.code())]
pub struct Diagnostic {
    /// Позиция начала проблемного фрагмента.
    pub pos: Pos,
    /// Вид.
    pub kind: DiagnosticKind,
}

impl Diagnostic {
    /// Серьёзность (определяется видом).
    #[must_use]
    pub const fn severity(&self) -> Severity {
        self.kind.severity()
    }
}

/// Вид диагностики. Код ([`DiagnosticKind::code`]) стабилен: на него опираются тесты и
/// `mptc check --json` (T-103).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DiagnosticKind {
    /// Вход больше [`super::MAX_SOURCE_BYTES`].
    #[error("source is {size} bytes, max is {max}")]
    TooLarge {
        /// Размер входа, байт.
        size: usize,
        /// Предел, байт.
        max: usize,
    },
    /// `lesson.md` не начинается с frontmatter `---`.
    #[error("lesson.md must start with YAML frontmatter delimited by `---` lines")]
    FrontmatterMissing,
    /// Ошибка YAML или несоответствие типу (`serde-saphyr`).
    #[error("{message}")]
    Yaml {
        /// Сообщение разборщика.
        message: String,
    },
    /// Контейнер `::: kind` не закрыт строкой `:::`.
    #[error("container `{kind}` is not closed with `:::`")]
    UnclosedContainer {
        /// Вид контейнера.
        kind: String,
    },
    /// Строка `:::` без открытого контейнера.
    #[error("`:::` without an open container")]
    StrayContainerClose,
    /// Неизвестный вид контейнера (в том числе `game`, не входящий в формат v1).
    #[error("unknown container `{kind}`")]
    UnknownContainer {
        /// Вид контейнера.
        kind: String,
    },
    /// Контейнер внутри контейнера (в формате v1 не поддерживается).
    #[error("containers cannot be nested")]
    NestedContainer,
    /// Пустой `reading`, `theory` или `callout`.
    #[error("container `{kind}` is empty")]
    EmptyContainer {
        /// Вид контейнера.
        kind: String,
    },
    /// Непустое тело у контейнера, которому оно не положено (`practice`).
    #[error("container `{kind}` must have an empty body")]
    ContainerBodyNotAllowed {
        /// Вид контейнера.
        kind: String,
    },
    /// Синтаксическая ошибка блока атрибутов `{…}`.
    #[error("invalid attributes: {reason}")]
    InvalidAttributes {
        /// Причина.
        reason: String,
    },
    /// Ключ атрибута повторяется.
    #[error("duplicate attribute `{key}`")]
    DuplicateAttribute {
        /// Ключ.
        key: String,
    },
    /// Ключ атрибута не допустим в этом месте.
    #[error("unknown attribute `{key}`")]
    UnknownAttribute {
        /// Ключ.
        key: String,
    },
    /// Недопустимое значение атрибута.
    #[error("invalid value `{value}` for attribute `{key}`")]
    InvalidAttributeValue {
        /// Ключ.
        key: String,
        /// Значение.
        value: String,
    },
    /// На спане больше одного ключа `w|p|t|f`.
    #[error("a span can have at most one of `w`, `p`, `t`, `f`")]
    MultipleEntryRefs,
    /// `]{` без парной `[` на том же уровне.
    #[error("`]{{` without a matching `[`")]
    UnmatchedSpan,
    /// Ссылка на несуществующий элемент словаря.
    #[error("unknown lexicon entry `{id}`")]
    UnknownEntry {
        /// Id элемента.
        id: String,
    },
    /// Ключ ссылки не подходит к типу элемента (`w=` на термин).
    #[error("`{key}={id}` refers to a {kind:?} entry")]
    EntryKindMismatch {
        /// Ключ (`w`, `p`, `t`, `f` или `htmlData`).
        key: String,
        /// Id элемента.
        id: String,
        /// Фактический тип элемента.
        kind: EntryKind,
    },
    /// Ссылка на несуществующее правило.
    #[error("unknown rule `{id}`")]
    UnknownRule {
        /// Id правила.
        id: String,
    },
    /// `practice {items=…}` ссылается на упражнение не из `quiz.yaml` урока.
    #[error("unknown quiz item `{id}`")]
    UnknownQuizItem {
        /// Id упражнения.
        id: String,
    },
    /// `practice` без `items` в уроке без упражнений.
    #[error("practice block has no quiz items")]
    EmptyPractice,
    /// Конструкция Markdown вне подмножества формата v1 (ADR-27).
    #[error("unsupported markdown: {what}")]
    Unsupported {
        /// Что именно.
        what: &'static str,
    },
    /// `$$…$$` не отдельным абзацем.
    #[error("display math `$$…$$` must be a paragraph of its own")]
    DisplayMathInline,
    /// Недопустимое содержимое `reading` (заголовок, список, таблица, картинка, ссылка…).
    #[error("`reading` cannot contain {what}")]
    ReadingContent {
        /// Что именно.
        what: &'static str,
    },
    /// В `reading` спан или выделение начинается или заканчивается внутри слова.
    #[error("in `reading` a span must cover whole words")]
    SpanSplitsWord,
    /// Внешний адрес медиа (`http:`, `data:`, абсолютный путь): курс офлайн (ADR-21).
    #[error("media path must be relative to the lesson: `{src}`")]
    ExternalMedia {
        /// Путь из исходника.
        src: String,
    },
    /// Вложенность спанов, выделений и списков глубже [`super::MAX_NESTING`].
    #[error("nesting is deeper than {max}")]
    TooDeep {
        /// Предел.
        max: usize,
    },
    /// Предупреждение: слово `reading` не найдено в словаре (одно на нормализованную форму
    /// в уроке).
    #[error("word `{word}` is not in the lexicon")]
    WordNotInLexicon {
        /// Нормализованная форма.
        word: String,
    },
    /// Предупреждение: нормализованной форме соответствует несколько слов словаря; ссылка не
    /// ставится (омонимы размечаются явно `[…]{w=…}`).
    #[error("word `{word}` matches several lexicon entries: {}", ids.join(", "))]
    AmbiguousWord {
        /// Нормализованная форма.
        word: String,
        /// Id подходящих элементов в порядке словаря.
        ids: Vec<String>,
    },
}

impl DiagnosticKind {
    /// Стабильный код: `markup.*` или `yaml.invalid`.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::TooLarge { .. } => "markup.too_large",
            Self::FrontmatterMissing => "markup.frontmatter_missing",
            Self::Yaml { .. } => "yaml.invalid",
            Self::UnclosedContainer { .. } => "markup.unclosed_container",
            Self::StrayContainerClose => "markup.stray_container_close",
            Self::UnknownContainer { .. } => "markup.unknown_container",
            Self::NestedContainer => "markup.nested_container",
            Self::EmptyContainer { .. } => "markup.empty_container",
            Self::ContainerBodyNotAllowed { .. } => "markup.container_body",
            Self::InvalidAttributes { .. } => "markup.invalid_attrs",
            Self::DuplicateAttribute { .. } => "markup.duplicate_attr",
            Self::UnknownAttribute { .. } => "markup.unknown_attr",
            Self::InvalidAttributeValue { .. } => "markup.invalid_attr_value",
            Self::MultipleEntryRefs => "markup.multiple_refs",
            Self::UnmatchedSpan => "markup.unmatched_span",
            Self::UnknownEntry { .. } => "markup.unknown_entry",
            Self::EntryKindMismatch { .. } => "markup.ref_kind_mismatch",
            Self::UnknownRule { .. } => "markup.unknown_rule",
            Self::UnknownQuizItem { .. } => "markup.unknown_quiz_item",
            Self::EmptyPractice => "markup.empty_practice",
            Self::Unsupported { .. } => "markup.unsupported",
            Self::DisplayMathInline => "markup.display_math_inline",
            Self::ReadingContent { .. } => "markup.reading_content",
            Self::SpanSplitsWord => "markup.span_splits_word",
            Self::ExternalMedia { .. } => "markup.external_media",
            Self::TooDeep { .. } => "markup.too_deep",
            Self::WordNotInLexicon { .. } => "markup.word_not_in_lexicon",
            Self::AmbiguousWord { .. } => "markup.ambiguous_word",
        }
    }

    /// Серьёзность: предупреждения — `WordNotInLexicon`, `AmbiguousWord`; остальное — ошибки.
    #[must_use]
    pub const fn severity(&self) -> Severity {
        match self {
            Self::WordNotInLexicon { .. } | Self::AmbiguousWord { .. } => Severity::Warning,
            _ => Severity::Error,
        }
    }
}

/// Индекс начал строк: байтовое смещение → [`Pos`]. Переводы строк — `\n`; `\r` перед `\n`
/// входит в предыдущую строку и колонку не сдвигает.
#[derive(Debug, Clone)]
pub(crate) struct LineIndex<'a> {
    /// Исходный текст.
    pub(crate) source: &'a str,
    /// Байтовые смещения начал строк; первое — 0.
    pub(crate) starts: Vec<usize>,
}

impl<'a> LineIndex<'a> {
    /// Строит индекс за один проход.
    pub(crate) fn new(source: &'a str) -> Self {
        let mut starts = vec![0];
        starts.extend(source.match_indices('\n').map(|(i, _)| i + 1));
        Self { source, starts }
    }

    /// Позиция байта `offset`. Смещение за концом текста — позиция конца; смещение не на
    /// границе символа округляется вниз до границы. `O(log строк + длина строки)`.
    pub(crate) fn pos(&self, offset: usize) -> Pos {
        let mut offset = offset.min(self.source.len());
        while !self.source.is_char_boundary(offset) {
            offset -= 1;
        }
        // `starts[0] == 0`, поэтому `partition_point` ≥ 1.
        let line = self
            .starts
            .partition_point(|&s| s <= offset)
            .saturating_sub(1);
        let start = self.starts.get(line).copied().unwrap_or(0);
        let col = self
            .source
            .get(start..offset)
            .map_or(0, |s| s.trim_end_matches('\r').chars().count());
        Pos {
            line: u32::try_from(line + 1).unwrap_or(u32::MAX),
            col: u32::try_from(col + 1).unwrap_or(u32::MAX),
        }
    }

    /// Диагностика в позиции байта `offset`.
    pub(crate) fn diag(&self, offset: usize, kind: DiagnosticKind) -> Diagnostic {
        Diagnostic {
            pos: self.pos(offset),
            kind,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(line: u32, col: u32) -> Pos {
        Pos { line, col }
    }

    #[test]
    fn line_index_counts_lines_and_chars_from_one() {
        let src = "ab\nпри\r\nx";
        let idx = LineIndex::new(src);
        assert_eq!(idx.pos(0), p(1, 1));
        assert_eq!(idx.pos(2), p(1, 3));
        assert_eq!(idx.pos(3), p(2, 1));
        // `и` — третий символ строки, байт 3 + 4.
        assert_eq!(idx.pos(7), p(2, 3));
        // `\r` перед `\n` колонку не сдвигает.
        assert_eq!(idx.pos(9), p(2, 4));
        assert_eq!(idx.pos(11), p(3, 1));
    }

    #[test]
    fn line_index_clamps_offsets() {
        let src = "ж";
        let idx = LineIndex::new(src);
        assert_eq!(idx.pos(1), p(1, 1));
        assert_eq!(idx.pos(100), p(1, 2));
    }

    #[test]
    fn diagnostic_display_is_line_col_code_message() {
        let d = Diagnostic {
            pos: p(3, 7),
            kind: DiagnosticKind::UnknownRule { id: "x".into() },
        };
        assert_eq!(d.to_string(), "3:7: markup.unknown_rule: unknown rule `x`");
        assert_eq!(d.severity(), Severity::Error);
    }
}
