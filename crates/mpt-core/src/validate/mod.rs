//! Валидация исходников курса целиком (`docs/02_COURSE_FORMAT.md` §2, ADR-28).
//!
//! Вход — снимок исходников [`CourseSources`]: тексты YAML/Markdown и список всех файлов
//! курса. Его собирает вызывающий (`mptc check`, позже dev-режим T-203); IO здесь нет.
//! Выход — [`CheckReport`]: диагностики с файлом, позицией `line:col`, серьёзностью и
//! стабильным кодом. Ошибки разметки урока приходят из [`crate::markup::parse_lesson`] как
//! [`CourseDiagnosticKind::Markup`] с кодами `markup.*`/`yaml.invalid`.

mod course;
mod items;
mod syntax;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::markup::{DiagnosticKind, Pos, Severity};

pub(crate) use self::syntax::is_well_formed_lang;
pub use self::syntax::{glob_match, is_course_id, is_semver, is_valid_id, resolve_path};
use crate::model::EntryKind;

/// Расширения аудио, которые принимает компилятор (перекодирует T-104), в нижнем регистре.
pub const AUDIO_EXTENSIONS: &[&str] = &["wav", "mp3", "m4a", "ogg", "opus", "flac"];

/// Расширения изображений, которые принимает компилятор (T-104), в нижнем регистре.
pub const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "svg"];

/// Снимок исходников курса.
///
/// Пути — относительно корня курса, разделитель `/`, без `.` и `..` (`lessons/01-knight/lesson.md`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CourseSources {
    /// Содержимое текстовых файлов `*.yaml` и `*.md`: путь → текст.
    pub texts: BTreeMap<String, String>,
    /// Все обычные файлы курса (включая ключи `texts`): по нему проверяется наличие медиа.
    pub files: BTreeSet<String>,
}

/// Результат проверки курса.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CheckReport {
    /// Диагностики, отсортированные по `(file, pos, code)`.
    pub diagnostics: Vec<CourseDiagnostic>,
}

impl CheckReport {
    /// Число ошибок.
    #[must_use]
    pub fn errors(&self) -> usize {
        self.count(Severity::Error)
    }

    /// Число предупреждений.
    #[must_use]
    pub fn warnings(&self) -> usize {
        self.count(Severity::Warning)
    }

    /// Есть ли ошибки (курс не собирается).
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.errors() > 0
    }

    fn count(&self, severity: Severity) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.severity() == severity)
            .count()
    }
}

/// Диагностика курса: файл, позиция и вид.
///
/// `Display` — `file:line:col: severity: code: message`, `file` — относительный путь.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{file}:{pos}: {severity}: {code}: {kind}", severity = kind.severity(), code = kind.code())]
pub struct CourseDiagnostic {
    /// Файл относительно корня курса (`/`-разделитель).
    pub file: String,
    /// Позиция в файле; `1:1`, если позиция неизвестна или относится к файлу целиком.
    pub pos: Pos,
    /// Вид.
    pub kind: CourseDiagnosticKind,
}

impl CourseDiagnostic {
    /// Серьёзность.
    #[must_use]
    pub const fn severity(&self) -> Severity {
        self.kind.severity()
    }

    /// Стабильный код.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.kind.code()
    }
}

