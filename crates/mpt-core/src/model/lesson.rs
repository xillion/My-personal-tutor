//! Скомпилированный урок `lessons/<id>.json` — AST блоков и инлайнов
//! (`docs/02_COURSE_FORMAT.md` §3.2), и ручные правки таймкодов `timings.override.yaml` (§1.6).
//!
//! Имена полей AST — одно слово (`tid`, `inlines`, `children`), поэтому snake_case пакета
//! совпадает с camelCase IPC и AST можно отдавать фронтенду без переименования.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::common::{EntryRef, LocalizedText, Timing, is_false};
use super::quiz::QuizItem;

/// Скомпилированный урок.
///
/// `quiz` содержит правильные ответы: фронтенду урок отдаётся без этого поля (CLAUDE.md,
/// правило 6; T-301), упражнения — через сессию квиза в виде [`super::quiz::QuizItemView`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompiledLesson {
    /// Id урока.
    pub id: String,
    /// Название.
    pub title: LocalizedText,
    /// Цели урока (из frontmatter).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objectives: Vec<String>,
    /// Блоки в порядке документа.
    pub blocks: Vec<Block>,
    /// Упражнения урока из `quiz.yaml` — с ответами, только для Rust.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quiz: Vec<QuizItem>,
}

/// Блок урока — tagged union по `type`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Block {
    /// Заголовок `#`…`######`.
    Heading {
        /// Уровень 1–6.
        level: u8,
        /// Содержимое.
        inlines: Vec<Inline>,
    },
    /// Абзац.
    Paragraph {
        /// Содержимое.
        inlines: Vec<Inline>,
    },
    /// Список.
    List {
        /// Нумерованный (`1.`) или маркированный (`-`).
        #[serde(default, skip_serializing_if = "is_false")]
        ordered: bool,
        /// Пункты; каждый — последовательность блоков.
        items: Vec<Vec<Block>>,
    },
    /// Таблица GFM.
    Table {
        /// Выравнивание колонок; пусто — по умолчанию.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        align: Vec<ColumnAlign>,
        /// Ячейки строки заголовка.
        head: Vec<Vec<Inline>>,
        /// Строки тела: ячейки → инлайны.
        rows: Vec<Vec<Vec<Inline>>>,
    },
    /// Картинка отдельным блоком.
    Image {
        /// Путь в пакете (`media/<hash>.<ext>`).
        src: String,
        /// Альтернативный текст.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        alt: String,
    },
    /// Текст для чтения (`::: reading`): предложения из токенов, караоке при наличии аудио.
    Reading {
        /// Язык текста, BCP-47.
        lang: String,
        /// Аудио блока.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        audio: Option<AudioRef>,
        /// Режим shadowing: пауза после каждого предложения.
        #[serde(default, skip_serializing_if = "is_false")]
        shadowing: bool,
        /// Предложения; id сквозные по всем `reading` урока (ADR-05).
        sentences: Vec<Sentence>,
    },
    /// Объяснение (`::: theory`).
    Theory {
        /// Вложенные блоки.
        blocks: Vec<Block>,
    },
    /// Выделенный блок (`::: callout`).
    Callout {
        /// Тон.
        tone: CalloutTone,
        /// Вложенные блоки.
        blocks: Vec<Block>,
    },
    /// Блочная формула `$$…$$`.
    MathBlock {
        /// LaTeX; кликабельные части — `\htmlData{t=<entry_id>}{…}` (ADR-04).
        latex: String,
        /// Формула из словаря (`{f=…}` после `$$`).
        #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
        entry: Option<EntryRef>,
    },
    /// Встроенные упражнения урока (`::: practice`).
    Practice {
        /// Id упражнений из `quiz` урока в порядке показа.
        items: Vec<String>,
    },
}

