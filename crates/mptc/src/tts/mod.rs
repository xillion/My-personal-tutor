#![allow(dead_code)] // потребитель — T-108.4

//! Озвучка Piper при сборке курса (ADR-29): помощник, кэш `.mptc-cache/tts`.
//! Пока используется только тестами; задания из курса — T-108.4.

pub(crate) mod helper;
pub(crate) mod voice;

#[allow(unused_imports)] // реэкспорт для T-108.4
pub(crate) use helper::{
    HELPER_SOURCE, PIPER_VERSION, PROTOCOL, SENTENCE_SILENCE_MS, SentenceAlignment, SentenceText,
    Synthesized, TtsCache, TtsEnv, TtsError, Utterance, VOICES_LOCK,
};
