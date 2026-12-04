//! Снимок исходников курса для `mptc check` и вывод результата (`docs/02_COURSE_FORMAT.md` §2).

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use mpt_core::markup::{DiagnosticKind, MAX_SOURCE_BYTES, Pos};
use mpt_core::validate::{
    CheckReport, CourseDiagnostic, CourseDiagnosticKind, CourseSources, check_course,
};
use serde_json::{Value, json};

/// Позиция «файл целиком»: 1:1.
const P1: Pos = Pos { line: 1, col: 1 };

/// Предельная вложенность каталогов курса.
const MAX_DEPTH: usize = 16;

/// Предельное число файлов курса.
const MAX_FILES: usize = 10_000;

/// Собирает снимок исходников: обход каталога без симлинков и скрытых файлов.
///
/// Ошибки чтения и пределы обхода — диагностики `io.error`/`markup.too_large`; они
/// возвращаются вместе со снимком. `Err` — только если `root` не каталог или недоступен.
pub(crate) fn load(root: &Path) -> Result<(CourseSources, Vec<CourseDiagnostic>), String> {
    let meta = fs::metadata(root).map_err(|_| format!("{}: not a directory", root.display()))?;
    if !meta.is_dir() {
        return Err(format!("{}: not a directory", root.display()));
    }

    let mut sources = CourseSources::default();
    let mut diagnostics = Vec::new();
    let mut stack: Vec<(PathBuf, String, usize)> = vec![(root.to_path_buf(), String::new(), 0)];

    while let Some((dir, rel, depth)) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(err) => {
                diagnostics.push(io_diag(dir_label(&rel, root), err.to_string()));
                continue;
            }
        };

        let mut names = Vec::new();
        for entry in entries {
            match entry {
                Ok(entry) => names.push(entry.file_name()),
                Err(err) => diagnostics.push(io_diag(dir_label(&rel, root), err.to_string())),
            }
        }
        names.sort();

        for name in names {
            let Some(name) = name.to_str() else {
                let rel_path = join_rel(&rel, &name.to_string_lossy());
                diagnostics.push(io_diag(rel_path, "file name is not valid UTF-8"));
                continue;
            };
            if name.starts_with('.') {
                continue;
            }

            let rel_path = join_rel(&rel, name);
            let abs_path = dir.join(name);
            let meta = match fs::symlink_metadata(&abs_path) {
                Ok(meta) => meta,
                Err(err) => {
                    diagnostics.push(io_diag(rel_path, err.to_string()));
                    continue;
                }
            };
            if meta.file_type().is_symlink() {
                continue;
            }

            if meta.is_dir() {
                let next_depth = depth + 1;
                if next_depth > MAX_DEPTH {
                    diagnostics.push(io_diag(rel_path, "directory nesting is deeper than 16"));
                    continue;
                }
                stack.push((abs_path, rel_path, next_depth));
            } else if meta.is_file() {
                if sources.files.len() >= MAX_FILES {
                    diagnostics.push(io_diag(rel_path, "more than 10000 files"));
                    return Ok((sources, diagnostics));
                }
                sources.files.insert(rel_path.clone());
                if is_text_file(name) {
                    let size = usize::try_from(meta.len()).unwrap_or(usize::MAX);
                    if size > MAX_SOURCE_BYTES {
                        diagnostics.push(CourseDiagnostic {
                            file: rel_path,
                            pos: P1,
                            kind: CourseDiagnosticKind::Markup(DiagnosticKind::TooLarge {
                                size,
                                max: MAX_SOURCE_BYTES,
                            }),
                        });
                        continue;
                    }
                    match fs::read(&abs_path) {
                        Ok(bytes) => match String::from_utf8(bytes) {
                            Ok(text) => {
                                sources.texts.insert(rel_path, text);
                            }
                            Err(_) => {
                                diagnostics.push(io_diag(rel_path, "file is not valid UTF-8"));
                            }
                        },
                        Err(err) => diagnostics.push(io_diag(rel_path, err.to_string())),
                    }
                }
            }
        }
    }

    Ok((sources, diagnostics))
}

/// Печатает по строке на диагностику (`file:line:col: severity: code: message`).
pub(crate) fn render_human(root: &str, report: &CheckReport) -> String {
    let mut out = String::new();
    for d in &report.diagnostics {
        let _ = writeln!(
            out,
            "{root}/{}:{}: {}: {}: {}",
            d.file,
            d.pos,
            d.severity(),
            d.code(),
            d.kind
        );
    }
    out
}

