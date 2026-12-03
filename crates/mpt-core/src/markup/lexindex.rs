//! Индекс словаря урока: id → тип, нормализованная форма слова → элементы (ADR-27 п. 6).

use std::collections::{HashMap, HashSet};

use super::LessonContext;
use crate::model::{EntryKind, EntryRef, LexiconEntry};
use crate::tokenize::normalize;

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
    /// Id правил словаря.
    rules: HashSet<&'a str>,
}

impl<'a> LexIndex<'a> {
    /// Строит индекс. При повторе id побеждает первый элемент (повторы ловит T-103).
    pub(crate) fn new(ctx: &'a LessonContext<'a>) -> Self {
        let mut kinds = HashMap::new();
        let mut words: HashMap<(String, String), Vec<&'a str>> = HashMap::new();
        for entry in ctx.entries {
            let id = entry.id();
            kinds.entry(id).or_insert(entry.kind());
            if let LexiconEntry::Word(w) = entry {
                let key = (primary(&w.lang), normalize(&w.headword));
                words.entry(key).or_default().push(id);
            }
        }
        let rules = ctx.rules.iter().map(|r| r.id.as_str()).collect();
        Self {
            ctx,
            kinds,
            words,
            rules,
        }
    }

    /// Тип элемента с id.
    pub(crate) fn kind(&self, id: &str) -> Option<EntryKind> {
        self.kinds.get(id).copied()
    }

    /// `EntryRef` с UID `{course_id}/{id}`.
    pub(crate) fn entry_ref(&self, id: &str, kind: EntryKind) -> EntryRef {
        EntryRef {
            kind,
            uid: format!("{}/{}", self.ctx.course_id, id),
        }
    }

    /// Есть ли правило с id.
    pub(crate) fn has_rule(&self, id: &str) -> bool {
        self.rules.contains(id)
    }

    /// Ищет слово: `normalized` — результат `tokenize::normalize`, `lang` — BCP-47 текста;
    /// сравниваются первичные подтеги без учёта регистра (`en-GB` ~ `en`).
    pub(crate) fn lookup_word(&self, lang: &str, normalized: &str) -> WordLookup {
        let key = (primary(lang), normalized.to_string());
        match self.words.get(&key).map(Vec::as_slice) {
            None | Some([]) => WordLookup::Missing,
            Some([id]) => WordLookup::Found(self.entry_ref(id, EntryKind::Word)),
            Some(many) => WordLookup::Ambiguous(many.iter().map(|s| (*s).to_string()).collect()),
        }
    }
}

/// Первичный подтег языка: всё до первого `-`, ASCII-нижним регистром.
fn primary(lang: &str) -> String {
    let primary = lang.split_once('-').map_or(lang, |(p, _)| p);
    primary.to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markup::parse_yaml;
    use crate::model::{QuizItem, Rule};

    fn fixture() -> (Vec<LexiconEntry>, Vec<Rule>, Vec<QuizItem>) {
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

    fn make_ctx<'a>(
        entries: &'a [LexiconEntry],
        rules: &'a [Rule],
        quiz: &'a [QuizItem],
    ) -> LessonContext<'a> {
        LessonContext {
            course_id: "org.example.test",
            content_lang: "en",
            entries,
            rules,
            quiz,
        }
    }

    #[test]
    fn maps_ids_to_kinds_first_wins() {
        let (entries, rules, quiz) = fixture();
        let ctx = make_ctx(&entries, &rules, &quiz);
        let idx = LexIndex::new(&ctx);
        assert_eq!(idx.kind("knight"), Some(EntryKind::Word));
        assert_eq!(idx.kind("never-give-up"), Some(EntryKind::Phrase));
        assert_eq!(idx.kind("mass"), Some(EntryKind::Term));
        assert_eq!(idx.kind("kinetic-energy"), Some(EntryKind::Formula));
        assert_eq!(idx.kind("nope"), None);
    }

    #[test]
    fn entry_ref_builds_uid_with_course_prefix() {
        let (entries, rules, quiz) = fixture();
        let ctx = make_ctx(&entries, &rules, &quiz);
        let idx = LexIndex::new(&ctx);
        assert_eq!(
            idx.entry_ref("knight", EntryKind::Word),
            EntryRef {
                kind: EntryKind::Word,
                uid: "org.example.test/knight".into()
            }
        );
    }

    #[test]
    fn has_rule_checks_rule_ids() {
        let (entries, rules, quiz) = fixture();
        let ctx = make_ctx(&entries, &rules, &quiz);
        let idx = LexIndex::new(&ctx);
        assert!(idx.has_rule("silent-kn"));
        assert!(!idx.has_rule("nope"));
    }

    #[test]
    fn lookup_word_found_ambiguous_and_missing() {
        let (entries, rules, quiz) = fixture();
        let ctx = make_ctx(&entries, &rules, &quiz);
        let idx = LexIndex::new(&ctx);
        assert_eq!(
            idx.lookup_word("en", "knight"),
            WordLookup::Found(EntryRef {
                kind: EntryKind::Word,
                uid: "org.example.test/knight".into()
            })
        );
        assert_eq!(
            idx.lookup_word("en", "lead"),
            WordLookup::Ambiguous(vec!["lead-verb".into(), "lead-metal".into()])
        );
        assert_eq!(idx.lookup_word("en", "nope"), WordLookup::Missing);
    }

    #[test]
    fn lookup_word_compares_primary_language_subtags() {
        let (entries, rules, quiz) = fixture();
        let ctx = make_ctx(&entries, &rules, &quiz);
        let idx = LexIndex::new(&ctx);
        // `en-GB` ~ `en`.
        assert!(matches!(
            idx.lookup_word("en-GB", "knight"),
            WordLookup::Found(_)
        ));
        assert_eq!(idx.lookup_word("fr", "knight"), WordLookup::Missing);
    }
}