/// Вид диагностики курса. Коды ([`CourseDiagnosticKind::code`]) стабильны: на них опираются
/// `mptc check --json` и тесты. Таблица правил — `02_COURSE_FORMAT.md` §2.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CourseDiagnosticKind {
    /// Диагностика разбора `lesson.md` или YAML (`markup.*`, `yaml.invalid`).
    #[error("{0}")]
    Markup(DiagnosticKind),
    /// Файл не прочитан (права, не UTF-8, глубина или число файлов сверх предела) — `mptc`.
    #[error("{message}")]
    Io {
        /// Описание.
        message: String,
    },
    /// Нет обязательного файла: `course.yaml`, `lesson.md` урока, файла экзамена.
    #[error("file `{path}` does not exist")]
    MissingFile {
        /// Ожидаемый путь относительно корня курса.
        path: String,
    },
    /// Путь недопустим: пустой, абсолютный, с адресом (`http:`), с `\`, выходит за корень
    /// курса или (в `course.yaml`) содержит `..`.
    #[error("invalid path `{path}`")]
    InvalidPath {
        /// Путь как в исходнике.
        path: String,
    },
    /// `format_version` не равна [`crate::model::FORMAT_VERSION`].
    #[error("unsupported format_version {found}, expected {expected}")]
    FormatVersion {
        /// Значение в `course.yaml`.
        found: u32,
        /// Поддерживаемая версия.
        expected: u32,
    },
    /// Id курса не reverse-DNS.
    #[error("course id `{id}` must be reverse-DNS: lowercase `[a-z0-9-]` labels joined by dots")]
    InvalidCourseId {
        /// Id.
        id: String,
    },
    /// Версия курса не semver.
    #[error("version `{version}` is not semver MAJOR.MINOR.PATCH")]
    InvalidVersion {
        /// Значение.
        version: String,
    },
    /// `age: [от, до]` с `от > до`.
    #[error("invalid age range [{from}, {to}]")]
    InvalidAge {
        /// От.
        from: u8,
        /// До.
        to: u8,
    },
    /// Id урока, элемента, псевдонима, правила, упражнения или экзамена не `[a-z0-9-]{1,64}`.
    #[error("id `{id}` must match [a-z0-9-] and be 1..=64 characters")]
    InvalidId {
        /// Id.
        id: String,
    },
    /// Id повторяется в своём пространстве имён (ADR-28).
    #[error("duplicate id `{id}`, first defined at {first}")]
    DuplicateId {
        /// Id.
        id: String,
        /// Первое определение: `file:line:col`.
        first: String,
    },
    /// Тег языка не BCP-47 из поддерживаемого подмножества (ADR-28).
    #[error("`{tag}` is not a well-formed BCP-47 language tag")]
    InvalidLang {
        /// Тег.
        tag: String,
    },
    /// В тексте для людей нет перевода на `ui_lang` курса (или он пуст).
    #[error("missing `{lang}` text in `{field}`")]
    MissingTranslation {
        /// `ui_lang` курса.
        lang: String,
        /// Поле: `title`, `prompt`, `translations`…
        field: &'static str,
    },
    /// Ссылка YAML на несуществующий элемент словаря (`targets`, `prompt_audio`,
    /// `objectives`, `parts`).
    #[error("unknown lexicon entry `{id}`")]
    UnknownEntry {
        /// Id.
        id: String,
    },
    /// Ссылка YAML на несуществующее правило (`rules` элемента словаря).
    #[error("unknown rule `{id}`")]
    UnknownRule {
        /// Id.
        id: String,
    },
    /// `prompt_audio` ссылается не на `word`/`phrase`.
    #[error("`prompt_audio` refers to a {kind:?} entry `{id}`; only word and phrase can be spoken")]
    EntryKindMismatch {
        /// Id.
        id: String,
        /// Фактический тип.
        kind: EntryKind,
    },
    /// Медиафайл не найден.
    #[error("media file `{path}` does not exist")]
    MissingMedia {
        /// Путь относительно корня курса.
        path: String,
    },
    /// Расширение медиафайла не из [`AUDIO_EXTENSIONS`]/[`IMAGE_EXTENSIONS`] для своего места.
    #[error("unsupported {expected} format: `{path}`")]
    UnsupportedMedia {
        /// Путь как в исходнике.
        path: String,
        /// `audio` или `image`.
        expected: &'static str,
    },
    /// Индекс ответа за пределами `options`.
    #[error("answer index {index} is out of range, there are {len} options")]
    AnswerOutOfRange {
        /// Индекс.
        index: u32,
        /// Число вариантов.
        len: usize,
    },
    /// Вариантов (`options`) или пар (`pairs`) меньше двух.
    #[error("at least {min} {what} required, found {found}")]
    TooFewOptions {
        /// `options` или `pairs`.
        what: &'static str,
        /// Минимум.
        min: usize,
        /// Фактически.
        found: usize,
    },
    /// Повтор варианта, индекса в `answers`, стороны пары или дистрактор, равный плитке.
    #[error("duplicate value `{value}` in `{field}`")]
    DuplicateValue {
        /// Поле: `options`, `answers`, `pairs`, `distractors`.
        field: &'static str,
        /// Значение.
        value: String,
    },
    /// Пустой список ответов или пустая (из пробелов) строка в `accept`/`tokens`/`answers`.
    #[error("`{field}` must not be empty or contain blank values")]
    EmptyAnswer {
        /// Поле.
        field: &'static str,
    },
    /// `NaN` или бесконечность в числе (`pass_ratio`, `start`, `end`).
    #[error("`{field}` must be a finite number")]
    NotFinite {
        /// Поле.
        field: &'static str,
    },
    /// `numeric.tolerance < 0`.
    #[error("`tolerance` must be >= 0")]
    NegativeTolerance,
    /// `numeric`: `answer`/`tolerance` не по грамматике чисел или вне диапазона (ADR-33 п. 3).
    #[error("`{field}` is not a valid number: `{value}`")]
    InvalidNumber {
        /// Поле: `answer`, `tolerance`.
        field: &'static str,
        /// Текст.
        value: String,
    },
    /// `numeric`: знаменатель дроби в `answer`/`tolerance` равен нулю.
    #[error("zero denominator in `{field}`: `{value}`")]
    ZeroDenominator {
        /// Поле: `answer`, `tolerance`.
        field: &'static str,
        /// Текст.
        value: String,
    },
    /// `numeric`: `reduced: true` без `form: fraction`.
    #[error("`reduced` requires `form: fraction`")]
    ReducedWithoutFraction,
    /// `numeric`: полей больше `NUMERIC_MAX_FIELDS`.
    #[error("too many answer fields: {found} > {max}")]
    TooManyFields {
        /// Максимум.
        max: usize,
        /// Фактически.
        found: usize,
    },
    /// `numeric` с `ordered: false`: у полей разные `unit`, `form` или `reduced`.
    #[error("unordered answer fields must share `unit`, `form` and `reduced`")]
    UnorderedFieldsDiffer,
    /// `pass_ratio` вне `[0, 1]`.
    #[error("`pass_ratio` must be within 0..=1")]
    PassRatioOutOfRange,
    /// `time_limit_min: 0`.
    #[error("`time_limit_min` must be > 0")]
    InvalidTimeLimit,
    /// `from` пула не совпал ни с одним `quiz.yaml` уроков курса.
    #[error("pool `{from}` matches no quiz.yaml of course lessons")]
    PoolNoMatch {
        /// Шаблон.
        from: String,
    },
    /// `pick` равен 0 или больше числа подходящих упражнений.
    #[error("pool picks {pick} items but {available} are available")]
    PickOutOfRange {
        /// `pick`.
        pick: u32,
        /// Подходящих упражнений.
        available: usize,
    },
    /// Таймкод правки: `start < 0` или `start > end`.
    #[error("invalid timing for `{tid}`: need 0 <= start <= end")]
    InvalidTiming {
        /// `tid`.
        tid: String,
    },
    /// `tid` правки не найден среди слов `reading` урока.
    #[error("unknown token id `{tid}`")]
    UnknownTid {
        /// `tid`.
        tid: String,
    },
    /// `tid` правки повторяется в файле.
    #[error("duplicate override for `{tid}`")]
    DuplicateTid {
        /// `tid`.
        tid: String,
    },
    /// Предупреждение: элемент словаря нигде не используется (ADR-28).
    #[error("lexicon entry `{id}` is not used by any lesson, quiz or entry")]
    UnusedEntry {
        /// Id.
        id: String,
    },
    /// У `reading` записанное аудио: до T-105 оно не собирается — нет таймкодов слов (ADR-29
    /// п. 6). Позиция — атрибут `audio` блока.
    #[error(
        "recorded reading audio `{path}` is not supported yet: remove `audio` and the block will be synthesized"
    )]
    RecordedAudio {
        /// Путь как в исходнике.
        path: String,
    },
    /// Голос в `tts.voices` не из белого списка [`crate::model::TTS_VOICES`].
    #[error("TTS voice `{voice}` is not allowed; allowed voices: {allowed}")]
    UnknownVoice {
        /// Голос как в `course.yaml`.
        voice: String,
        /// Разрешённые id через `, ` в порядке `TTS_VOICES`.
        allowed: String,
    },
    /// Первичный подтег ключа `tts.voices` не совпадает с первичным подтегом языка голоса.
    #[error("TTS voice `{voice}` speaks `{voice_lang}`, not `{key}`")]
    VoiceLangMismatch {
        /// Ключ `voices` (язык).
        key: String,
        /// Голос.
        voice: String,
        /// Язык голоса из `TTS_VOICES`.
        voice_lang: String,
    },
    /// `tts.rate_percent` вне [`crate::model::TTS_RATE_PERCENT_RANGE`].
    #[error("`rate_percent` {rate} is out of range {min}..={max}")]
    InvalidRate {
        /// Значение.
        rate: u16,
        /// Минимум.
        min: u16,
        /// Максимум.
        max: u16,
    },
    /// Элемент из `prompt_audio` без `audio`, а для его языка нет голоса: упражнению нечего
    /// проиграть (ADR-29 п. 7).
    #[error("`prompt_audio` entry `{id}` has no audio and there is no TTS voice for `{lang}`")]
    PromptAudioSilent {
        /// Id элемента.
        id: String,
        /// Язык элемента.
        lang: String,
    },
    /// Предупреждение: текст без `audio` на языке без голоса останется без звука. Одно на язык,
    /// в позиции первого такого места.
    #[error(
        "no TTS voice for `{lang}`: {count} item(s) will have no sound; add `tts.voices` in course.yaml"
    )]
    NoVoice {
        /// Язык как в исходнике.
        lang: String,
        /// Сколько блоков `reading` и элементов `word`/`phrase` останутся без звука.
        count: usize,
    },
}

