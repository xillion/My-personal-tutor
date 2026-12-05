//! Сессии повторения (ADR-08, ADR-34): очередь `mpt_core::srs::SessionQueue`, упражнения
//! `mpt_core::cards::generate`, планировщик `mpt_core::srs::Scheduler`, запись
//! `Cards::record_review`. IPC-обёртки — [`crate::commands::review`].
//!
//! Сессия — в памяти, по одной на профиль (ключ — `profile_id`): упражнения с ответами
//! (`CardQuiz`) не уходят во фронтенд (правило 6) и не пишутся в БД. Перезапуск приложения
//! теряет только незавершённый показ.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use mpt_core::cards::CardQuiz;
use mpt_core::clock::Clock;
use mpt_core::model::Answer;
use mpt_core::srs::SessionQueue;
use mpt_storage::Db;

use crate::commands::review::{
    ReviewAnswerDto, ReviewAnswerMetaDto, ReviewCardDto, ReviewContextDto, ReviewStatsDto,
};
use crate::error::AppError;
use crate::vocab_media::ProfileMedia;

/// Предел `duration_ms` от фронтенда: 10 минут.
pub const MAX_DURATION_MS: u32 = 600_000;

/// Сессия повторения профиля.
#[derive(Debug)]
pub struct ReviewSession {
    /// Очередь показов.
    pub queue: SessionQueue,
    /// Упражнения по `card_id`, построенные при первом показе (тот же вид на повторах).
    pub quizzes: HashMap<i64, CardQuiz>,
    /// Seed сессии (`now_ms` при создании): генерация и вид детерминированы.
    pub seed: u64,
    /// Язык переводов, с которым построены упражнения; другой язык в `review_next` —
    /// новая сессия.
    pub native_lang: String,
    /// Начало местных суток создания: в новые сутки — новая сессия.
    pub day_start_ms: i64,
}

/// Сессии всех профилей. Замок держится только на время операции над картой, не на IO.
#[derive(Debug, Default)]
pub struct ReviewSessions {
    inner: Mutex<HashMap<String, ReviewSession>>,
}

impl ReviewSessions {
    /// Выполняет `f` над картой сессий (отравленный замок снимается с предупреждением).
    pub fn with<T>(&self, f: impl FnOnce(&mut HashMap<String, ReviewSession>) -> T) -> T {
        let mut guard = self.inner.lock().unwrap_or_else(|poisoned| {
            tracing::warn!("review sessions mutex was poisoned by a panic; recovering");
            poisoned.into_inner()
        });
        f(&mut guard)
    }
}

/// Общий указатель на сессии для замыканий `with_db`.
pub type SharedReviewSessions = Arc<ReviewSessions>;

/// Сводка на сегодня (`review_stats`): лимиты из настроек профиля, счётчики
/// `ReviewLog::day_counts` с начала местных суток, `Cards::counts`.
///
/// # Errors
///
/// `app.invalid_argument`, `db.*`.
#[allow(clippy::todo)] // реализация — T-402.4
pub fn stats(
    db: &Db,
    clock: &dyn Clock,
    profile_id: &str,
    utc_offset_min: i32,
) -> Result<ReviewStatsDto, AppError> {
    let _ = (db, clock, profile_id, utc_offset_min);
    todo!()
}

/// Текущая карточка сессии (`review_next`), см. спецификацию T-402.4.
///
/// # Errors
///
/// `app.invalid_argument`, `db.*`.
#[allow(clippy::todo)] // реализация — T-402.4
pub fn next(
    db: &Db,
    clock: &dyn Clock,
    sessions: &ReviewSessions,
    profile_id: &str,
    context: &ReviewContextDto,
) -> Result<Option<ReviewCardDto>, AppError> {
    let _ = (db, clock, sessions, profile_id, context);
    todo!()
}

/// Ответ на текущую карточку (`review_answer`), см. спецификацию T-402.4.
///
/// # Errors
///
/// `review.session_expired`, `app.invalid_argument`, `db.*`.
#[allow(clippy::todo)] // реализация — T-402.4
pub fn answer(
    db: &Db,
    clock: &dyn Clock,
    sessions: &ReviewSessions,
    profile_id: &str,
    card_id: i64,
    answer: Option<Answer>,
    meta: ReviewAnswerMetaDto,
) -> Result<ReviewAnswerDto, AppError> {
    let _ = (db, clock, sessions, profile_id, card_id, answer, meta);
    todo!()
}

/// Байты аудио текущей карточки `listen`.
///
/// # Errors
///
/// `review.session_expired`, `db.not_found`, `db.*`, `app.internal`.
#[allow(clippy::todo)] // реализация — T-402.4
pub fn prompt_audio(
    db: &Db,
    media: &ProfileMedia,
    sessions: &ReviewSessions,
    profile_id: &str,
    card_id: i64,
) -> Result<Vec<u8>, AppError> {
    let _ = (db, media, sessions, profile_id, card_id);
    todo!()
}
