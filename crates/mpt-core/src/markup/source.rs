//! Уровень исходника: frontmatter, YAML и разбиение тела урока на секции по контейнерам
//! `::: kind {attrs}` … `:::` (ADR-27 п. 3).

use std::ops::Range;

use serde::de::DeserializeOwned;
use serde_saphyr::{DefaultMessageFormatter, MessageFormatter as _};

use super::MAX_SOURCE_BYTES;
use super::attrs::Attr;
use super::diag::{Diagnostic, DiagnosticKind, LineIndex, Pos};

/// Части `lesson.md`: YAML frontmatter и тело (байтовые диапазоны в исходнике).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Frontmatter {
    /// YAML между строками `---` (без самих строк).
    pub(crate) yaml: Range<usize>,
    /// Всё после закрывающей строки `---`.
    pub(crate) body: Range<usize>,
}

/// Находит frontmatter: первая строка ровно `---` (допустимы `\r` и хвостовые пробелы, BOM
/// U+FEFF перед ней), закрывающая — следующая строка ровно `---`. `None` — frontmatter нет или
/// он не закрыт.
#[allow(clippy::todo)] // T-102.3
pub(crate) fn split_frontmatter(source: &str) -> Option<Frontmatter> {
    let _ = source;
    todo!("T-102.3")
}

/// Разбирает YAML в тип формата курса через `serde-saphyr` с лимитами по умолчанию
/// (`Options::default()` включает `Budget`).
///
/// Ошибка — `DiagnosticKind::Yaml` (сообщение без позиции и сниппета) с позицией из `Error::location()` (строка и колонка
/// относительно `yaml`), без позиции — `1:1`. Вход больше [`super::MAX_SOURCE_BYTES`] —
/// `TooLarge` в `1:1` без разбора.
pub fn parse_yaml<T: DeserializeOwned>(yaml: &str) -> Result<T, Diagnostic> {
    let start = Pos { line: 1, col: 1 };
    if yaml.len() > MAX_SOURCE_BYTES {
        return Err(Diagnostic {
            pos: start,
            kind: DiagnosticKind::TooLarge {
                size: yaml.len(),
                max: MAX_SOURCE_BYTES,
            },
        });
    }
    serde_saphyr::from_str(yaml).map_err(|e| {
        let pos = e.location().map_or(start, |l| Pos {
            line: u32::try_from(l.line()).unwrap_or(u32::MAX).max(1),
            col: u32::try_from(l.column()).unwrap_or(u32::MAX).max(1),
        });
        // Сообщение без «at line…» и сниппета: позицию несёт `Diagnostic::pos` (у frontmatter
        // её сдвигает `parse_lesson`). Управляющие символы экранируются, как в `Error::render`.
        let message = DefaultMessageFormatter
            .format_message(e.without_snippet())
            .escape_debug()
            .to_string();
        Diagnostic {
            pos,
            kind: DiagnosticKind::Yaml { message },
        }
    })
}

/// Вид контейнера формата v1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ContainerKind {
    /// `::: reading`.
    Reading,
    /// `::: theory`.
    Theory,
    /// `::: callout`.
    Callout,
    /// `::: practice`.
    Practice,
}

/// Секция тела урока.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Section {
    /// Обычный Markdown между контейнерами (может быть пустым или пробельным).
    Markdown {
        /// Байтовый диапазон в исходнике.
        range: Range<usize>,
    },
    /// Контейнер.
    Container {
        /// Вид.
        kind: ContainerKind,
        /// Атрибуты из строки открытия (пусто, если `{…}` нет).
        attrs: Vec<Attr>,
        /// Тело между строками открытия и закрытия.
        body: Range<usize>,
        /// Смещение первого `:` строки открытия.
        offset: usize,
    },
}

/// Делит тело урока (`body` — диапазон в `source`) на секции.
///
/// Строка открытия: с колонки 1 `:::`, пробелы, вид `[a-z]+`, необязательно пробелы и `{…}`,
/// хвостовые пробелы. Строка закрытия: `:::` и хвостовые пробелы. Ошибки (собираются все,
/// разбор продолжается): `UnknownContainer`, `NestedContainer`, `UnclosedContainer`,
/// `StrayContainerClose`, ошибки атрибутов. Сложность — линейная.
#[allow(clippy::todo)] // T-102.3
pub(crate) fn scan_sections(
    source: &str,
    body: Range<usize>,
    idx: &LineIndex<'_>,
) -> (Vec<Section>, Vec<Diagnostic>) {
    let _ = (source, body, idx);
    todo!("T-102.3")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::LessonFrontmatter;

    #[test]
    fn parse_yaml_reads_frontmatter() {
        let f: LessonFrontmatter = parse_yaml("id: knight\ntitle: { ru: Рыцарь }\n").unwrap();
        assert_eq!(f.id, "knight");
    }

    #[test]
    fn parse_yaml_reports_unknown_field_with_position() {
        let err = parse_yaml::<LessonFrontmatter>("id: knight\ntitle: { ru: x }\nextra: 1\n")
            .unwrap_err();
        assert_eq!(err.kind.code(), "yaml.invalid");
        assert_eq!(err.pos.line, 3, "{err}");
        assert!(!err.to_string().contains("at line"), "{err}");
    }
}