impl CourseDiagnosticKind {
    /// Стабильный код.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Markup(kind) => kind.code(),
            Self::Io { .. } => "io.error",
            Self::MissingFile { .. } => "course.missing_file",
            Self::InvalidPath { .. } => "path.invalid",
            Self::FormatVersion { .. } => "course.format_version",
            Self::InvalidCourseId { .. } => "course.invalid_id",
            Self::InvalidVersion { .. } => "course.invalid_version",
            Self::InvalidAge { .. } => "course.invalid_age",
            Self::InvalidId { .. } => "id.invalid",
            Self::DuplicateId { .. } => "id.duplicate",
            Self::InvalidLang { .. } => "lang.invalid",
            Self::MissingTranslation { .. } => "i18n.missing_ui_lang",
            Self::UnknownEntry { .. } => "ref.unknown_entry",
            Self::UnknownRule { .. } => "ref.unknown_rule",
            Self::EntryKindMismatch { .. } => "ref.kind_mismatch",
            Self::MissingMedia { .. } => "media.missing",
            Self::UnsupportedMedia { .. } => "media.unsupported_format",
            Self::AnswerOutOfRange { .. } => "quiz.answer_out_of_range",
            Self::TooFewOptions { .. } => "quiz.too_few_options",
            Self::DuplicateValue { .. } => "quiz.duplicate_value",
            Self::EmptyAnswer { .. } => "quiz.empty_answer",
            Self::NotFinite { .. } => "value.not_finite",
            Self::NegativeTolerance => "quiz.negative_tolerance",
            Self::InvalidNumber { .. } => "quiz.invalid_number",
            Self::ZeroDenominator { .. } => "quiz.zero_denominator",
            Self::ReducedWithoutFraction => "quiz.reduced_without_fraction",
            Self::TooManyFields { .. } => "quiz.too_many_fields",
            Self::UnorderedFieldsDiffer => "quiz.unordered_fields_differ",
            Self::PassRatioOutOfRange => "exam.pass_ratio",
            Self::InvalidTimeLimit => "exam.time_limit",
            Self::PoolNoMatch { .. } => "exam.pool_no_match",
            Self::PickOutOfRange { .. } => "exam.pick_out_of_range",
            Self::InvalidTiming { .. } => "timings.invalid",
            Self::UnknownTid { .. } => "timings.unknown_tid",
            Self::DuplicateTid { .. } => "timings.duplicate_tid",
            Self::UnusedEntry { .. } => "lexicon.unused_entry",
            Self::RecordedAudio { .. } => "reading.recorded_audio",
            Self::UnknownVoice { .. } => "tts.unknown_voice",
            Self::VoiceLangMismatch { .. } => "tts.voice_lang_mismatch",
            Self::InvalidRate { .. } => "tts.invalid_rate",
            Self::PromptAudioSilent { .. } => "tts.prompt_audio_silent",
            Self::NoVoice { .. } => "tts.no_voice",
        }
    }

    /// Серьёзность: предупреждения — `UnusedEntry`, `NoVoice` и предупреждения разметки;
    /// остальное — ошибки.
    #[must_use]
    pub const fn severity(&self) -> Severity {
        match self {
            Self::Markup(kind) => kind.severity(),
            Self::UnusedEntry { .. } | Self::NoVoice { .. } => Severity::Warning,
            _ => Severity::Error,
        }
    }
}

