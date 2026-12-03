//! Курс: исходник `course.yaml`, frontmatter урока и `manifest.json` пакета
//! (`docs/02_COURSE_FORMAT.md` §1.1, §1.2, §3.1).

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::common::LocalizedText;
use super::exam::ExamKind;
use super::tts::{TtsConfig, TtsVoiceCredit};

/// Версия формата курса, которую пишет компилятор и читает приложение (§4).
pub const FORMAT_VERSION: u32 = 1;

/// `course.yaml` — описание курса в исходниках.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CourseSource {
    /// Версия формата исходников.
    pub format_version: u32,
    /// Reverse-DNS id курса, глобально уникален и не меняется (ADR-06).
    pub id: String,
    /// Версия курса, semver.
    pub version: String,
    /// Название.
    pub title: LocalizedText,
    /// Предмет: `english`, `math`, `physics`… (открытый список).
    pub subject: String,
    /// Основной язык контента, BCP-47.
    pub content_lang: String,
    /// Язык пояснений, BCP-47.
    pub ui_lang: String,
    /// Возраст `[от, до]` включительно, годы.
    pub age: [u8; 2],
    /// Авторы.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub authors: Vec<String>,
    /// Лицензия контента, SPDX (не наследует лицензию приложения, ADR-24).
    pub license: String,
    /// Каталоги уроков относительно корня курса, в порядке прохождения.
    pub lessons: Vec<String>,
    /// Файлы экзаменов относительно корня курса.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exams: Vec<String>,
    /// Синтез речи при сборке (ADR-29); нет поля — компилятор ничего не озвучивает.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tts: Option<TtsConfig>,
}

/// YAML frontmatter `lesson.md`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LessonFrontmatter {
    /// Id урока, `[a-z0-9-]+`, уникален в курсе.
    pub id: String,
    /// Название урока.
    pub title: LocalizedText,
    /// Цели урока — id элементов словаря или правил.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objectives: Vec<String>,
}

/// `manifest.json` скомпилированного пакета.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Версия формата пакета ([`FORMAT_VERSION`]).
    pub format_version: u32,
    /// Id курса (из `course.yaml`).
    pub id: String,
    /// Версия курса, semver.
    pub version: String,
    /// Название.
    pub title: LocalizedText,
    /// Предмет.
    pub subject: String,
    /// Основной язык контента, BCP-47.
    pub content_lang: String,
    /// Язык пояснений, BCP-47.
    pub ui_lang: String,
    /// Возраст `[от, до]`.
    pub age: [u8; 2],
    /// Авторы.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub authors: Vec<String>,
    /// Лицензия контента, SPDX.
    pub license: String,
    /// Голоса, которыми компилятор озвучил контент (ADR-29), — атрибуция по их лицензиям.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tts_voices: Vec<TtsVoiceCredit>,
    /// Уроки в порядке прохождения.
    pub lessons: Vec<LessonRef>,
    /// Экзамены.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exams: Vec<ExamRef>,
    /// Чем собран пакет.
    pub compiler: CompilerInfo,
    /// Минимальная версия приложения, semver (ADR-18).
    pub min_app_version: String,
    /// Время сборки, RFC 3339 UTC. Для детерминированной сборки (T-106) берётся из
    /// `SOURCE_DATE_EPOCH`, а не из текущих часов.
    pub built_at: String,
    /// SHA-256 каждого файла пакета, кроме самого манифеста: путь → `sha256:<hex>`.
    pub files: BTreeMap<String, String>,
    /// Хэш содержимого курса, `sha256:<hex>`.
    pub content_hash: String,
    /// Подпись ed25519 — зарезервировано (ADR-18), пока всегда `null`.
    pub signature: Option<String>,
}

/// Урок в манифесте.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LessonRef {
    /// Id урока.
    pub id: String,
    /// Название урока.
    pub title: LocalizedText,
    /// Путь к JSON урока в пакете (`lessons/<id>.json`).
    pub file: String,
}

/// Экзамен в манифесте.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExamRef {
    /// Id экзамена.
    pub id: String,
    /// Вид экзамена.
    pub kind: ExamKind,
    /// Путь к JSON экзамена в пакете (`exams/<id>.json`).
    pub file: String,
}

/// Компилятор, собравший пакет.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompilerInfo {
    /// Имя (`mptc`).
    pub name: String,
    /// Версия компилятора, semver.
    pub version: String,
}
