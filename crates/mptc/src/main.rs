//! `mptc` — CLI-компилятор курсов My Personal Tutor.
//!
//! Подкоманды: `schema --out <dir>` (T-101), `check <dir> [--json]` (T-103),
//! `media <dir>` (T-104), `tts <dir>` и `tts --say …` (T-108.4), `build <dir>` (T-106).
//! `align` появится в T-105.

mod build;
mod check;
mod course;
mod media;
mod schema;
mod tts;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use mpt_core::align::MIN_COVERAGE;

use course::{LoadError, LoadedCourse};
use media::MediaCache;
use tts::TtsCache;
use tts::voice::{VoiceReport, say, voice_course};

/// Код выхода при ошибке использования CLI (как у `clap`).
const USAGE_ERROR: u8 = 2;

const USAGE: &str = "usage: mptc [--version | --help]\n       mptc schema --out <dir>\n       mptc check <dir> [--json]\n       mptc media <dir>\n       mptc tts <dir>\n       mptc tts --say <text> --voice <id> -o <base>\n       mptc build <dir> [-o <file>]";

/// Результат разбора аргументов командной строки.
#[derive(Debug, PartialEq, Eq)]
enum Action {
    Version,
    Help,
    /// Записать JSON Schema формата курса в каталог.
    Schema {
        out: PathBuf,
    },
    /// Проверить курс в каталоге.
    Check {
        dir: PathBuf,
        json: bool,
    },
    /// Перекодировать медиа курса в контент-адресуемый кэш.
    Media {
        dir: PathBuf,
    },
    /// Озвучить курс или одну фразу.
    Tts(TtsAction),
    /// Собрать курс в пакет `.mpt`.
    Build {
        dir: PathBuf,
        out: Option<PathBuf>,
    },
}

/// Режим `mptc tts`.
#[derive(Debug, PartialEq, Eq)]
enum TtsAction {
    /// Озвучить курс в каталоге.
    Course { dir: PathBuf },
    /// Отладочный синтез одной фразы.
    Say {
        text: String,
        voice: String,
        out: PathBuf,
    },
}

/// Ошибка разбора аргументов.
#[derive(Debug, PartialEq, Eq)]
enum ArgsError {
    Missing,
    MissingValue(&'static str),
    Unknown(String),
}

impl std::fmt::Display for ArgsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing => write!(f, "mptc: missing argument\n{USAGE}"),
            Self::MissingValue(flag) => write!(f, "mptc: {flag} requires a value\n{USAGE}"),
            Self::Unknown(arg) => write!(f, "mptc: unknown argument '{arg}'\n{USAGE}"),
        }
    }
}

/// Разбирает аргументы (без имени программы).
///
/// Принимает `OsString`, а не `String`: `std::env::args()` паникует на аргументах не в UTF-8,
/// а пути на Linux могут быть не в UTF-8.
fn parse_args<I: IntoIterator<Item = OsString>>(args: I) -> Result<Action, ArgsError> {
    let mut args = args.into_iter();
    let first = args.next().ok_or(ArgsError::Missing)?;
    let action = match first.to_str() {
        Some("--version" | "-V") => Action::Version,
        Some("--help" | "-h") => Action::Help,
        Some("schema") => parse_schema_args(&mut args)?,
        Some("check") => parse_check_args(&mut args)?,
        Some("media") => parse_media_args(&mut args)?,
        Some("tts") => parse_tts_args(&mut args)?,
        Some("build") => parse_build_args(&mut args)?,
        _ => return Err(unknown(&first)),
    };
    match args.next() {
        None => Ok(action),
        Some(extra) => Err(unknown(&extra)),
    }
}