/// Проверяет курс целиком: `course.yaml`, словарь, уроки (через
/// [`crate::markup::parse_lesson`]), упражнения, экзамены, правки таймкодов, медиа.
///
/// Все проблемы собираются за один проход; результат детерминирован и отсортирован по
/// `(file, pos, code)`. Не паникует на любом входе. Сложность — линейная по суммарному размеру
/// текстов (плюс `O(n log n)` на сортировку и индексы id).
#[must_use]
pub fn check_course(sources: &CourseSources) -> CheckReport {
    let mut diagnostics = course::check(sources);
    diagnostics.sort_by(|a, b| {
        (a.file.as_str(), a.pos, a.code()).cmp(&(b.file.as_str(), b.pos, b.code()))
    });
    CheckReport { diagnostics }
}

impl fmt::Display for CheckReport {
    /// По строке на диагностику (`file:line:col: severity: code: message`).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for d in &self.diagnostics {
            writeln!(f, "{d}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn course_diagnostic_display_is_file_pos_severity_code_message() {
        let d = CourseDiagnostic {
            file: "lessons/01/quiz.yaml".into(),
            pos: Pos { line: 4, col: 3 },
            kind: CourseDiagnosticKind::NegativeTolerance,
        };
        assert_eq!(
            d.to_string(),
            "lessons/01/quiz.yaml:4:3: error: quiz.negative_tolerance: `tolerance` must be >= 0"
        );
    }

