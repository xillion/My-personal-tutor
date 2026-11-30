//! JSON Schema формата курса (ADR-03, ADR-23): `mptc schema --out schemas/` пишет каждую
//! схему из [`course_format_schemas`] в отдельный файл. Схемы исходников подключаются в
//! редакторах YAML; схемы пакета документируют `.mpt`.

use schemars::{JsonSchema, Schema, SchemaGenerator};

use super::course::{CourseSource, LessonFrontmatter, Manifest};
use super::exam::{CompiledExam, ExamSpec};
use super::lesson::{CompiledLesson, TimingsOverride};
use super::lexicon::{CompiledLexicon, LexiconEntry, Rule};
use super::quiz::QuizItem;

/// Схема файла формата курса.
#[derive(Debug, Clone)]
pub struct NamedSchema {
    /// Имя файла в `schemas/` (`course.schema.json`).
    pub file_name: &'static str,
    /// Схема (JSON Schema 2020-12).
    pub schema: Schema,
}

fn named<T: JsonSchema>(file_name: &'static str) -> NamedSchema {
    NamedSchema {
        file_name,
        schema: SchemaGenerator::default().into_root_schema_for::<T>(),
    }
}

/// Все схемы формата курса в фиксированном порядке: сначала исходники, затем пакет.
#[must_use]
pub fn course_format_schemas() -> Vec<NamedSchema> {
    vec![
        // Исходники (§1).
        named::<CourseSource>("course.schema.json"),
        named::<LessonFrontmatter>("lesson-frontmatter.schema.json"),
        named::<Vec<LexiconEntry>>("lexicon.schema.json"),
        named::<Vec<Rule>>("rules.schema.json"),
        named::<Vec<QuizItem>>("quiz.schema.json"),
        named::<ExamSpec>("exam.schema.json"),
        named::<TimingsOverride>("timings-override.schema.json"),
        // Пакет `.mpt` (§3).
        named::<Manifest>("package-manifest.schema.json"),
        named::<CompiledLexicon>("package-lexicon.schema.json"),
        named::<CompiledLesson>("package-lesson.schema.json"),
        named::<CompiledExam>("package-exam.schema.json"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_file_names_are_unique_and_suffixed() {
        let schemas = course_format_schemas();
        let mut names: Vec<_> = schemas.iter().map(|s| s.file_name).collect();
        assert!(names.iter().all(|n| n.ends_with(".schema.json")));
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), schemas.len());
    }

    #[test]
    fn source_schemas_reject_unknown_properties() {
        let schemas = course_format_schemas();
        let course = schemas
            .iter()
            .find(|s| s.file_name == "course.schema.json")
            .map(|s| s.schema.as_value());
        assert_eq!(
            course.and_then(|v| v.get("additionalProperties")),
            Some(&serde_json::Value::Bool(false))
        );
    }
}