/// `schema --out <dir>`; ровно один флаг `--out`.
fn parse_schema_args(args: &mut impl Iterator<Item = OsString>) -> Result<Action, ArgsError> {
    let flag = args.next().ok_or(ArgsError::MissingValue("--out"))?;
    if flag.to_str() != Some("--out") {
        return Err(unknown(&flag));
    }
    let out = args.next().ok_or(ArgsError::MissingValue("--out"))?;
    Ok(Action::Schema {
        out: PathBuf::from(out),
    })
}

/// `check <dir> [--json]`; `--json` — до или после каталога.
fn parse_check_args(args: &mut impl Iterator<Item = OsString>) -> Result<Action, ArgsError> {
    let mut dir = None;
    let mut json = false;
    for arg in args {
        if arg.to_str() == Some("--json") {
            json = true;
            continue;
        }
        if arg.to_string_lossy().starts_with('-') {
            return Err(unknown(&arg));
        }
        if dir.is_some() {
            return Err(unknown(&arg));
        }
        dir = Some(PathBuf::from(arg));
    }
    let dir = dir.ok_or(ArgsError::Missing)?;
    Ok(Action::Check { dir, json })
}

/// `media <dir>`; ровно один позиционный аргумент, флагов нет.
fn parse_media_args(args: &mut impl Iterator<Item = OsString>) -> Result<Action, ArgsError> {
    let mut dir = None;
    for arg in args {
        if arg.to_string_lossy().starts_with('-') {
            return Err(unknown(&arg));
        }
        if dir.is_some() {
            return Err(unknown(&arg));
        }
        dir = Some(PathBuf::from(arg));
    }
    let dir = dir.ok_or(ArgsError::Missing)?;
    Ok(Action::Media { dir })
}

/// `tts <dir>` или `tts --say <text> --voice <id> -o|--out <base>`; флаги в любом порядке.
fn parse_tts_args(args: &mut impl Iterator<Item = OsString>) -> Result<Action, ArgsError> {
    let mut dir = None;
    let mut say_text = None;
    let mut voice = None;
    let mut out = None;

    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--say") => {
                if say_text.is_some() {
                    return Err(unknown(&arg));
                }
                let value = args.next().ok_or(ArgsError::MissingValue("--say"))?;
                say_text = Some(value.to_string_lossy().into_owned());
            }
            Some("--voice") => {
                if voice.is_some() {
                    return Err(unknown(&arg));
                }
                let value = args.next().ok_or(ArgsError::MissingValue("--voice"))?;
                voice = Some(value.to_string_lossy().into_owned());
            }
            Some("-o" | "--out") => {
                if out.is_some() {
                    return Err(unknown(&arg));
                }
                let value = args.next().ok_or(ArgsError::MissingValue("--out"))?;
                out = Some(PathBuf::from(value));
            }
            _ if arg.to_string_lossy().starts_with('-') => return Err(unknown(&arg)),
            _ => {
                if dir.is_some() {
                    return Err(unknown(&arg));
                }
                dir = Some(PathBuf::from(arg));
            }
        }
    }

    if say_text.is_some() || voice.is_some() || out.is_some() {
        if say_text.is_none() {
            return Err(ArgsError::MissingValue("--say"));
        }
        let voice = voice.ok_or(ArgsError::MissingValue("--voice"))?;
        let out = out.ok_or(ArgsError::MissingValue("--out"))?;
        if let Some(dir) = dir {
            return Err(ArgsError::Unknown(dir.to_string_lossy().into_owned()));
        }
        return Ok(Action::Tts(TtsAction::Say {
            text: say_text.unwrap_or_default(),
            voice,
            out,
        }));
    }

    let dir = dir.ok_or(ArgsError::Missing)?;
    Ok(Action::Tts(TtsAction::Course { dir }))
}

