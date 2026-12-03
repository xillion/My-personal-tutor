//! Разбор `lesson.md` в AST урока [`CompiledLesson`] (ADR-04, ADR-05, ADR-27).
//!
//! Конвейер: frontmatter (YAML) → секции по контейнерам `::: kind` → Markdown
//! (`pulldown-cmark`) → спаны `[…]{…}` → для `reading` токенизация ([`crate::tokenize`]),
//! предложения и `tid`. Ссылки `w|p|t|f|rule`, `\htmlData{t=…}` и `practice {items=…}`
//! разрешаются по [`LessonContext`]; пути медиа остаются путями исходника и перечисляются в
//! [`ParsedLesson::media`] — их перекодирует и переписывает сборка (T-104, T-106).
//!
//! IO нет: исходник и словарь передаёт вызывающий (`mptc`, dev-режим T-203).

// Заглушки T-102.1: внутренние типы ещё не используются. Снимается в T-102.5.
#![allow(dead_code)]

mod attrs;
mod blocks;
mod diag;
mod inline;
mod lexindex;
mod reading;
mod source;

use std::collections::HashSet;

pub use diag::{Diagnostic, DiagnosticKind, Pos, Severity};
pub use source::parse_yaml;

use self::diag::LineIndex;
use self::lexindex::LexIndex;
use self::source::Section;
use crate::model::{CompiledLesson, LessonFrontmatter, LexiconEntry, QuizItem, Rule};

/// Предельный размер `lesson.md` и YAML-файла исходника, байт (4 МиБ).
pub const MAX_SOURCE_BYTES: usize = 4 << 20;

/// Предельная вложенность спанов, выделений и списков.
pub const MAX_NESTING: usize = 32;

/// Данные курса, нужные для разбора урока.
#[derive(Debug, Clone, Copy)]
pub struct LessonContext<'a> {
    /// Id курса (reverse-DNS) — префикс UID элементов.
    pub course_id: &'a str,
    /// `content_lang` курса — язык `reading` без атрибута `lang`.
    pub content_lang: &'a str,
    /// Все элементы словаря курса.
    pub entries: &'a [LexiconEntry],
    /// Правила словаря курса.
    pub rules: &'a [Rule],
    /// Упражнения `quiz.yaml` этого урока (пусто, если файла нет).
    pub quiz: &'a [QuizItem],
}

/// Вид медиафайла, на который ссылается урок.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaKind {
    /// `reading {audio=…}`.
    Audio,
    /// `![…](…)`.
    Image,
}

/// Использование медиафайла в уроке.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaUse {
    /// Путь как в исходнике, относительно папки урока.
    pub path: String,
    /// Вид.
    pub kind: MediaKind,
    /// Позиция в `lesson.md`.
    pub pos: Pos,
}

/// Результат успешного разбора.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedLesson {
    /// AST урока. `quiz` пуст (заполняет сборка, T-106); `src` картинок и аудио — пути
    /// исходника; `AudioRef::duration` = 0.0 до перекодирования (T-104); таймкоды `t` пусты
    /// до выравнивания (T-105).
    pub lesson: CompiledLesson,
    /// Медиафайлы в порядке документа (с повторами).
    pub media: Vec<MediaUse>,
    /// Предупреждения по позиции.
    pub warnings: Vec<Diagnostic>,
}

/// Изменяемое состояние разбора одного урока.
pub(crate) struct Cx<'a> {
    /// Полный исходник `lesson.md`.
    pub(crate) source: &'a str,
    /// Индекс строк исходника.
    pub(crate) idx: LineIndex<'a>,
    /// Контекст курса.
    pub(crate) ctx: &'a LessonContext<'a>,
    /// Индекс словаря.
    pub(crate) lex: LexIndex<'a>,
    /// Ошибки и предупреждения в порядке обнаружения.
    pub(crate) diags: Vec<Diagnostic>,
    /// Медиафайлы в порядке документа.
    pub(crate) media: Vec<MediaUse>,
    /// Номер следующего предложения (`s{N}`), сквозной по всем `reading` урока.
    pub(crate) next_sentence: u32,
    /// Нормализованные слова, о которых уже выдано предупреждение.
    pub(crate) warned_words: HashSet<String>,
}

/// Разбирает `lesson.md`.
///
/// `Ok` — урок без ошибок (предупреждения в [`ParsedLesson::warnings`]). `Err` — все
/// диагностики (ошибки и предупреждения), отсортированные по позиции; среди них есть хотя бы
/// одна ошибка. Не паникует на любом входе. Сложность — линейная по длине исходника
/// (с точностью до `log` в позициях диагностик).
pub fn parse_lesson(
    source: &str,
    ctx: &LessonContext<'_>,
) -> Result<ParsedLesson, Vec<Diagnostic>> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err(vec![Diagnostic {
            pos: Pos { line: 1, col: 1 },
            kind: DiagnosticKind::TooLarge {
                size: source.len(),
                max: MAX_SOURCE_BYTES,
            },
        }]);
    }
    let idx = LineIndex::new(source);
    let Some(fm) = source::split_frontmatter(source) else {
        return Err(vec![idx.diag(0, DiagnosticKind::FrontmatterMissing)]);
    };

    let mut diags = Vec::new();
    let yaml = source.get(fm.yaml.clone()).unwrap_or("");
    let front = match parse_yaml::<LessonFrontmatter>(yaml) {
        Ok(front) => Some(front),
        Err(mut d) => {
            // Позиция ошибки — относительно YAML; YAML начинается с колонки 1 своей строки.
            d.pos.line = d
                .pos
                .line
                .saturating_add(idx.pos(fm.yaml.start).line.saturating_sub(1));
            diags.push(d);
            None
        }
    };

    let (sections, section_diags) = source::scan_sections(source, fm.body.clone(), &idx);
    diags.extend(section_diags);

    let mut cx = Cx {
        source,
        idx,
        ctx,
        lex: LexIndex::new(ctx),
        diags,
        media: Vec::new(),
        next_sentence: 0,
        warned_words: HashSet::new(),
    };
    let mut blocks = Vec::new();
    for section in sections {
        match section {
            Section::Markdown { range } => {
                let parsed = blocks::parse_markdown(&mut cx, range);
                blocks.extend(parsed);
            }
            Section::Container {
                kind,
                attrs,
                body,
                offset,
            } => {
                if let Some(block) = blocks::lower_container(&mut cx, kind, &attrs, body, offset) {
                    blocks.push(block);
                }
            }
        }
    }

    let mut diags = cx.diags;
    diags.sort_by_key(|d| d.pos);
    let has_errors = diags.iter().any(|d| d.severity() == Severity::Error);
    match front {
        Some(front) if !has_errors => Ok(ParsedLesson {
            lesson: CompiledLesson {
                id: front.id,
                title: front.title,
                objectives: front.objectives,
                blocks,
                quiz: Vec::new(),
            },
            media: cx.media,
            warnings: diags,
        }),
        _ => Err(diags),
    }
}
