//! `mptc` — CLI-компилятор курсов My Personal Tutor.
//!
//! Подкоманды: `schema --out <dir>` (T-101), `check <dir> [--json]` (T-103),
//! `media <dir>` (T-104). `align`, `build` появятся в T-105, T-106.

mod check;
mod course;
mod media;
mod schema;
mod tts;

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

/// Код выхода при ошибке использования CLI (как у `clap`).
const USAGE_ERROR: u8 = 2;

const USAGE: &str = "usage: mptc [--version | --help]\n       mptc schema --out <dir>\n       mptc check <dir> [--json]\n       mptc media <dir>";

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

fn unknown(arg: &OsString) -> ArgsError {
    ArgsError::Unknown(arg.to_string_lossy().into_owned())
}

/// Строка, которую печатает `mptc --version`.
fn version_line() -> String {
    format!("mptc {}", env!("CARGO_PKG_VERSION"))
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
