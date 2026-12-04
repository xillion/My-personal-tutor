//! Свойства `parse_lesson` (T-102.6): отсутствие паник, канонические `tid`, линейность.
//!
//! Контекст — словарь golden-кейса `en-story`. Proptest-свойства гоняют по 256 случаев;
//! детерминированный тест проверяет большие входы (2 МиБ `[` и 50 000 спанов).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use mpt_core::markup::{LessonContext, parse_lesson, parse_yaml};
use mpt_core::model::{Block, Inline, LexiconEntry, QuizItem, Rule};
use proptest::prelude::*;
use proptest::string::string_regex;

/// Валидный frontmatter, с которого начинается каждый сгенерированный урок.
const FRONTMATTER: &str = "---\nid: x\ntitle: { ru: x }\n---\n";

/// Словарь, правила и упражнения кейса `en-story`, загруженные один раз.
struct Fixture {
    /// Элементы словаря.
    entries: Vec<LexiconEntry>,
    /// Правила.
    rules: Vec<Rule>,
    /// Упражнения.
    quiz: Vec<QuizItem>,
}

/// Путь к файлу golden-кейса.
fn golden_path(file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/en-story")
        .join(file)
}

/// Читает YAML-файл кейса `en-story`.
fn read_yaml<T>(file: &str) -> T
where
    T: serde::de::DeserializeOwned,
{
    let path = golden_path(file);
    let text =
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("не читается {}: {e}", path.display()));
    parse_yaml(&text).unwrap_or_else(|d| panic!("{}: {d}", path.display()))
}

/// Контекст курса `org.example.golden` с языком `en`.
static FIXTURE: LazyLock<Fixture> = LazyLock::new(|| Fixture {
    entries: read_yaml("lexicon.yaml"),
    rules: read_yaml("rules.yaml"),
    quiz: read_yaml("quiz.yaml"),
});

/// Контекст разбора поверх общего словаря.
fn context(fixture: &Fixture) -> LessonContext<'_> {
    LessonContext {
        course_id: "org.example.golden",
        content_lang: "en",
        entries: &fixture.entries,
        rules: &fixture.rules,
        quiz: &fixture.quiz,
    }
}

/// Алфавит разметки для свойств 2–3: контейнеры, спаны, формулы, выделения и текст.
fn markup_strategy() -> BoxedStrategy<String> {
    string_regex(
        r"(::: (reading|theory|callout|practice|game)( \{[a-z]+=[a-z0-9.,/-]+\})?\n|:::\n|\[|\]|\{w=knight\}|\{hl=blue\}|\$\$?|\*\*?|`|\\|\n\n?|[A-Za-zа-я'’.,!? -]{1,12}){0,40}",
    )
    .expect("regex стратегии разметки")
    .boxed()
}

/// Собирает блоки `reading` в порядке документа (вложенность контейнеров обходится).
fn collect_readings<'a>(blocks: &'a [Block], out: &mut Vec<&'a [mpt_core::model::Sentence]>) {
    for block in blocks {
        match block {
            Block::Reading { sentences, .. } => out.push(sentences),
            Block::Theory { blocks } | Block::Callout { blocks, .. } => {
                collect_readings(blocks, out);
            }
            Block::List { items, .. } => {
                for item in items {
                    collect_readings(item, out);
                }
            }
            _ => {}
        }
    }
}

/// Собирает `Inline::Word` на любую глубину (внутри спанов и ссылок).
fn collect_words<'a>(inlines: &'a [Inline], out: &mut Vec<&'a Inline>) {
    for inline in inlines {
        match inline {
            Inline::Word { .. } => out.push(inline),
            Inline::Span { children, .. } | Inline::Link { children, .. } => {
                collect_words(children, out);
            }
            _ => {}
        }
    }
}

/// Проверяет `tid` и границы предложений во всех `reading` блоках.
fn check_readings(blocks: &[Block]) -> Result<(), TestCaseError> {
    let mut readings = Vec::new();
    collect_readings(blocks, &mut readings);

    let mut expected_sentence = 0u32;
    let mut seen_tids: HashSet<String> = HashSet::new();
    for sentences in readings {
        for sentence in sentences {
            let expected_id = format!("s{expected_sentence}");
            prop_assert_eq!(sentence.id.as_str(), expected_id.as_str());
            expected_sentence += 1;
            let starts_with_space = matches!(sentence.inlines.first(), Some(Inline::Space {}));
            let ends_with_space = matches!(sentence.inlines.last(), Some(Inline::Space {}));
            prop_assert!(!starts_with_space);
            prop_assert!(!ends_with_space);

            let mut words = Vec::new();
            collect_words(&sentence.inlines, &mut words);
            let mut expected_word = 0u32;
            for word in words {
                let Inline::Word { tid, .. } = word else {
                    continue;
                };
                let expected = format!("{}.w{expected_word}", sentence.id);
                prop_assert_eq!(tid, &expected);
                prop_assert!(seen_tids.insert(tid.clone()), "повтор tid {}", tid);
                expected_word += 1;
            }
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn parse_lesson_never_panics_on_arbitrary_string(body in any::<String>()) {
        let source = format!("{FRONTMATTER}{body}");
        let _ = parse_lesson(&source, &context(&FIXTURE));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn parse_lesson_never_panics_on_markup_alphabet(body in markup_strategy()) {
        let source = format!("{FRONTMATTER}{body}");
        let _ = parse_lesson(&source, &context(&FIXTURE));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn reading_tids_are_canonical_and_consecutive(body in markup_strategy()) {
        let source = format!("{FRONTMATTER}{body}");
        if let Ok(parsed) = parse_lesson(&source, &context(&FIXTURE)) {
            check_readings(&parsed.lesson.blocks)?;
        }
    }
}

#[test]
fn long_inputs_are_linear_and_do_not_panic() {
    let ctx = context(&FIXTURE);

    // 2 МиБ открывающих скобок: не паникуем и укладываемся в разумное время.
    let brackets = "[".repeat(2 << 20);
    let source = format!("{FRONTMATTER}{brackets}");
    let started = Instant::now();
    let _ = parse_lesson(&source, &ctx);
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "2 МиБ `[` разбирались {:?}",
        started.elapsed()
    );

    // 50 000 спанов: вне `reading` и внутри него — обе ветки линейны.
    let spans = "[a]{w=knight} ".repeat(50_000);
    for (name, body) in [
        ("markdown", spans.clone()),
        ("reading", format!("::: reading\n{spans}\n:::\n")),
    ] {
        let source = format!("{FRONTMATTER}{body}");
        let started = Instant::now();
        let parsed = parse_lesson(&source, &ctx);
        let elapsed = started.elapsed();
        assert!(parsed.is_ok(), "{name}: 50 000 спанов должны разбираться");
        assert!(
            // Запас под нагрузку параллельных тестов в debug; квадратичный разбор занимал сотни секунд.
            elapsed < Duration::from_secs(10),
            "{name}: 50 000 спанов разбирались {elapsed:?}"
        );
    }
}
