//! Синтез речи при сборке курса (ADR-29): настройка `tts` в `course.yaml`, разрешённые голоса
//! Piper и атрибуция голоса в `manifest.json` (`docs/02_COURSE_FORMAT.md` §1.1, §3.1).
//!
//! Синтезирует только компилятор `mptc` на машине автора; приложение получает готовое аудио
//! (`.m4a`) и таймкоды слов в AST и ничего не синтезирует (ADR-13 изменён ADR-29).

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Темп речи по умолчанию, проценты от обычного.
pub const DEFAULT_TTS_RATE_PERCENT: u16 = 100;
/// Допустимый темп речи, проценты (включительно).
pub const TTS_RATE_PERCENT_RANGE: (u16, u16) = (50, 200);

/// `tts` в `course.yaml`: какими голосами компилятор озвучивает `reading` без `audio` и слова
/// и фразы словаря без `audio`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TtsConfig {
    /// Язык (BCP-47) → id голоса из [`TTS_VOICES`]. Текст на языке `en-GB` озвучивается
    /// голосом ключа `en-GB`, если он есть, иначе — ключа первичного подтега (`en`).
    pub voices: BTreeMap<String, String>,
    /// Темп речи, проценты от обычного ([`TTS_RATE_PERCENT_RANGE`]); нет поля — 100.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate_percent: Option<u16>,
}

impl TtsConfig {
    /// Голос для текста на языке `lang` (BCP-47): сначала ключ `voices`, равный `lang`, затем
    /// ключ, равный первичному подтегу `lang` (`en-GB` → `en`). Сравнение без учёта регистра
    /// ASCII. Голос возвращается как записан — входит ли он в [`TTS_VOICES`], проверяет
    /// валидация (`tts.unknown_voice`). Нет подходящего ключа — `None`.
    #[must_use]
    pub fn voice_for(&self, lang: &str) -> Option<&str> {
        let primary = lang.split('-').next().unwrap_or(lang);
        let find = |wanted: &str| {
            self.voices
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(wanted))
                .map(|(_, voice)| voice.as_str())
        };
        find(lang).or_else(|| find(primary))
    }
}

/// Голос Piper, разрешённый для курсов: лицензия известна и допускает распространение
/// синтезированного аудио в пакете курса.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TtsVoice {
    /// Id голоса Piper (`en_GB-alba-medium`) — имя файлов `<id>.onnx` и `<id>.onnx.json`.
    pub id: &'static str,
    /// Язык голоса, BCP-47.
    pub lang: &'static str,
    /// Лицензия голоса (SPDX) по `MODEL_CARD` в `rhasspy/piper-voices`.
    pub license: &'static str,
    /// Строка атрибуции для `manifest.json` (пустая, если лицензия её не требует).
    pub attribution: &'static str,
}

/// Белый список голосов (ADR-29). Голос с неизвестной, некоммерческой или «исследовательской»
/// лицензией не добавляется; новый голос — правка списка с проверкой `MODEL_CARD` и строка в
/// ADR-29.
pub const TTS_VOICES: &[TtsVoice] = &[
    TtsVoice {
        id: "en_GB-alba-medium",
        lang: "en-GB",
        license: "CC-BY-4.0",
        attribution: "Synthesized speech: Piper voice en_GB-alba-medium (alba dataset, \
                      University of Edinburgh DataShare, handle 10283/3270; base model \
                      hifi_tts_92, Hi-Fi TTS), CC BY 4.0",
    },
    TtsVoice {
        id: "ru_RU-dmitri-medium",
        lang: "ru-RU",
        license: "CC0-1.0",
        attribution: "",
    },
];

/// Голос из белого списка по id.
#[must_use]
pub fn tts_voice(id: &str) -> Option<&'static TtsVoice> {
    TTS_VOICES.iter().find(|v| v.id == id)
}

/// Голос, которым озвучен контент пакета, — для экрана «О курсе» и соблюдения лицензии
/// голоса (CC BY требует атрибуции).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TtsVoiceCredit {
    /// Id голоса Piper.
    pub id: String,
    /// Лицензия голоса, SPDX.
    pub license: String,
    /// Атрибуция; нет поля — лицензия её не требует.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub attribution: String,
}

impl From<&TtsVoice> for TtsVoiceCredit {
    fn from(v: &TtsVoice) -> Self {
        Self {
            id: v.id.to_owned(),
            license: v.license.to_owned(),
            attribution: v.attribution.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_whitelist_ids_are_unique_and_licensed() {
        let mut ids: Vec<_> = TTS_VOICES.iter().map(|v| v.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), TTS_VOICES.len());
        for v in TTS_VOICES {
            assert!(!v.license.is_empty(), "{}", v.id);
            // CC BY требует атрибуции.
            if v.license.starts_with("CC-BY") {
                assert!(!v.attribution.is_empty(), "{}", v.id);
            }
        }
    }

    #[test]
    fn unknown_voice_is_not_allowed() {
        assert!(tts_voice("en_US-lessac-medium").is_none());
        assert!(tts_voice("ru_RU-irina-medium").is_none());
        assert_eq!(
            tts_voice("ru_RU-dmitri-medium").map(|v| v.license),
            Some("CC0-1.0")
        );
    }

    fn config(pairs: &[(&str, &str)]) -> TtsConfig {
        TtsConfig {
            voices: pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
            rate_percent: None,
        }
    }

    #[test]
    fn voice_for_prefers_exact_key_then_primary_subtag() {
        let tts = config(&[
            ("en", "en-voice"),
            ("en-US", "us-voice"),
            ("ru", "ru-voice"),
        ]);
        assert_eq!(tts.voice_for("en-US"), Some("us-voice"));
        assert_eq!(tts.voice_for("en-us"), Some("us-voice"));
        assert_eq!(tts.voice_for("en-GB"), Some("en-voice"));
        assert_eq!(tts.voice_for("EN"), Some("en-voice"));
        assert_eq!(tts.voice_for("ru-RU"), Some("ru-voice"));
        assert_eq!(tts.voice_for("de"), None);
        assert_eq!(tts.voice_for(""), None);
    }

    #[test]
    fn voice_for_does_not_fall_back_from_primary_to_regional_key() {
        let tts = config(&[("en-GB", "gb-voice")]);
        assert_eq!(tts.voice_for("en"), None);
        assert_eq!(tts.voice_for("en-US"), None);
        assert_eq!(tts.voice_for("en-GB"), Some("gb-voice"));
    }

    #[test]
    fn credit_omits_empty_attribution() {
        let credit = tts_voice("ru_RU-dmitri-medium").map(TtsVoiceCredit::from);
        let json = serde_json::to_string(&credit).ok();
        assert_eq!(
            json.as_deref(),
            Some(r#"{"id":"ru_RU-dmitri-medium","license":"CC0-1.0"}"#)
        );
    }
}
