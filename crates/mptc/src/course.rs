//! Загрузка курса для сборки: снимок каталога → `check_course` → разобранные уроки.
//!
//! Общая часть `mptc tts` (T-108.4) и `mptc build` (T-106): курс с ошибками проверки дальше не
//! идёт, поэтому разбор здесь не выдаёт новых диагностик.

use std::path::Path;

use mpt_core::markup::{LessonContext, parse_lesson, parse_yaml};
use mpt_core::model::{
    CompiledLesson, CourseSource, ExamSpec, LexiconEntry, QuizItem, Rule, TimingOverride,
    TimingsOverride,
};
use mpt_core::validate::{CheckReport, CourseSources, check_course, resolve_path};

use crate::check;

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
    /// Экзамены в порядке `course.exams`.
    pub(crate) exams: Vec<ExamSpec>,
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
pub(crate) fn load_course(root: &Path) -> Result<(LoadedCourse, CheckReport), LoadError> {
    let (sources, io_diagnostics) = check::load(root).map_err(LoadError::NotADirectory)?;
    let mut report = check_course(&sources);
    report.diagnostics.extend(io_diagnostics);
    check::sort_report(&mut report);
    if report.has_errors() {
        return Err(LoadError::Invalid(report));
    }

    // После чистой проверки разбор обязан удаться; любая неожиданность — защитный `Invalid`.
    match parse_sources(&sources) {
        Some(course) => Ok((course, report)),
        None => Err(LoadError::Invalid(report)),
    }
}

/// Разбирает снимок в [`LoadedCourse`]; `None` — защитный отказ (диагностик уже нет).
fn parse_sources(sources: &CourseSources) -> Option<LoadedCourse> {
    let course: CourseSource = parse_yaml(sources.texts.get("course.yaml")?).ok()?;

    let mut entries = Vec::new();
    let mut rules = Vec::new();
    for (file, text) in &sources.texts {
        let Some(name) = lexicon_file_name(file) else {
            continue;
        };
        if name == "rules" {
            rules.extend(parse_yaml::<Vec<Rule>>(text).ok()?);
        } else {
            entries.extend(parse_yaml::<Vec<LexiconEntry>>(text).ok()?);
        }
    }

    let mut exams = Vec::with_capacity(course.exams.len());
    for raw in &course.exams {
        let path = resolve_path("", raw, false).unwrap_or_else(|| raw.clone());
        exams.push(parse_yaml::<ExamSpec>(sources.texts.get(&path)?).ok()?);
    }

    let mut lessons = Vec::with_capacity(course.lessons.len());
    for raw in &course.lessons {
        let dir = lesson_dir(raw);
        let quiz = match sources.texts.get(&format!("{dir}/quiz.yaml")) {
            Some(text) => parse_yaml::<Vec<QuizItem>>(text).ok()?,
            None => Vec::new(),
        };
        let overrides = match sources.texts.get(&format!("{dir}/timings.override.yaml")) {
            Some(text) => parse_yaml::<TimingsOverride>(text).ok()?.overrides,
            None => Vec::new(),
        };
        let lesson_md = sources.texts.get(&format!("{dir}/lesson.md"))?;
        let ctx = LessonContext {
            course_id: &course.id,
            content_lang: &course.content_lang,
            entries: &entries,
            rules: &rules,
            quiz: &quiz,
        };
        let lesson = parse_lesson(lesson_md, &ctx).ok()?.lesson;
        lessons.push(LoadedLesson {
            dir,
            lesson,
            quiz,
            overrides,
        });
    }

    Some(LoadedCourse {
        course,
        entries,
        rules,
        exams,
        lessons,
    })
}

/// Каталог урока: `/`-сегменты без пустых и `.`.
fn lesson_dir(raw: &str) -> String {
    raw.split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect::<Vec<_>>()
        .join("/")
}

/// Имя файла словаря `lexicon/<name>.yaml` без `/` в `<name>`.
fn lexicon_file_name(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("lexicon/")?;
    let name = rest.strip_suffix(".yaml")?;
    if name.is_empty() || name.contains('/') {
        return None;
    }
    Some(name)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");

    #[test]
    fn load_course_reports_check_errors() {
        let root = Path::new(FIXTURES).join("bad-answer-range");
        match load_course(&root) {
            Err(LoadError::Invalid(report)) => assert!(
                report
                    .diagnostics
                    .iter()
                    .any(|d| d.code() == "quiz.answer_out_of_range"),
                "diagnostics: {report}"
            ),
            other => panic!("unexpected load result: {other:?}"),
        }
    }

    #[test]
    fn load_course_parses_lessons_and_lexicon() {
        let root = Path::new(FIXTURES).join("good-minimal");
        let (course, report) = load_course(&root).expect("load");
        assert!(!report.has_errors());
        assert_eq!(course.lessons.len(), 1);
        assert_eq!(course.lessons[0].dir, "lessons/01-knight");
        assert_eq!(course.entries.len(), 2);
        assert_eq!(course.rules.len(), 1);
        assert_eq!(course.lessons[0].quiz.len(), 2);
        assert_eq!(course.lessons[0].overrides.len(), 1);
        assert_eq!(course.exams.len(), 1);
        assert_eq!(course.exams[0].id, "unit-1");
    }
}
