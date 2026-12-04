#![allow(dead_code)] // потребители — `mptc tts` (T-108.4) и `mptc build` (T-106)

//! Загрузка курса для сборки: снимок каталога → `check_course` → разобранные уроки.
//!
//! Общая часть `mptc tts` (T-108.4) и `mptc build` (T-106): курс с ошибками проверки дальше не
//! идёт, поэтому разбор здесь не выдаёт новых диагностик.

use std::path::Path;

use mpt_core::model::{CompiledLesson, CourseSource, LexiconEntry, QuizItem, Rule, TimingOverride};
use mpt_core::validate::CheckReport;

/// Урок, готовый к озвучке и сборке.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LoadedLesson {
    /// Каталог урока от корня курса, `/`-разделитель (`lessons/01-knight`).
    pub(crate) dir: String,
    /// AST из `parse_lesson`: таймкоды `t` пусты, `audio` у `reading` — путь исходника или `None`.
    pub(crate) lesson: CompiledLesson,
    /// Упражнения `quiz.yaml` (пусто, если файла нет).
    pub(crate) quiz: Vec<QuizItem>,
    /// Правки `timings.override.yaml` (пусто, если файла нет).
    pub(crate) overrides: Vec<TimingOverride>,
}

/// Курс без ошибок проверки.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LoadedCourse {
    /// `course.yaml`.
    pub(crate) course: CourseSource,
    /// Элементы всех `lexicon/*.yaml`, кроме `rules.yaml`, в порядке файлов и элементов.
    pub(crate) entries: Vec<LexiconEntry>,
    /// Правила `lexicon/rules.yaml`.
    pub(crate) rules: Vec<Rule>,
    /// Уроки в порядке `course.lessons`.
    pub(crate) lessons: Vec<LoadedLesson>,
}

/// Отказ загрузки.
#[derive(Debug)]
pub(crate) enum LoadError {
    /// Корень — не каталог или недоступен (сообщение `check::load`).
    NotADirectory(String),
    /// Проверка нашла ошибки: полный отчёт (с `io.error`), отсортированный как в `mptc check`.
    Invalid(CheckReport),
}

/// Загружает курс из `root`: `check::load`, `check_course`; при ошибках — [`LoadError::Invalid`].
/// Иначе — курс и отчёт с одними предупреждениями (для печати вызывающим).
#[allow(clippy::todo)] // реализация — T-108.4
pub(crate) fn load_course(root: &Path) -> Result<(LoadedCourse, CheckReport), LoadError> {
    let _ = root;
    todo!("T-108.4")
}
