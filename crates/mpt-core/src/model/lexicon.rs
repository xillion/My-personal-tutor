//! Словарь курса: элементы `lexicon/*.yaml`, правила `lexicon/rules.yaml` и `lexicon.json`
//! пакета (`docs/02_COURSE_FORMAT.md` §1.3, ADR-06, ADR-07).
//!
//! Один и тот же тип описывает элемент и в исходниках, и в пакете: компилятор лишь заменяет
//! пути `audio`/`image` на `media/<hash>.<ext>`.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::common::{CardTemplate, EntryKind, LocalizedList, LocalizedText};

/// Элемент словаря — tagged union по `kind` (ADR-06).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LexiconEntry {
    /// Слово.
    Word(WordEntry),
    /// Фраза или идиома.
    Phrase(PhraseEntry),
    /// Термин.
    Term(TermEntry),
    /// Формула.
    Formula(FormulaEntry),
    /// Константа.
    Constant(ConstantEntry),
    /// Закон.
    Law(LawEntry),
    /// Определение.
    Definition(DefinitionEntry),
}

impl LexiconEntry {
    /// Тип элемента.
    #[must_use]
    pub const fn kind(&self) -> EntryKind {
        match self {
            Self::Word(_) => EntryKind::Word,
            Self::Phrase(_) => EntryKind::Phrase,
            Self::Term(_) => EntryKind::Term,
            Self::Formula(_) => EntryKind::Formula,
            Self::Constant(_) => EntryKind::Constant,
            Self::Law(_) => EntryKind::Law,
            Self::Definition(_) => EntryKind::Definition,
        }
    }

    /// Id элемента в курсе, `[a-z0-9-]+`.
    #[must_use]
    pub fn id(&self) -> &str {
        match self {
            Self::Word(e) => &e.id,
            Self::Phrase(e) => &e.id,
            Self::Term(e) => &e.id,
            Self::Formula(e) => &e.id,
            Self::Constant(e) => &e.id,
            Self::Law(e) => &e.id,
            Self::Definition(e) => &e.id,
        }
    }

    /// Старые id для переноса прогресса (ADR-06, ADR-18).
    #[must_use]
    pub fn aliases(&self) -> &[String] {
        match self {
            Self::Word(e) => &e.aliases,
            Self::Phrase(e) => &e.aliases,
            Self::Term(e) => &e.aliases,
            Self::Formula(e) => &e.aliases,
            Self::Constant(e) => &e.aliases,
            Self::Law(e) => &e.aliases,
            Self::Definition(e) => &e.aliases,
        }
    }

    /// Язык элемента: только у слов и фраз (`content_items.lang`, `vocab_entries.lang`).
    #[must_use]
    pub fn lang(&self) -> Option<&str> {
        match self {
            Self::Word(e) => Some(e.lang.as_str()),
            Self::Phrase(e) => Some(e.lang.as_str()),
            _ => None,
        }
    }

    /// Заголовок для поиска и показа (`content_items.headword`, `vocab_entries.headword`): у
    /// слов и фраз — `headword`; у прочих видов — значение для `content_lang` курса, затем
    /// `ui_lang`, затем первое по ключу, затем id элемента.
    #[must_use]
    pub fn display_headword(&self, content_lang: &str, ui_lang: &str) -> String {
        let localized = match self {
            Self::Word(e) => return e.headword.clone(),
            Self::Phrase(e) => return e.headword.clone(),
            Self::Term(e) => &e.headword,
            Self::Formula(e) => &e.headword,
            Self::Constant(e) => &e.headword,
            Self::Law(e) => &e.headword,
            Self::Definition(e) => &e.headword,
        };
        localized
            .get(content_lang)
            .or_else(|| localized.get(ui_lang))
            .or_else(|| localized.values().next())
            .cloned()
            .unwrap_or_else(|| self.id().to_owned())
    }

    /// Шаблоны карточек, заданные автором; `None` — набор по умолчанию для `kind`.
    #[must_use]
    pub fn cards(&self) -> Option<&[CardTemplate]> {
        match self {
            Self::Word(e) => e.cards.as_deref(),
            Self::Phrase(e) => e.cards.as_deref(),
            Self::Term(e) => e.cards.as_deref(),
            Self::Formula(e) => e.cards.as_deref(),
            Self::Constant(e) => e.cards.as_deref(),
            Self::Law(e) => e.cards.as_deref(),
            Self::Definition(e) => e.cards.as_deref(),
        }
    }
}

/// Пример употребления.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Example {
    /// Текст примера на языке элемента.
    pub text: String,
    /// Перевод.
    #[serde(default, skip_serializing_if = "LocalizedText::is_empty")]
    pub tr: LocalizedText,
}

