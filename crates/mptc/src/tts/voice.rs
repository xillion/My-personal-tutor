//! Озвучка курса и отладочной фразы (ADR-29, `docs/02_COURSE_FORMAT.md` §2.3): задания из
//! курса → помощник Piper ([`super::TtsCache`]) → таймкоды слов (`mpt_core::align`) → WAV в
//! медиа-конвейер ([`crate::media::MediaCache`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use mpt_core::model::{AudioRef, Sentence};
use serde::Serialize;

use super::TtsError;
use crate::course::LoadedCourse;
use crate::media::{MediaCache, MediaError};

/// Версия формата `<база>.json` у `mptc tts --say`.
pub(crate) const SAY_FORMAT: u32 = 1;

/// Покрытие таймкодами одного урока (или фразы `--say`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Coverage {
    /// Каталог урока (`lessons/01-knight`); у `--say` — пусто.
    pub(crate) dir: String,
    /// Слова озвученных `reading` с собственным интервалом (`WordSpan::matched`) или правкой.
    pub(crate) matched: usize,
    /// Все слова озвученных `reading` урока.
    pub(crate) total: usize,
}

impl Coverage {
    /// Доля `matched / total`; `total == 0` — `1.0`.
    #[must_use]
    #[allow(clippy::todo)] // реализация — T-108.4
    pub(crate) fn ratio(&self) -> f64 {
        todo!("T-108.4")
    }
}

/// Итог озвучки курса.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VoiceReport {
    /// Покрытие по урокам в порядке `LoadedCourse::lessons`.
    pub(crate) lessons: Vec<Coverage>,
    /// Id элемента `word`/`phrase`, озвученного синтезом → аудио в пакете.
    pub(crate) entry_audio: BTreeMap<String, AudioRef>,
    /// Все файлы озвучки для пакета: имя в `media/` → файл в кэше `.mptc-cache/media`.
    pub(crate) media: BTreeMap<String, PathBuf>,
    /// Голоса, которыми что-то озвучено (для `manifest.tts_voices`), в порядке id.
    pub(crate) voices: BTreeSet<&'static str>,
}

/// Ошибка озвучки.
#[derive(Debug)]
pub(crate) enum VoiceError {
    /// Помощник Piper или кэш озвучки.
    Tts(TtsError),
    /// Медиа-конвейер (ffmpeg).
    Media(MediaError),
    /// Голос `--say` не из `TTS_VOICES`.
    UnknownVoice(String),
    /// Текст `--say` пуст или не разобрался как абзац `reading`.
    BadSayText(String),
    /// Запись `<база>.m4a`/`<база>.json`.
    Io {
        /// Файл.
        path: PathBuf,
        /// Причина.
        source: std::io::Error,
    },
}

impl fmt::Display for VoiceError {
    #[allow(clippy::todo)] // реализация — T-108.4
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let _ = f;
        todo!("T-108.4")
    }
}

impl std::error::Error for VoiceError {}

/// Озвучивает курс: каждый `reading` без `audio` и каждый `word`/`phrase` без `audio`, если для
/// языка есть голос (`TtsConfig::voice_for`). Заполняет в `course.lessons[*].lesson` поля
/// `Block::Reading::audio` (`media/<имя>`, длительность), `t` у слов и предложений
/// (`timings.override.yaml` применён). Покрытие ниже `MIN_COVERAGE` — не ошибка здесь: её
/// объявляет вызывающий по [`VoiceReport::lessons`].
#[allow(clippy::todo)] // реализация — T-108.4
pub(crate) fn voice_course(
    course: &mut LoadedCourse,
    tts: &mut super::TtsCache,
    media: &mut MediaCache,
) -> Result<VoiceReport, VoiceError> {
    let _ = (course, tts, media);
    todo!("T-108.4")
}

/// Озвучивает одну фразу голосом `voice` (темп 100): `text` разбирается как один блок
/// `reading` на языке голоса; пишет `<base>.m4a` и `<base>.json` ([`SayDocument`]).
#[allow(clippy::todo)] // реализация — T-108.4
pub(crate) fn say(
    text: &str,
    voice: &str,
    base: &Path,
    tts: &mut super::TtsCache,
    media: &mut MediaCache,
) -> Result<Coverage, VoiceError> {
    let _ = (text, voice, base, tts, media);
    todo!("T-108.4")
}

/// `<база>.json` у `mptc tts --say` (формат §2.3, версия [`SAY_FORMAT`]).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct SayDocument {
    /// [`SAY_FORMAT`].
    pub(crate) format: u32,
    /// Id голоса.
    pub(crate) voice: String,
    /// Язык голоса (BCP-47) — язык блока.
    pub(crate) lang: String,
    /// Лицензия голоса, SPDX.
    pub(crate) license: String,
    /// Атрибуция голоса; пусто — поле не пишется.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(crate) attribution: String,
    /// Исходный текст.
    pub(crate) text: String,
    /// Аудио: `src` — имя файла `<база>.m4a` без каталога.
    pub(crate) audio: AudioRef,
    /// Покрытие таймкодами.
    pub(crate) coverage: SayCoverage,
    /// Предложения как в AST урока (§3.2) с `t` у слов и предложений.
    pub(crate) sentences: Vec<Sentence>,
}

/// Покрытие в [`SayDocument`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(crate) struct SayCoverage {
    /// Слова с собственным интервалом.
    pub(crate) matched: usize,
    /// Все слова.
    pub(crate) total: usize,
}
