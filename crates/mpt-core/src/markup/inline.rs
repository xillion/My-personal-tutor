//! Промежуточное дерево инлайнов абзаца: события `pulldown-cmark` со спанами `[…]{…}`, уже
//! собранными в дерево. Общий вход для обычного текста (`blocks`) и `reading` (`reading`).

use std::ops::Range;

use crate::model::{EntryRef, Highlight, TextStyle};

/// Разрешённые атрибуты спана — поля `Inline::Span` без `children`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SpanAttrs {
    /// Ссылка `w|p|t|f`, разрешённая по словарю.
    pub(crate) entry: Option<EntryRef>,
    /// Id правила (проверен по словарю).
    pub(crate) rule: Option<String>,
    /// Цвет подсветки.
    pub(crate) hl: Option<Highlight>,
    /// Начертание без повторов, в порядке записи.
    pub(crate) style: Vec<TextStyle>,
    /// Язык фрагмента.
    pub(crate) lang: Option<String>,
    /// Текст для TTS.
    pub(crate) say: Option<String>,
    /// Заметка автора.
    pub(crate) note: Option<String>,
}

/// Инлайн до токенизации.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RawInline {
    /// Текст; соседние `Text`-события слиты. `offset` — смещение первого символа в исходнике.
    Text {
        /// Текст после раскрытия escape и сущностей.
        text: String,
        /// Байтовое смещение в исходнике.
        offset: usize,
    },
    /// Спан `[…]{…}` или выделение `*…*` (`style=[i]`), `**…**` (`[b]`), `~~…~~` (`[s]`).
    Span {
        /// Атрибуты.
        attrs: SpanAttrs,
        /// Содержимое.
        children: Vec<RawInline>,
        /// Диапазон всего спана в исходнике (от `[` до `}` или от первого `*` до последнего).
        range: Range<usize>,
    },
    /// `$…$`.
    Math {
        /// LaTeX без `$`.
        latex: String,
        /// Байтовое смещение.
        offset: usize,
    },
    /// `` `…` ``.
    Code {
        /// Текст.
        text: String,
        /// Байтовое смещение.
        offset: usize,
    },
    /// Ссылка `[…](href)`.
    Link {
        /// Адрес как в исходнике.
        href: String,
        /// Текст ссылки.
        children: Vec<RawInline>,
        /// Байтовое смещение.
        offset: usize,
    },
    /// Картинка `![alt](src)`; `src` проверен на внешний адрес и записан в `media`.
    Image {
        /// Путь как в исходнике.
        src: String,
        /// Альтернативный текст (плоский текст содержимого).
        alt: String,
        /// Байтовое смещение.
        offset: usize,
    },
    /// Мягкий перенос строки.
    SoftBreak,
    /// Жёсткий перенос строки.
    HardBreak,
}
