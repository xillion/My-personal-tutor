//! Публичные доменные типы. Изменение — только через `architect` (CLAUDE.md, правило 4).
//!
//! Формат курса (`docs/02_COURSE_FORMAT.md`): исходники и пакет `.mpt` — модули `course`,
//! `lexicon`, `lesson`, `quiz`, `exam`, `tts`; JSON Schema — `schema`. Имена полей формата —
//! snake_case, как в документе. Все типы формата строгие (`deny_unknown_fields`), в том числе
//! типы пакета: новое поле требует поднять `min_app_version` (§4, ADR-25).
//!
//! `specta` в `mpt-core` нет: DTO для IPC объявляет `src-tauri` (ADR-25).

pub mod common;
pub mod course;
pub mod exam;
pub mod lesson;
pub mod lexicon;
pub mod library;
pub mod profile;
pub mod quiz;
pub mod schema;
pub mod tts;
pub mod vocab;

pub use common::{CardTemplate, EntryKind, EntryRef, LocalizedList, LocalizedText, Timing};
pub use course::{
    CompilerInfo, CourseSource, ExamRef, FORMAT_VERSION, LessonFrontmatter, LessonRef, Manifest,
};
pub use exam::{CompiledExam, CompiledPool, ExamKind, ExamPool, ExamSpec, QuizRef};
pub use lesson::{
    AudioRef, Block, CalloutTone, ColumnAlign, CompiledLesson, Highlight, Inline, Sentence,
    TextStyle, TimingOverride, TimingsOverride,
};
pub use lexicon::{
    CompiledLexicon, ConstantEntry, DefinitionEntry, Example, FormulaEntry, LawEntry, LexiconEntry,
    PhraseEntry, Rule, TermEntry, WordEntry,
};
pub use library::{CourseStatus, InstalledCourse, LessonProgressStatus};
pub use quiz::{
    Answer, AnswerResult, AssembleItem, ListenChooseItem, MatchPairsItem, MultiChoiceItem,
    NUMERIC_MAX_FIELDS, Normalize, NumberLiteral, NumericField, NumericFieldView, NumericForm,
    NumericItem, NumericItemSource, QuizBodyView, QuizItem, QuizItemView, QuizType,
    SingleChoiceItem, TypeAnswerItem,
};
pub use tts::{
    DEFAULT_TTS_RATE_PERCENT, TTS_RATE_PERCENT_RANGE, TTS_VOICES, TtsConfig, TtsVoice,
    TtsVoiceCredit, tts_voice,
};
pub use vocab::{
    VOCAB_MEDIA_EXTENSIONS, VocabAddOutcome, VocabAdded, VocabEntry, VocabOrigin, VocabSource,
    headword_key, is_valid_media_name,
};