/// Инлайн — tagged union по `type`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Inline {
    /// Простой текст (вне `reading` слова не токенизируются).
    Text {
        /// Текст.
        text: String,
    },
    /// Пробел между токенами `reading`.
    // Структура без полей, а не unit: к unit-варианту serde не применяет `deny_unknown_fields`.
    Space {},
    /// Знак препинания в `reading`.
    Punct {
        /// Знак(и).
        text: String,
    },
    /// Слово-токен `reading`, кликабельно.
    Word {
        /// Стабильный id `s{N}.w{M}`, уникален в уроке (ADR-05).
        tid: String,
        /// Написание как в исходнике.
        text: String,
        /// Таймкод, если у блока есть аудио.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        t: Option<Timing>,
        /// Элемент словаря, найденный компилятором по нормализованной форме неразмеченного
        /// слова. У слов внутри спана с `w|p` ссылка — на спане.
        #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
        entry: Option<EntryRef>,
    },
    /// Размеченный фрагмент `[…]{…}`; спаны вкладываются.
    Span {
        /// Ссылка `w|p|t|f` (не больше одной на спан).
        #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
        entry: Option<EntryRef>,
        /// Id правила из `lexicon.json` для подсветки букв.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rule: Option<String>,
        /// Цвет подсветки.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hl: Option<Highlight>,
        /// Начертание.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        style: Vec<TextStyle>,
        /// Язык фрагмента, BCP-47.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lang: Option<String>,
        /// Текст для TTS, если отличается от написанного.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        say: Option<String>,
        /// Всплывающая заметка автора.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
        /// Содержимое.
        children: Vec<Inline>,
    },
    /// Строчная формула `$…$`.
    Math {
        /// LaTeX; кликабельные части — `\htmlData{t=<entry_id>}{…}` (ADR-04).
        latex: String,
    },
    /// Код `` `…` ``.
    Code {
        /// Текст.
        text: String,
    },
    /// Ссылка.
    Link {
        /// Адрес. Внешние адреса приложение не открывает без родителя (ADR-21, T-302).
        href: String,
        /// Текст ссылки.
        children: Vec<Inline>,
    },
    /// Картинка внутри текста.
    Image {
        /// Путь в пакете.
        src: String,
        /// Альтернативный текст.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        alt: String,
    },
    /// Жёсткий перенос строки.
    // Структура без полей — как `Space`.
    Break {},
}

/// Предложение блока `reading`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Sentence {
    /// Id `s{N}`, сквозной по уроку.
    pub id: String,
    /// Таймкод предложения, если у блока есть аудио.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t: Option<Timing>,
    /// Предложение начинает новый абзац текста `reading` (кроме первого предложения блока, у
    /// которого флаг всегда `false`). ADR-27.
    #[serde(default, skip_serializing_if = "is_false")]
    pub paragraph: bool,
    /// Токены и спаны: не начинаются и не заканчиваются `space` (пробел между предложениями
    /// добавляет рендерер).
    pub inlines: Vec<Inline>,
}

/// Аудио блока `reading` в пакете.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AudioRef {
    /// Путь в пакете (`media/<hash>.m4a`, ADR-12).
    pub src: String,
    /// Длительность, секунды.
    pub duration: f64,
}

/// Цвет подсветки — токен палитры приложения, не hex (ADR-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Highlight {
    /// Синий.
    Blue,
    /// Зелёный.
    Green,
    /// Оранжевый.
    Orange,
    /// Фиолетовый.
    Purple,
    /// Красный.
    Red,
    /// Жёлтый.
    Yellow,
}

/// Начертание спана (`style=b,u`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TextStyle {
    /// Полужирный.
    B,
    /// Курсив.
    I,
    /// Подчёркнутый.
    U,
    /// Зачёркнутый.
    S,
}

/// Тон блока `callout`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CalloutTone {
    /// Информация.
    Info,
    /// Совет.
    Tip,
    /// Предупреждение.
    Warn,
}

/// Выравнивание колонки таблицы.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ColumnAlign {
    /// Без явного выравнивания.
    None,
    /// По левому краю.
    Left,
    /// По центру.
    Center,
    /// По правому краю.
    Right,
}

/// `timings.override.yaml`: ручные таймкоды слов урока (ADR-05). Не перезаписывается
/// `mptc align`. `tid` уникален в уроке, поэтому номер блока не нужен.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TimingsOverride {
    /// Правки.
    pub overrides: Vec<TimingOverride>,
}

/// Одна правка таймкода.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TimingOverride {
    /// Id токена `s{N}.w{M}`.
    pub tid: String,
    /// Начало, секунды.
    pub start: f64,
    /// Конец, секунды.
    pub end: f64,
}
