//! Общие типы формата курса (`docs/02_COURSE_FORMAT.md`).

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Текст на нескольких языках: ключ — тег BCP-47 (`ru`, `en`), значение — строка.
///
/// `BTreeMap` даёт детерминированный порядок ключей в JSON пакета (T-106).
pub type LocalizedText = BTreeMap<String, String>;

/// Несколько вариантов текста на каждом языке (переводы слова: `{ ru: [рыцарь] }`).
pub type LocalizedList = BTreeMap<String, Vec<String>>;

/// Тип элемента словаря (ADR-06). Значение `kind` в `lexicon/*.yaml` и в [`EntryRef`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    /// Слово.
    Word,
    /// Фраза или идиома (многословная единица).
    Phrase,
    /// Термин.
    Term,
    /// Формула.
    Formula,
    /// Константа.
    Constant,
    /// Закон.
    Law,
    /// Определение.
    Definition,
}

/// Ссылка на элемент словаря в скомпилированном уроке: `{ "kind": "word", "uid": "…/knight" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntryRef {
    /// Тип элемента.
    pub kind: EntryKind,
    /// Глобальный UID `{course_id}/{entry_id}` (ADR-06).
    pub uid: String,
}

/// Таймкод `[start, end]` в секундах от начала аудио блока (ADR-05).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Timing(pub f64, pub f64);

impl Timing {
    /// Начало, секунды.
    #[must_use]
    pub const fn start(self) -> f64 {
        self.0
    }

    /// Конец, секунды.
    #[must_use]
    pub const fn end(self) -> f64 {
        self.1
    }
}

/// Шаблон карточки SRS (ADR-07). Набор по умолчанию зависит от `kind` (T-401).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CardTemplate {
    /// Узнать: видишь слово — выбери перевод.
    Recognize,
    /// Вспомнить: видишь перевод — введи или собери слово.
    Recall,
    /// На слух: слышишь слово — выбери написание или перевод.
    Listen,
    /// Формула → смысл.
    FormulaMeaning,
    /// Смысл → формула.
    MeaningFormula,
}

/// Помощник `skip_serializing_if` для `bool` со значением по умолчанию `false`.
#[allow(clippy::trivially_copy_pass_by_ref)] // сигнатуру задаёт serde
pub(crate) const fn is_false(v: &bool) -> bool {
    !*v
}