/// `build <dir> [-o <file>]`; флаг `-o` может стоять до или после каталога.
fn parse_build_args(args: &mut impl Iterator<Item = OsString>) -> Result<Action, ArgsError> {
    let mut dir = None;
    let mut out = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("-o") => {
                if out.is_some() {
                    return Err(unknown(&arg));
                }
                let value = args.next().ok_or(ArgsError::MissingValue("-o"))?;
                out = Some(PathBuf::from(value));
            }
            _ if arg.to_string_lossy().starts_with('-') => return Err(unknown(&arg)),
            _ => {
                if dir.is_some() {
                    return Err(unknown(&arg));
                }
                dir = Some(PathBuf::from(arg));
            }
        }
    }
    let dir = dir.ok_or(ArgsError::Missing)?;
    Ok(Action::Build { dir, out })
}

fn unknown(arg: &OsString) -> ArgsError {
    ArgsError::Unknown(arg.to_string_lossy().into_owned())
}

/// Строка, которую печатает `mptc --version`.
fn version_line() -> String {
    format!("mptc {}", env!("CARGO_PKG_VERSION"))
}

/// `mptc tts <dir>` или `mptc tts --say …`.
fn run_tts(action: TtsAction) -> ExitCode {
    match action {
        TtsAction::Course { dir } => run_tts_course(&dir),
        TtsAction::Say { text, voice, out } => run_tts_say(&text, &voice, &out),
    }
}

/// Загружает курс для `tts`/`build`: при ошибке печатает отчёт как `mptc check` и `None`.
pub(crate) fn load_course_report(root: &Path) -> Option<LoadedCourse> {
    match course::load_course(root) {
        Ok((course, report)) => {
            print!("{}", check::render_human(&check::root_label(root), &report));
            Some(course)
        }
        Err(LoadError::NotADirectory(message)) => {
            eprintln!("mptc: {message}");
            None
        }
        Err(LoadError::Invalid(report)) => {
            print!("{}", check::render_human(&check::root_label(root), &report));
            eprintln!(
                "mptc: {} errors, {} warnings",
                report.errors(),
                report.warnings()
            );
            None
        }
    }
}

/// Печатает покрытие таймкодами; `false`, если хотя бы один урок ниже `MIN_COVERAGE`.
pub(crate) fn print_coverage(report: &VoiceReport) -> bool {
    let mut below = Vec::new();
    for coverage in &report.lessons {
        if coverage.total == 0 {
            println!("{}: no synthesized reading", coverage.dir);
            continue;
        }
        let percent = coverage.ratio() * 100.0;
        println!(
            "{}: {percent:.1}% ({}/{} words)",
            coverage.dir, coverage.matched, coverage.total
        );
        if coverage.ratio() < MIN_COVERAGE {
            below.push((coverage, percent));
        }
    }
    eprintln!(
        "mptc: {} lessons, {} lexicon entries voiced, {} below 95% coverage",
        report.lessons.len(),
        report.entry_audio.len(),
        below.len()
    );
    if !below.is_empty() {
        for (coverage, percent) in &below {
            eprintln!(
                "mptc: {}: coverage {percent:.1}% < 95%: fix the text or add timings.override.yaml",
                coverage.dir
            );
        }
    }
    below.is_empty()
}

/// `mptc tts <dir>`: озвучить курс, напечатать покрытие и проверить порог 95%.
fn run_tts_course(root: &Path) -> ExitCode {
    let mut course = match load_course_report(root) {
        Some(course) => course,
        None => return ExitCode::FAILURE,
    };

    let absolute = std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf());
    let mut tts = TtsCache::new(absolute.join(".mptc-cache/tts"), None);
    let mut media = MediaCache::new(absolute.join(".mptc-cache/media"), None);
    let report = match voice_course(&mut course, &mut tts, &mut media) {
        Ok(report) => report,
        Err(err) => {
            eprintln!("mptc: {err}");
            return ExitCode::FAILURE;
        }
    };

    if !print_coverage(&report) {
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// `mptc tts --say <text> --voice <id> -o <base>`.
fn run_tts_say(text: &str, voice: &str, base: &Path) -> ExitCode {
    let current = match std::env::current_dir() {
        Ok(current) => current,
        Err(err) => {
            eprintln!("mptc: {err}");
            return ExitCode::FAILURE;
        }
    };
    let mut tts = TtsCache::new(current.join(".mptc-cache/tts"), None);
    let mut media = MediaCache::new(current.join(".mptc-cache/media"), None);
    let coverage = match say(text, voice, base, &mut tts, &mut media) {
        Ok(coverage) => coverage,
        Err(err) => {
            eprintln!("mptc: {err}");
            return ExitCode::FAILURE;
        }
    };

    let audio = append_extension(base, "m4a");
    let json = append_extension(base, "json");
    let duration = std::fs::read_to_string(&json)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|document| document["audio"]["duration"].as_f64())
        .unwrap_or(0.0);
    println!(
        "wrote {} and {} ({}/{} words, {duration:.2} s)",
        audio.display(),
        json.display(),
        coverage.matched,
        coverage.total
    );
    ExitCode::SUCCESS
}

