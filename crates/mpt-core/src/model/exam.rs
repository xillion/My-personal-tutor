//! Экзамены (ADR-14): исходник `exams/*.yaml` и `exams/<id>.json` пакета
//! (`docs/02_COURSE_FORMAT.md` §1.5).
//!
//! Экзамен — правила выборки над `QuizItem` уроков. `seed` в спецификации нет: его передаёт
//! `quiz_start` (T-403), чтобы каждая попытка была своей и воспроизводимой.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::common::LocalizedText;
use super::quiz::QuizType;

/// Вид экзамена.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExamKind {
    /// Проверка раздела.
    Minor,
    /// Итоговый экзамен.
    Major,
}

const fn default_true() -> bool {
    true
}

/// `exams/*.yaml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExamSpec {
    /// Id экзамена, уникален в курсе.
    pub id: String,
    /// Вид.
    pub kind: ExamKind,
    /// Название.
    pub title: LocalizedText,
    /// Пулы вопросов.
    pub pools: Vec<ExamPool>,
    /// Перемешать вопросы (по умолчанию да).
    #[serde(default = "default_true")]
    pub shuffle: bool,
    /// Доля верных ответов для зачёта, 0–1.
    pub pass_ratio: f64,
    /// Ограничение времени, минуты.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_limit_min: Option<u32>,
}

/// Пул в исходнике: откуда и сколько вопросов взять.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExamPool {
    /// Glob по файлам `quiz.yaml` относительно корня курса.
    pub from: String,
    /// Сколько вопросов выбрать.
    pub pick: u32,
    /// Только эти типы; нет — любые.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub types: Option<Vec<QuizType>>,
}

/// `exams/<id>.json` пакета: пулы развёрнуты компилятором в списки упражнений.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompiledExam {
    /// Id экзамена.
    pub id: String,
    /// Вид.
    pub kind: ExamKind,
    /// Название.
    pub title: LocalizedText,
    /// Пулы.
    pub pools: Vec<CompiledPool>,
    /// Перемешать вопросы.
    pub shuffle: bool,
    /// Доля верных ответов для зачёта.
    pub pass_ratio: f64,
    /// Ограничение времени, минуты.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_limit_min: Option<u32>,
}

/// Пул пакета: `pick` случайных упражнений из `items` (glob и `types` уже применены).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompiledPool {
    /// Сколько выбрать; не больше `items.len()` (проверяет компилятор).
    pub pick: u32,
    /// Кандидаты.
    pub items: Vec<QuizRef>,
}

/// Ссылка на упражнение урока.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuizRef {
    /// Id урока.
    pub lesson: String,
    /// Id упражнения в `quiz` урока.
    pub item: String,
}
