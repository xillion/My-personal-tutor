//! Карточки SRS → упражнения (ADR-07, ADR-32, ADR-33 п. 5–6).
//!
//! Карточка = (профиль, запись словаря ученика, шаблон). [`generate`] строит из записи
//! [`VocabEntry`] и шаблона обычный [`QuizItem`]: SRS-сессия проверяет его тем же
//! `quiz::check_answer` и показывает тем же `QuizRunner`. Кода IO нет: кандидатов в
//! дистракторы подбирает вызывающий (`mpt-storage`) и передаёт в [`DistractorPool`].

use crate::model::{CardTemplate, EntryKind, LexiconEntry, QuizItem, QuizItemView, VocabEntry};

/// Сколько вариантов в упражнении с выбором: верный + до 3 дистракторов.
pub const MAX_OPTIONS: usize = 4;

/// Минимум дистракторов для упражнения с выбором; меньше — [`CardError::NotEnoughDistractors`].
pub const MIN_DISTRACTORS: usize = 1;

/// Сколько лишних плиток добавляет `recall` фразы (`assemble`), если хватает кандидатов.
pub const MAX_ASSEMBLE_DISTRACTORS: usize = 2;

/// Кандидаты в дистракторы по ярусам приоритета (ADR-32): `tiers[0]` — словарь ученика,
/// `tiers[1]` — элементы курсов-источников, позже — внешние словари. Следующий ярус
/// используется, только если предыдущих не хватило. Вызывающий отбирает кандидатов того же
/// `kind` и `lang`; генератор всё равно отбрасывает чужие и саму цель.
#[derive(Debug, Clone, Copy, Default)]
pub struct DistractorPool<'a> {
    /// Ярусы по убыванию приоритета.
    pub tiers: &'a [&'a [LexiconEntry]],
}

/// Параметры генерации.
#[derive(Debug, Clone, Copy)]
pub struct CardContext<'a> {
    /// Родной язык ученика (BCP-47): язык переводов и определений в вариантах и стимулах.
    pub native_lang: &'a str,
    /// Seed сессии повторения; генерация детерминирована при фиксированном seed.
    pub seed: u64,
}

/// Упражнение карточки.
#[derive(Debug, Clone, PartialEq)]
pub struct CardQuiz {
    /// Шаблон.
    pub template: CardTemplate,
    /// Упражнение. `id` = `v{vocab_id}-{template}` (`v42-recognize`); `targets` =
    /// `[vocab_id]` десятичной строкой; `prompt_audio` (у `listen`) — тоже `vocab_id`:
    /// звук сессия берёт из медиа записи или TTS (ADR-33 п. 5).
    pub item: QuizItem,
}

/// Карточку построить нельзя. Сессия пропускает шаблон и берёт следующий.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CardError {
    /// Шаблон не применим к виду записи (`listen` у формулы).
    #[error("card template {template:?} is not applicable to {kind:?}")]
    NotApplicable {
        /// Вид записи.
        kind: EntryKind,
        /// Шаблон.
        template: CardTemplate,
    },
    /// У записи нет данных для шаблона: перевода на `native_lang`, `latex`, разбираемого
    /// `value` константы.
    #[error("entry lacks data for the card: {0}")]
    MissingData(&'static str),
    /// После отбора меньше [`MIN_DISTRACTORS`] дистракторов.
    #[error("not enough distractors")]
    NotEnoughDistractors,
}

/// Набор шаблонов по умолчанию для `kind` (поле `cards` не задано), ADR-33 п. 5.
#[must_use]
#[allow(clippy::todo)] // реализация — T-401.3
pub fn default_templates(kind: EntryKind) -> &'static [CardTemplate] {
    let _ = kind;
    todo!()
}

/// Применим ли шаблон к элементу (таблица ADR-33 п. 5; `formula_meaning`/`meaning_formula`
/// у `law` — только при заданном `latex`).
#[must_use]
#[allow(clippy::todo)] // реализация — T-401.3
pub fn is_applicable(entry: &LexiconEntry, template: CardTemplate) -> bool {
    let _ = (entry, template);
    todo!()
}

/// Шаблоны карточек элемента: `cards` автора или [`default_templates`], без неприменимых,
/// без повторов, в исходном порядке.
#[must_use]
#[allow(clippy::todo)] // реализация — T-401.3
pub fn templates_for(entry: &LexiconEntry) -> Vec<CardTemplate> {
    let _ = entry;
    todo!()
}

/// Построить упражнение карточки (семантика — ADR-33 п. 5–6, спецификация T-401.3).
///
/// # Errors
/// [`CardError`], если шаблон неприменим, у записи нет нужных данных или не хватает
/// дистракторов.
#[allow(clippy::todo)] // реализация — T-401.3
pub fn generate(
    entry: &VocabEntry,
    template: CardTemplate,
    pool: DistractorPool<'_>,
    ctx: CardContext<'_>,
) -> Result<CardQuiz, CardError> {
    let _ = (entry, template, pool, ctx);
    todo!()
}

/// Вид упражнения карточки: `quiz::view` + `template`.
#[must_use]
#[allow(clippy::todo)] // реализация — T-401.3
pub fn card_view(card: &CardQuiz, seed: u64) -> QuizItemView {
    let _ = (card, seed);
    todo!()
}