/// Дописывает расширение к имени файла (`speech` → `speech.m4a`).
fn append_extension(base: &Path, extension: &str) -> PathBuf {
    let mut name = base.as_os_str().to_os_string();
    name.push(".");
    name.push(extension);
    PathBuf::from(name)
}

fn main() -> ExitCode {
    match parse_args(std::env::args_os().skip(1)) {
        Ok(Action::Version) => {
            println!("{}", version_line());
            ExitCode::SUCCESS
        }
        Ok(Action::Help) => {
            println!("{}\n{USAGE}", version_line());
            ExitCode::SUCCESS
        }
        Ok(Action::Schema { out }) => match schema::write_schemas(&out) {
            Ok(written) => {
                println!("mptc: wrote {written} schemas to {}", out.display());
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("mptc: {err}");
                ExitCode::FAILURE
            }
        },
        Ok(Action::Check { dir, json }) => check::run(&dir, json),
        Ok(Action::Media { dir }) => media::run(&dir),
        Ok(Action::Tts(action)) => run_tts(action),
        Ok(Action::Build { dir, out }) => build::run(&dir, out.as_deref()),
        Err(err) => {
            eprintln!("{err}");
            ExitCode::from(USAGE_ERROR)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn parses_long_and_short_version_flags() {
        assert_eq!(parse_args(args(&["--version"])), Ok(Action::Version));
        assert_eq!(parse_args(args(&["-V"])), Ok(Action::Version));
    }

    #[test]
    fn parses_long_and_short_help_flags() {
        assert_eq!(parse_args(args(&["--help"])), Ok(Action::Help));
        assert_eq!(parse_args(args(&["-h"])), Ok(Action::Help));
    }

    #[test]
    fn rejects_unknown_and_extra_arguments() {
        assert_eq!(
            parse_args(args(&["--frobnicate"])),
            Err(ArgsError::Unknown("--frobnicate".into()))
        );
        assert_eq!(
            parse_args(args(&["--version", "x"])),
            Err(ArgsError::Unknown("x".into()))
        );
        assert_eq!(parse_args(args(&[])), Err(ArgsError::Missing));
    }

    #[test]
    fn parses_schema_out_dir() {
        assert_eq!(
            parse_args(args(&["schema", "--out", "schemas"])),
            Ok(Action::Schema {
                out: PathBuf::from("schemas")
            })
        );
    }

    #[test]
    fn parses_check_dir_and_json_flag() {
        assert_eq!(
            parse_args(args(&["check", "x"])),
            Ok(Action::Check {
                dir: PathBuf::from("x"),
                json: false,
            })
        );
        assert_eq!(
            parse_args(args(&["check", "x", "--json"])),
            Ok(Action::Check {
                dir: PathBuf::from("x"),
                json: true,
            })
        );
        assert_eq!(
            parse_args(args(&["check", "--json", "x"])),
            Ok(Action::Check {
                dir: PathBuf::from("x"),
                json: true,
            })
        );
    }

    #[test]
    fn check_rejects_missing_and_extra_arguments() {
        assert_eq!(parse_args(args(&["check"])), Err(ArgsError::Missing));
        assert_eq!(
            parse_args(args(&["check", "x", "y"])),
            Err(ArgsError::Unknown("y".into()))
        );
        assert_eq!(
            parse_args(args(&["check", "x", "--verbose"])),
            Err(ArgsError::Unknown("--verbose".into()))
        );
    }

    #[test]
    fn media_requires_exactly_one_directory() {
        assert_eq!(
            parse_args(args(&["media", "x"])),
            Ok(Action::Media {
                dir: PathBuf::from("x")
            })
        );
        assert_eq!(parse_args(args(&["media"])), Err(ArgsError::Missing));
        assert_eq!(
            parse_args(args(&["media", "x", "y"])),
            Err(ArgsError::Unknown("y".into()))
        );
        assert_eq!(
            parse_args(args(&["media", "x", "--json"])),
            Err(ArgsError::Unknown("--json".into()))
        );
    }

    #[test]
    fn parses_tts_course_and_say_in_any_flag_order() {
        assert_eq!(
            parse_args(args(&["tts", "x"])),
            Ok(Action::Tts(TtsAction::Course {
                dir: PathBuf::from("x")
            }))
        );
        let say = || {
            Ok(Action::Tts(TtsAction::Say {
                text: "hi".into(),
                voice: "en_GB-alba-medium".into(),
                out: PathBuf::from("out"),
            }))
        };
        assert_eq!(
            parse_args(args(&[
                "tts",
                "--say",
                "hi",
                "--voice",
                "en_GB-alba-medium",
                "-o",
                "out"
            ])),
            say()
        );
        assert_eq!(
            parse_args(args(&[
                "tts",
                "--voice",
                "en_GB-alba-medium",
                "--out",
                "out",
                "--say",
                "hi"
            ])),
            say()
        );
        assert_eq!(
            parse_args(args(&[
                "tts",
                "-o",
                "out",
                "--say",
                "hi",
                "--voice",
                "en_GB-alba-medium"
            ])),
            say()
        );
    }

    #[test]
    fn tts_rejects_incomplete_and_extra_arguments() {
        assert_eq!(parse_args(args(&["tts"])), Err(ArgsError::Missing));
        assert_eq!(
            parse_args(args(&["tts", "--say"])),
            Err(ArgsError::MissingValue("--say"))
        );
        assert_eq!(
            parse_args(args(&["tts", "--say", "hi"])),
            Err(ArgsError::MissingValue("--voice"))
        );
        assert_eq!(
            parse_args(args(&["tts", "--say", "hi", "--voice", "v"])),
            Err(ArgsError::MissingValue("--out"))
        );
        assert_eq!(
            parse_args(args(&[
                "tts", "--say", "hi", "x", "--voice", "v", "-o", "out"
            ])),
            Err(ArgsError::Unknown("x".into()))
        );
        assert_eq!(
            parse_args(args(&["tts", "--voice", "v", "-o", "out", "--json"])),
            Err(ArgsError::Unknown("--json".into()))
        );
        assert_eq!(
            parse_args(args(&["tts", "x", "y"])),
            Err(ArgsError::Unknown("y".into()))
        );
    }

    #[test]
    fn schema_requires_out_value() {
        assert_eq!(
            parse_args(args(&["schema"])),
            Err(ArgsError::MissingValue("--out"))
        );
        assert_eq!(
            parse_args(args(&["schema", "--out"])),
            Err(ArgsError::MissingValue("--out"))
        );
        assert_eq!(
            parse_args(args(&["schema", "--dir", "x"])),
            Err(ArgsError::Unknown("--dir".into()))
        );
        assert_eq!(
            parse_args(args(&["schema", "--out", "x", "y"])),
            Err(ArgsError::Unknown("y".into()))
        );
    }
}
