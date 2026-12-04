//! Озвучка Piper при сборке курса (ADR-29): помощник, кэш `.mptc-cache/tts`.

// Тестовый помощник `lock_from_dir` пока не вызывается, но оставлен для тестов T-108.4.
#![allow(dead_code)]

pub(crate) mod helper;
pub(crate) mod voice;

pub(crate) use helper::{SentenceText, Synthesized, TtsCache, TtsError, Utterance};