    #[test]
    fn markup_kinds_keep_their_code_and_severity() {
        let kind =
            CourseDiagnosticKind::Markup(DiagnosticKind::WordNotInLexicon { word: "the".into() });
        assert_eq!(kind.code(), "markup.word_not_in_lexicon");
        assert_eq!(kind.severity(), Severity::Warning);
        let unused = CourseDiagnosticKind::UnusedEntry { id: "x".into() };
        assert_eq!(unused.severity(), Severity::Warning);
    }

    #[test]
    fn tts_kinds_have_documented_codes_and_severity() {
        let no_voice = CourseDiagnosticKind::NoVoice {
            lang: "de".into(),
            count: 2,
        };
        assert_eq!(
            (no_voice.code(), no_voice.severity()),
            ("tts.no_voice", Severity::Warning)
        );
        let errors = [
            (
                CourseDiagnosticKind::RecordedAudio {
                    path: "audio/a.wav".into(),
                },
                "reading.recorded_audio",
            ),
            (
                CourseDiagnosticKind::UnknownVoice {
                    voice: "x".into(),
                    allowed: String::new(),
                },
                "tts.unknown_voice",
            ),
            (
                CourseDiagnosticKind::VoiceLangMismatch {
                    key: "ru".into(),
                    voice: "en_GB-alba-medium".into(),
                    voice_lang: "en-GB".into(),
                },
                "tts.voice_lang_mismatch",
            ),
            (
                CourseDiagnosticKind::InvalidRate {
                    rate: 10,
                    min: 50,
                    max: 200,
                },
                "tts.invalid_rate",
            ),
            (
                CourseDiagnosticKind::PromptAudioSilent {
                    id: "knight".into(),
                    lang: "en".into(),
                },
                "tts.prompt_audio_silent",
            ),
        ];
        for (kind, code) in errors {
            assert_eq!((kind.code(), kind.severity()), (code, Severity::Error));
        }
    }

    #[test]
    fn report_counts_errors_and_warnings() {
        let at = |kind| CourseDiagnostic {
            file: "course.yaml".into(),
            pos: Pos { line: 1, col: 1 },
            kind,
        };
        let report = CheckReport {
            diagnostics: vec![
                at(CourseDiagnosticKind::UnusedEntry { id: "a".into() }),
                at(CourseDiagnosticKind::PassRatioOutOfRange),
            ],
        };
        assert_eq!((report.errors(), report.warnings()), (1, 1));
        assert!(report.has_errors());
    }
}