/// `kind: word`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WordEntry {
    /// Id в курсе; омонимы — с суффиксом значения (`lead-verb`).
    pub id: String,
    /// Язык слова, BCP-47.
    pub lang: String,
    /// Словарная форма.
    pub headword: String,
    /// Часть речи (`noun`, `verb`…; открытый список).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pos: Option<String>,
    /// Транскрипция IPA, со слешами (`/naɪt/`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ipa: Option<String>,
    /// Переводы по языкам.
    pub translations: LocalizedList,
    /// Id правил чтения из `rules.yaml`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
    /// Аудио слова (путь в курсе; в пакете — `media/…`). Нет — озвучка TTS.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<String>,
    /// Картинка (путь в курсе; в пакете — `media/…`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Примеры.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub examples: Vec<Example>,
    /// Старые id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    /// Шаблоны карточек; нет — по умолчанию для `kind`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cards: Option<Vec<CardTemplate>>,
}

/// `kind: phrase`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PhraseEntry {
    /// Id в курсе.
    pub id: String,
    /// Язык фразы, BCP-47.
    pub lang: String,
    /// Фраза целиком.
    pub headword: String,
    /// Переводы по языкам.
    pub translations: LocalizedList,
    /// Грамматический комментарий.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grammar: Option<LocalizedText>,
    /// Id правил из `rules.yaml`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
    /// Аудио фразы.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<String>,
    /// Картинка.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Примеры.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub examples: Vec<Example>,
    /// Старые id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    /// Шаблоны карточек.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cards: Option<Vec<CardTemplate>>,
}

/// `kind: term`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TermEntry {
    /// Id в курсе.
    pub id: String,
    /// Название термина по языкам.
    pub headword: LocalizedText,
    /// Обозначение (`m`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    /// Единица измерения (`кг`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// Определение.
    pub definition: LocalizedText,
    /// Картинка.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Старые id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    /// Шаблоны карточек.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cards: Option<Vec<CardTemplate>>,
}

/// `kind: formula`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FormulaEntry {
    /// Id в курсе.
    pub id: String,
    /// Название формулы по языкам.
    pub headword: LocalizedText,
    /// Формула, LaTeX (KaTeX).
    pub latex: String,
    /// Части формулы: обозначение в LaTeX → id элемента словаря.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parts: BTreeMap<String, String>,
    /// Пояснение.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<LocalizedText>,
    /// Старые id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    /// Шаблоны карточек.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cards: Option<Vec<CardTemplate>>,
}

/// `kind: constant`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConstantEntry {
    /// Id в курсе.
    pub id: String,
    /// Название по языкам.
    pub headword: LocalizedText,
    /// Обозначение (`g`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    /// Значение так, как его показывать (`9,8`); строка, чтобы не терять запись автора.
    pub value: String,
    /// Единица измерения.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// Определение.
    pub definition: LocalizedText,
    /// Старые id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    /// Шаблоны карточек.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cards: Option<Vec<CardTemplate>>,
}

/// `kind: law`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LawEntry {
    /// Id в курсе.
    pub id: String,
    /// Название закона по языкам.
    pub headword: LocalizedText,
    /// Формулировка.
    pub definition: LocalizedText,
    /// Запись закона формулой, LaTeX.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latex: Option<String>,
    /// Части формулы: обозначение → id элемента словаря.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parts: BTreeMap<String, String>,
    /// Старые id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    /// Шаблоны карточек.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cards: Option<Vec<CardTemplate>>,
}

/// `kind: definition`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DefinitionEntry {
    /// Id в курсе.
    pub id: String,
    /// Определяемое понятие по языкам.
    pub headword: LocalizedText,
    /// Определение.
    pub definition: LocalizedText,
    /// Старые id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    /// Шаблоны карточек.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cards: Option<Vec<CardTemplate>>,
}

/// Правило чтения или грамматики (`lexicon/rules.yaml`). Не элемент словаря: карточек нет.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// Id в курсе.
    pub id: String,
    /// Название.
    pub title: LocalizedText,
    /// Регулярное выражение для подсветки букв внутри слова (`^kn`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    /// Объяснение.
    pub explanation: LocalizedText,
    /// Id слов-примеров из словаря.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub examples: Vec<String>,
}

/// `lexicon.json` пакета: все элементы и правила курса.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompiledLexicon {
    /// Элементы словаря в порядке исходников.
    pub entries: Vec<LexiconEntry>,
    /// Правила.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<Rule>,
}