/// Печатает один JSON-документ схемы `02_COURSE_FORMAT.md` §2.2.
pub(crate) fn render_json(root: &str, report: &CheckReport) -> String {
    let diagnostics: Vec<Value> = report
        .diagnostics
        .iter()
        .map(|d| {
            json!({
                "file": d.file,
                "line": d.pos.line,
                "col": d.pos.col,
                "severity": d.severity().as_str(),
                "code": d.code(),
                "message": d.kind.to_string(),
            })
        })
        .collect();
    let document = json!({
        "format": 1,
        "root": root,
        "summary": {
            "errors": report.errors(),
            "warnings": report.warnings(),
        },
        "diagnostics": diagnostics,
    });
    match serde_json::to_string_pretty(&document) {
        Ok(text) => format!("{text}\n"),
        Err(_) => "{}\n".to_owned(),
    }
}

/// Загружает снимок, проверяет курс и печатает отчёт; код выхода — по наличию ошибок.
pub(crate) fn run(root: &Path, json: bool) -> ExitCode {
    let (sources, io_diagnostics) = match load(root) {
        Ok(loaded) => loaded,
        Err(message) => {
            eprintln!("mptc: {message}");
            return ExitCode::FAILURE;
        }
    };

    let mut report = check_course(&sources);
    report.diagnostics.extend(io_diagnostics);
    sort_report(&mut report);

    let root = root_label(root);
    if json {
        print!("{}", render_json(&root, &report));
    } else {
        print!("{}", render_human(&root, &report));
        eprintln!(
            "mptc: {} errors, {} warnings",
            report.errors(),
            report.warnings()
        );
    }

    if report.has_errors() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Сортирует диагностики как `mptc check`: по файлу, позиции и коду.
pub(crate) fn sort_report(report: &mut CheckReport) {
    report.diagnostics.sort_by(|a, b| {
        (a.file.as_str(), a.pos, a.code()).cmp(&(b.file.as_str(), b.pos, b.code()))
    });
}

/// Строка корня для вывода: без хвостовых разделителей, если это не оставляет пусто.
pub(crate) fn root_label(root: &Path) -> String {
    let text = root.to_string_lossy();
    let trimmed = text.trim_end_matches(|c| c == '/' || (cfg!(windows) && c == '\\'));
    if trimmed.is_empty() {
        text.into_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Относительный путь с разделителем `/`.
fn join_rel(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_owned()
    } else {
        format!("{prefix}/{name}")
    }
}

/// Метка каталога для диагностики: относительный путь или сам корень.
fn dir_label(rel: &str, root: &Path) -> String {
    if rel.is_empty() {
        root.to_string_lossy().into_owned()
    } else {
        rel.to_owned()
    }
}

/// Исходники читаются только из `*.yaml` и `*.md` (в нижнем регистре).
fn is_text_file(name: &str) -> bool {
    name.ends_with(".yaml") || name.ends_with(".md")
}

/// Диагностика ввода-вывода в позиции 1:1.
fn io_diag(file: impl Into<String>, message: impl Into<String>) -> CourseDiagnostic {
    CourseDiagnostic {
        file: file.into(),
        pos: P1,
        kind: CourseDiagnosticKind::Io {
            message: message.into(),
        },
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use std::collections::BTreeSet;

    use super::*;

    /// Временный каталог теста; удаляется вызывающим.
    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mptc-check-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn skips_hidden_directories_and_files() {
        let dir = temp_dir("hidden");
        fs::create_dir_all(dir.join(".git")).expect("create hidden dir");
        fs::write(dir.join(".git/config"), "x").expect("write hidden file");
        fs::write(dir.join(".hidden.md"), "x").expect("write hidden file");
        fs::write(dir.join("lesson.md"), "x").expect("write lesson");

        let (sources, diagnostics) = load(&dir).expect("load");
        assert!(diagnostics.is_empty());
        assert_eq!(sources.files, BTreeSet::from(["lesson.md".to_owned()]));
        assert!(sources.texts.contains_key("lesson.md"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reports_invalid_utf8_in_markdown() {
        let dir = temp_dir("bad-utf8");
        fs::write(dir.join("bad.md"), [0xFF, 0xFE]).expect("write bad utf8");

        let (sources, diagnostics) = load(&dir).expect("load");
        assert_eq!(diagnostics.len(), 1);
        let d = &diagnostics[0];
        assert_eq!(d.file, "bad.md");
        assert_eq!(d.pos, P1);
        assert_eq!(d.code(), "io.error");
        assert_eq!(d.kind.to_string(), "file is not valid UTF-8");
        assert!(sources.files.contains("bad.md"));
        assert!(!sources.texts.contains_key("bad.md"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn lists_media_but_does_not_read_it_as_text() {
        let dir = temp_dir("media");
        fs::write(dir.join("note.txt"), "x").expect("write text");
        fs::write(dir.join("audio.wav"), [0u8; 4]).expect("write media");

        let (sources, diagnostics) = load(&dir).expect("load");
        assert!(diagnostics.is_empty());
        assert_eq!(
            sources.files,
            BTreeSet::from(["audio.wav".to_owned(), "note.txt".to_owned()])
        );
        assert!(sources.texts.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn relative_paths_use_forward_slashes() {
        let dir = temp_dir("paths");
        fs::create_dir_all(dir.join("lessons/01-knight/audio")).expect("create dirs");
        fs::write(dir.join("lessons/01-knight/lesson.md"), "x").expect("write lesson");
        fs::write(dir.join("lessons/01-knight/audio/story.wav"), "x").expect("write media");

        let (sources, diagnostics) = load(&dir).expect("load");
        assert!(diagnostics.is_empty());
        assert!(sources.files.contains("lessons/01-knight/lesson.md"));
        assert!(sources.files.contains("lessons/01-knight/audio/story.wav"));
        assert!(sources.files.iter().all(|path| !path.contains('\\')));
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_to_file_is_not_listed() {
        use std::os::unix::fs::symlink;

        let dir = temp_dir("symlink");
        fs::write(dir.join("real.md"), "x").expect("write real");
        symlink("real.md", dir.join("link.md")).expect("create symlink");

        let (sources, diagnostics) = load(&dir).expect("load");
        assert!(diagnostics.is_empty());
        assert!(sources.files.contains("real.md"));
        assert!(!sources.files.contains("link.md"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn render_human_is_one_line_per_diagnostic() {
        let report = CheckReport {
            diagnostics: vec![
                CourseDiagnostic {
                    file: "lessons/01/quiz.yaml".to_owned(),
                    pos: Pos { line: 3, col: 4 },
                    kind: CourseDiagnosticKind::NegativeTolerance,
                },
                CourseDiagnostic {
                    file: "lexicon/words.yaml".to_owned(),
                    pos: Pos { line: 1, col: 1 },
                    kind: CourseDiagnosticKind::UnusedEntry {
                        id: "knife".to_owned(),
                    },
                },
            ],
        };
        assert_eq!(
            render_human("courses/test", &report),
            "courses/test/lessons/01/quiz.yaml:3:4: error: quiz.negative_tolerance: `tolerance` must be >= 0\n\
             courses/test/lexicon/words.yaml:1:1: warning: lexicon.unused_entry: lexicon entry `knife` is not used by any lesson, quiz or entry\n"
        );
        assert_eq!(render_human("courses/test", &CheckReport::default()), "");
    }

    #[test]
    fn render_json_has_summary_and_diagnostics() {
        let report = CheckReport {
            diagnostics: vec![CourseDiagnostic {
                file: "lessons/01/quiz.yaml".to_owned(),
                pos: Pos { line: 3, col: 4 },
                kind: CourseDiagnosticKind::NegativeTolerance,
            }],
        };
        let expected = "{\n  \"diagnostics\": [\n    {\n      \"code\": \"quiz.negative_tolerance\",\n      \"col\": 4,\n      \"file\": \"lessons/01/quiz.yaml\",\n      \"line\": 3,\n      \"message\": \"`tolerance` must be >= 0\",\n      \"severity\": \"error\"\n    }\n  ],\n  \"format\": 1,\n  \"root\": \"courses/test\",\n  \"summary\": {\n    \"errors\": 1,\n    \"warnings\": 0\n  }\n}\n";
        assert_eq!(render_json("courses/test", &report), expected);
        assert_eq!(
            render_json("courses/test", &CheckReport::default()),
            "{\n  \"diagnostics\": [],\n  \"format\": 1,\n  \"root\": \"courses/test\",\n  \"summary\": {\n    \"errors\": 0,\n    \"warnings\": 0\n  }\n}\n"
        );
    }
}
