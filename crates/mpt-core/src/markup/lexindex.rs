//! Индекс словаря урока: id → тип, нормализованная форма слова → элементы (ADR-27 п. 6).

use std::collections::HashMap;

use super::LessonContext;
use crate::model::{EntryKind, EntryRef};

/// Результат поиска неразмеченного слова `reading`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WordLookup {
    /// Ровно один элемент `kind: word` с этой формой и языком.
    Found(EntryRef),
    /// Несколько элементов; id в порядке словаря.
    Ambiguous(Vec<String>),
    /// Нет элементов.
    Missing,
}

/// Индекс, построенный из [`LessonContext`] за один проход (`O(элементов)`).
#[derive(Debug)]
pub(crate) struct LexIndex<'a> {
    ctx: &'a LessonContext<'a>,
    kinds: HashMap<&'a str, EntryKind>,
    /// (первичный подтег языка в нижнем регистре, `normalize(headword)`) → id.
    words: HashMap<(String, String), Vec<&'a str>>,
}

impl<'a> LexIndex<'a> {
    /// Строит индекс. При повторе id побеждает первый элемент (повторы ловит T-103).
    #[allow(clippy::todo)] // T-102.4
    pub(crate) fn new(ctx: &'a LessonContext<'a>) -> Self {
        let _ = ctx;
        todo!("T-102.4")
    }

    /// Тип элемента с id.
    #[allow(clippy::todo)] // T-102.4
    pub(crate) fn kind(&self, id: &str) -> Option<EntryKind> {
        let _ = (id, &self.kinds);
        todo!("T-102.4")
    }

    /// `EntryRef` с UID `{course_id}/{id}`.
    #[allow(clippy::todo)] // T-102.4
    pub(crate) fn entry_ref(&self, id: &str, kind: EntryKind) -> EntryRef {
        let _ = (id, kind, self.ctx);
        todo!("T-102.4")
    }

    /// Есть ли правило с id.
    #[allow(clippy::todo)] // T-102.4
    pub(crate) fn has_rule(&self, id: &str) -> bool {
        let _ = id;
        todo!("T-102.4")
    }

    /// Ищет слово: `normalized` — результат `tokenize::normalize`, `lang` — BCP-47 текста;
    /// сравниваются первичные подтеги без учёта регистра (`en-GB` ~ `en`).
    #[allow(clippy::todo)] // T-102.4
    pub(crate) fn lookup_word(&self, lang: &str, normalized: &str) -> WordLookup {
        let _ = (lang, normalized, &self.words);
        todo!("T-102.4")
    }
}
