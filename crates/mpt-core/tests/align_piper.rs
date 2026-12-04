//! Интеграционный тест выравнивания слов по фонемам на записях Piper (T-108.3).
//!
//! Фикстуры — реальные ответы `piper-tts[alignment]`: фонемы слов и поток предложения с
//! длительностями. Проверяются инварианты, покрытие и точные границы отдельных слов.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use mpt_core::align::{MIN_COVERAGE, WordSpan, align_sentence};
use serde_json::Value;

/// Разобранное и выровненное предложение фикстуры.
struct AlignedSentence {
    words_text: Vec<String>,
    spans: Vec<WordSpan>,
    total: u64,
}

fn fixture(name: &str) -> Vec<AlignedSentence> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("piper")
        .join(name);
    let raw = std::fs::read_to_string(path).unwrap();
    let value: Value = serde_json::from_str(&raw).unwrap();
    value
        .get("sentences")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .map(parse_sentence)
        .collect()
}

fn parse_sentence(sentence: &Value) -> AlignedSentence {
    let words_text: Vec<String> = sentence
        .get("words_text")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .map(|word| word.as_str().unwrap().to_string())
        .collect();
    let words: Vec<Vec<String>> = sentence
        .get("words")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .map(|word| {
            word.as_array()
                .unwrap()
                .iter()
                .map(|phoneme| phoneme.as_str().unwrap().to_string())
                .collect()
        })
        .collect();

    let mut total = 0u64;
    let phonemes: Vec<(String, u32)> = sentence
        .get("phonemes")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .map(|entry| {
            let entry = entry.as_array().unwrap();
            let phoneme = entry.first().and_then(Value::as_str).unwrap().to_string();
            let samples = u32::try_from(entry.get(1).and_then(Value::as_u64).unwrap()).unwrap();
            total += u64::from(samples);
            (phoneme, samples)
        })
        .collect();

    AlignedSentence {
        words_text,
        spans: align_sentence(&words, &phonemes),
        total,
    }
}

fn assert_invariants(sentences: &[AlignedSentence]) {
    for sentence in sentences {
        assert_eq!(sentence.spans.len(), sentence.words_text.len());
        for (i, span) in sentence.spans.iter().enumerate() {
            assert!(span.start <= span.end, "span {i} is reversed");
            assert!(span.end <= sentence.total, "span {i} exceeds the stream");
            if let Some(next) = sentence.spans.get(i + 1) {
                assert!(span.end <= next.start, "spans {i} and {} overlap", i + 1);
            }
        }
    }
}

fn matched_ratio(sentences: &[AlignedSentence]) -> (usize, usize) {
    let mut matched = 0;
    let mut total = 0;
    for sentence in sentences {
        total += sentence.spans.len();
        matched += sentence.spans.iter().filter(|span| span.matched).count();
    }
    (matched, total)
}

fn assert_coverage(sentences: &[AlignedSentence], expected: (usize, usize)) {
    let (matched, total) = matched_ratio(sentences);
    assert_eq!((matched, total), expected);
    let ratio = matched as f64 / total as f64;
    assert!(
        ratio >= MIN_COVERAGE,
        "coverage {matched}/{total} is below {MIN_COVERAGE}"
    );
}

fn check_span(
    sentences: &[AlignedSentence],
    sentence: usize,
    word: &str,
    expected: (u64, u64),
    matched: bool,
) {
    let sentence = sentences.get(sentence).unwrap();
    let index = sentence
        .words_text
        .iter()
        .position(|text| text == word)
        .unwrap();
    let span = sentence.spans.get(index).unwrap();
    assert_eq!(
        (span.start, span.end),
        expected,
        "span of {word:?} in sentence {sentence:?}",
        sentence = sentence.words_text
    );
    assert_eq!(span.matched, matched, "matched flag of {word:?}");
}

#[test]
fn en_alba_covers_every_word() {
    let sentences = fixture("en-alba.json");
    assert_invariants(&sentences);
    assert_coverage(&sentences, (20, 20));
    check_span(&sentences, 0, "Mr", (4352, 15360), true);
    check_span(&sentences, 0, "didn't", (32768, 36096), true);
    check_span(&sentences, 0, "3.14", (76032, 97280), true);
    check_span(&sentences, 1, "to", (27136, 28416), true);
    check_span(&sentences, 1, "30", (51712, 61184), true);
}

#[test]
fn ru_dmitri_covers_every_word() {
    let sentences = fixture("ru-dmitri.json");
    assert_invariants(&sentences);
    assert_coverage(&sentences, (10, 10));
    check_span(&sentences, 0, "Жил-был", (5632, 14080), true);
    check_span(&sentences, 0, "т.е", (34048, 38656), true);
    check_span(&sentences, 1, "25", (17408, 30976), true);
}

#[test]
fn en_alba_stand_leaves_only_one_word_unmatched() {
    let sentences = fixture("en-alba-stand.json");
    assert_invariants(&sentences);
    assert_coverage(&sentences, (67, 68));
    let unmatched: Vec<(usize, usize)> = sentences
        .iter()
        .enumerate()
        .flat_map(|(sentence, value)| {
            value
                .spans
                .iter()
                .enumerate()
                .filter(|(_, span)| !span.matched)
                .map(move |(index, _)| (sentence, index))
        })
        .collect();
    assert_eq!(unmatched, vec![(4, 2)]);
    check_span(&sentences, 4, "a", (12544, 13824), false);
}

#[test]
fn ru_dmitri_long_covers_every_word() {
    let sentences = fixture("ru-dmitri-long.json");
    assert_invariants(&sentences);
    assert_coverage(&sentences, (34, 34));
}
