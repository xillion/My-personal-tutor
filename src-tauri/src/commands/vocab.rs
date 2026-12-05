//! Команды домена `vocab` (T-402): словарь ученика (ADR-32) и его карточки.
//!
//! Все команды принимают `profile_id` и видят только записи этого профиля (чужой
//! `vocab_id` — `db.not_found`). Логика — [`crate::vocab`].

use mpt_core::model::{EntryKind, VocabAddOutcome};
use serde::Serialize;

use super::DbId;
use crate::error::AppError;
use crate::state::AppState;
use crate::vocab;

/// Итог добавления. В TS — `"created" | "merged" | "already_present"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum VocabAddOutcomeDto {
    /// Новая запись.
    Created,
    /// Слово уже было из другого курса — добавлен источник.
    Merged,
    /// Этот элемент уже в словаре.
    AlreadyPresent,
}

/// Результат `vocab_add`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct VocabAddedDto {
    /// Id записи словаря.
    #[specta(type = specta_typescript::Number)]
    pub vocab_id: i64,
    /// Что произошло.
    pub outcome: VocabAddOutcomeDto,
    /// Сколько карточек создано (0 — все уже были).
    pub cards_created: u32,
}

/// Вид записи. В TS — `"word" | "phrase" | …`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum EntryKindDto {
    /// Слово.
    Word,
    /// Фраза.
    Phrase,
    /// Термин.
    Term,
    /// Формула.
    Formula,
    /// Константа.
    Constant,
    /// Закон.
    Law,
    /// Определение.
    Definition,
}

/// Уровень усвоения (T-405: семечко → росток → куст → дерево).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum MasteryDto {
    /// Ещё не повторялась.
    New,
    /// Учится.
    Learning,
    /// Запоминается (стабильность ≥ 7 дней).
    Young,
    /// Выучено (стабильность ≥ 21 дня).
    Mature,
}

/// Запись словаря ученика для экрана «Словарь».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct VocabItemDto {
    /// Id записи.
    #[specta(type = specta_typescript::Number)]
    pub id: i64,
    /// Вид.
    pub kind: EntryKindDto,
    /// Язык слова/фразы (BCP-47); у прочих видов — `None`.
    pub lang: Option<String>,
    /// Заголовок.
    pub headword: String,
    /// Краткое значение на `native_lang`: первый перевод (word, phrase), иначе определение;
    /// у формулы — `$latex$`. `None` — нет данных на этом языке.
    pub gloss: Option<String>,
    /// Есть аудио записи.
    pub has_audio: bool,
    /// Есть картинка записи.
    pub has_image: bool,
    /// Ученик правил запись.
    pub user_edited: bool,
    /// Курс-источник данных; `None` — своё слово.
    pub origin_course_id: Option<String>,
    /// Уровень усвоения по неприостановленным карточкам.
    pub mastery: MasteryDto,
    /// Ближайший срок повторения среди повторявшихся карточек, unix ms UTC.
    #[specta(type = Option<specta_typescript::Number>)]
    pub next_due_at_ms: Option<i64>,
    /// Добавлено, unix ms UTC.
    #[specta(type = specta_typescript::Number)]
    pub added_at_ms: i64,
}

impl From<VocabAddOutcome> for VocabAddOutcomeDto {
    fn from(value: VocabAddOutcome) -> Self {
        match value {
            VocabAddOutcome::Created => Self::Created,
            VocabAddOutcome::Merged => Self::Merged,
            VocabAddOutcome::AlreadyPresent => Self::AlreadyPresent,
        }
    }
}

impl From<EntryKind> for EntryKindDto {
    fn from(value: EntryKind) -> Self {
        match value {
            EntryKind::Word => Self::Word,
            EntryKind::Phrase => Self::Phrase,
            EntryKind::Term => Self::Term,
            EntryKind::Formula => Self::Formula,
            EntryKind::Constant => Self::Constant,
            EntryKind::Law => Self::Law,
            EntryKind::Definition => Self::Definition,
        }
    }
}

/// Добавляет элемент установленного курса `uid` (`<course_id>/<entry_id>`) в словарь
/// профиля (ADR-32 п. 2–3) и создаёт недостающие карточки по `cards::templates_for`.
/// Идёт под замком библиотеки: медиа копируются из каталога курса.
///
/// # Errors
///
/// `app.invalid_argument` (не каноничный `profile_id`), `db.not_found` (`profile`,
/// `content_item`), `db.*`, `app.internal` (ФС).
#[tauri::command]
#[specta::specta]
pub async fn vocab_add(
    state: tauri::State<'_, AppState>,
    profile_id: String,
    uid: String,
    lesson_id: Option<String>,
) -> Result<VocabAddedDto, AppError> {
    let media = state.media().clone();
    state
        .with_library(move |db, clock, _| {
            vocab::add_with_cards(db, clock, &media, &profile_id, &uid, lesson_id.as_deref())
        })
        .await
}

/// Удаляет запись словаря с карточками и журналом (каскад), убирает её из сессии
/// повторения профиля и чистит медиа профиля.
///
/// # Errors
///
/// `db.not_found` (`vocab_entry`, в т. ч. запись другого профиля), `db.*`.
#[tauri::command]
#[specta::specta]
pub async fn vocab_remove(
    state: tauri::State<'_, AppState>,
    profile_id: String,
    vocab_id: DbId,
) -> Result<(), AppError> {
    let media = state.media().clone();
    let reviews = state.reviews().clone();
    state
        .with_db(move |db, _| vocab::remove(db, &media, &reviews, &profile_id, vocab_id.0))
        .await
}

/// Словарь профиля по времени добавления. `native_lang` — язык UI (BCP-47) для `gloss`.
///
/// # Errors
///
/// `db.*`.
#[tauri::command]
#[specta::specta]
pub async fn vocab_list(
    state: tauri::State<'_, AppState>,
    profile_id: String,
    native_lang: String,
) -> Result<Vec<VocabItemDto>, AppError> {
    state
        .with_db(move |db, _| vocab::list(db, &profile_id, &native_lang))
        .await
}
