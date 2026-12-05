//! Команды домена `review` (T-402): повторение карточек словаря (ADR-08, ADR-34).
//!
//! Сессия повторения живёт в памяти (`AppState::reviews`), по одной на профиль; упражнения
//! с ответами остаются в Rust (правило 6). Логика — [`crate::review`].

use serde::{Deserialize, Serialize};

use super::DbId;
use super::quiz_dto::{AnswerDto, AnswerResultDto, QuizItemViewDto};
use crate::error::AppError;
use crate::review;
use crate::state::AppState;

/// Контекст ученика для сессии повторения.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewContextDto {
    /// Родной язык (язык UI, BCP-47): язык переводов в упражнениях.
    pub native_lang: String,
    /// Смещение местного времени от UTC, минут (`-new Date().getTimezoneOffset()`); граница
    /// суток для дневных лимитов. Обрезается до ±840.
    pub utc_offset_min: i32,
}

/// Дневные лимиты профиля (настройки `srs.new_per_day`, `srs.reviews_per_day`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewLimitsDto {
    /// Новых в день.
    pub new_per_day: u32,
    /// Повторений в день.
    pub reviews_per_day: u32,
}

/// Сводка «на сегодня» для экрана «Тренировка».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewStatsDto {
    /// Повторений к показу сегодня: `min(просрочено, остаток лимита)`.
    pub due_today: u32,
    /// Новых к показу сегодня: `min(новых, остаток лимита)`.
    pub new_today: u32,
    /// Повторено сегодня (без новых).
    pub reviewed_today: u32,
    /// Новых изучено сегодня.
    pub learned_today: u32,
    /// Всего неприостановленных карточек.
    pub total_cards: u32,
    /// Ближайший срок после «сейчас», если сегодня показывать нечего.
    #[specta(type = Option<specta_typescript::Number>)]
    pub next_due_at_ms: Option<i64>,
    /// Действующие лимиты.
    pub limits: ReviewLimitsDto,
}

/// Прогресс сессии: первые показы.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewProgressDto {
    /// Окончено.
    pub done: u32,
    /// Всего.
    pub total: u32,
}

/// Карточка к показу.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewCardDto {
    /// Id карточки — для `review_answer` и `review_prompt_audio`.
    #[specta(type = specta_typescript::Number)]
    pub card_id: i64,
    /// Упражнение без ответов.
    pub quiz: QuizItemViewDto,
    /// Номер попытки, с 1.
    pub attempt: u8,
    /// Попыток на показ.
    pub max_attempts: u8,
    /// Повтор после ошибки в этой сессии.
    pub is_repeat: bool,
    /// Прогресс сессии.
    pub progress: ReviewProgressDto,
}

/// Оценка FSRS, выведенная из ответа (ADR-08). В TS — `"again" | "hard" | "good" | "easy"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum RatingDto {
    /// Не вспомнил.
    Again,
    /// С трудом.
    Hard,
    /// Хорошо.
    Good,
    /// Легко.
    Easy,
}

/// Сведения об ответе от фронтенда.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewAnswerMetaDto {
    /// Время от показа до ответа, мс (только для `Easy`; обрезается до 10 минут).
    pub duration_ms: u32,
    /// Ребёнок открывал подсказку.
    pub hint_used: bool,
}

/// Результат `review_answer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewAnswerDto {
    /// Проверка. `expected`/`explanation` — только когда показ окончен (`retry == false`).
    pub result: AnswerResultDto,
    /// Неверно, есть ещё попытка: показать ту же карточку снова (без `review_next`).
    pub retry: bool,
    /// Оценка, если это первый показ карточки в сессии и он окончен; повтор ошибки — `None`.
    pub rating: Option<RatingDto>,
    /// Новый срок карточки, если расписание изменилось.
    #[specta(type = Option<specta_typescript::Number>)]
    pub next_due_at_ms: Option<i64>,
}

/// Аудио вопроса `listen` (байты медиа записи): в TS — `ArrayBuffer`.
pub struct ReviewAudioBytes(pub tauri::ipc::Response);

impl specta::Type for ReviewAudioBytes {
    fn definition(_: &mut specta::Types) -> specta::datatype::DataType {
        specta::datatype::DataType::Reference(specta_typescript::define("ArrayBuffer"))
    }
}

impl tauri::ipc::IpcResponse for ReviewAudioBytes {
    fn body(self) -> tauri::Result<tauri::ipc::InvokeResponseBody> {
        self.0.body()
    }
}

/// Сводка на сегодня. Сессию не создаёт и не меняет.
///
/// # Errors
///
/// `app.invalid_argument` (не каноничный `profile_id`), `db.*`.
#[tauri::command]
#[specta::specta]
pub async fn review_stats(
    state: tauri::State<'_, AppState>,
    profile_id: String,
    utc_offset_min: i32,
) -> Result<ReviewStatsDto, AppError> {
    state
        .with_db(move |db, clock| review::stats(db, clock, &profile_id, utc_offset_min))
        .await
}

/// Текущая карточка сессии повторения профиля; нет сессии или она окончена — строит новую
/// по дневным лимитам. `None` — на сегодня всё. Повторный вызов без ответа возвращает ту же
/// карточку с тем же видом.
///
/// # Errors
///
/// `app.invalid_argument`, `db.*`.
#[tauri::command]
#[specta::specta]
pub async fn review_next(
    state: tauri::State<'_, AppState>,
    profile_id: String,
    context: ReviewContextDto,
) -> Result<Option<ReviewCardDto>, AppError> {
    let reviews = state.reviews().clone();
    state
        .with_db(move |db, clock| review::next(db, clock, &reviews, &profile_id, &context))
        .await
}

/// Ответ на текущую карточку; `answer: null` — «не знаю». Проверка — `quiz::check_answer`,
/// на окончании первого показа — оценка, FSRS и запись `review_log` одной транзакцией.
///
/// # Errors
///
/// `review.session_expired` (нет сессии или `card_id` не текущая), `app.invalid_argument`
/// (ответ не того типа или не из вида), `db.*`.
#[tauri::command]
#[specta::specta]
pub async fn review_answer(
    state: tauri::State<'_, AppState>,
    profile_id: String,
    card_id: DbId,
    answer: Option<AnswerDto>,
    meta: ReviewAnswerMetaDto,
) -> Result<ReviewAnswerDto, AppError> {
    let reviews = state.reviews().clone();
    state
        .with_db(move |db, clock| {
            review::answer(
                db,
                clock,
                &reviews,
                &profile_id,
                card_id.0,
                answer.map(Into::into),
                meta,
            )
        })
        .await
}

/// Аудио вопроса текущей карточки `listen` (медиа записи из `profiles/<id>/media`). Путь
/// во фронтенд не уходит (ADR-32 п. 6); id записи — тоже (он и есть ответ).
///
/// # Errors
///
/// `review.session_expired` (карточка не текущая), `db.not_found` (нет аудио), `db.*`,
/// `app.internal` (ФС).
#[tauri::command]
#[specta::specta]
pub async fn review_prompt_audio(
    state: tauri::State<'_, AppState>,
    profile_id: String,
    card_id: DbId,
) -> Result<ReviewAudioBytes, AppError> {
    let reviews = state.reviews().clone();
    let media = state.media().clone();
    let bytes = state
        .with_db(move |db, _| review::prompt_audio(db, &media, &reviews, &profile_id, card_id.0))
        .await?;
    Ok(ReviewAudioBytes(tauri::ipc::Response::new(bytes)))
}
