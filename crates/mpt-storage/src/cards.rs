//! Репозитории карточек SRS и журнала повторений (таблицы `cards`, `review_log`; ADR-08,
//! ADR-34, `docs/03_DATA_MODEL.md`, «Контракт SRS (T-402)»).
//!
//! Каждый метод фильтрует по `profile_id`: карточка другого профиля —
//! `NotFound { entity: "card" }`. Время — из `&dyn Clock` или параметром `now_ms`.

use mpt_core::clock::Clock;
use mpt_core::model::CardTemplate;
use mpt_core::srs::{CardState, DayCounts, Rating, ReviewLogOutcome};
use rusqlite::Connection;

use crate::error::StorageError;

/// Строка `cards`.
#[derive(Debug, Clone, PartialEq)]
pub struct CardRow {
    /// `cards.id`.
    pub id: i64,
    /// Запись словаря ученика.
    pub vocab_id: i64,
    /// Шаблон; неизвестная строка в БД — `Corrupt`.
    pub template: CardTemplate,
    /// Расписание (`stability`/`difficulty` обе `NULL` — новая; одна `NULL` — `Corrupt`).
    pub state: CardState,
    /// Ручная приостановка.
    pub suspended: bool,
}

/// Сводка карточек профиля на момент `now_ms`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CardCounts {
    /// Всего неприостановленных.
    pub total: u32,
    /// Новых (неприостановленных).
    pub new_cards: u32,
    /// Повторявшихся и `due <= now_ms` (неприостановленных).
    pub due: u32,
    /// Ближайший срок повторявшейся неприостановленной карточки с `due > now_ms`.
    pub next_due_ms: Option<i64>,
}

/// Повторение для записи: новое расписание карточки и строка журнала.
#[derive(Debug, Clone, PartialEq)]
pub struct ReviewRecord<'a> {
    /// Расписание после повторения (`Scheduler::review`).
    pub state: &'a CardState,
    /// Оценка.
    pub rating: Rating,
    /// `review_log.elapsed_days`.
    pub elapsed_days: f64,
    /// Время показа, мс.
    pub duration_ms: Option<u32>,
    /// `review_log.outcome_json`.
    pub outcome: &'a ReviewLogOutcome,
}

/// Строка `review_log`.
#[derive(Debug, Clone, PartialEq)]
pub struct ReviewLogEntry {
    /// `review_log.id`.
    pub id: i64,
    /// Карточка.
    pub card_id: i64,
    /// Время, unix ms UTC.
    pub ts_ms: i64,
    /// Оценка.
    pub rating: Rating,
    /// Дней с прошлого повторения.
    pub elapsed_days: f64,
    /// Время показа, мс.
    pub duration_ms: Option<u32>,
    /// Исход; битый JSON — `Corrupt`.
    pub outcome: ReviewLogOutcome,
}

/// Операции над `cards`. Получается через `Db::cards()`.
#[derive(Debug, Clone, Copy)]
pub struct Cards<'c> {
    conn: &'c Connection,
}

impl<'c> Cards<'c> {
    pub(crate) const fn new(conn: &'c Connection) -> Self {
        Self { conn }
    }

    /// Создаёт недостающие карточки записи по `templates` (`INSERT OR IGNORE`, новые,
    /// `due = now`). Возвращает число созданных. Существующие не меняются.
    ///
    /// # Errors
    ///
    /// `NotFound { entity: "vocab_entry" }` — нет записи у профиля; `Sqlite`.
    #[allow(clippy::todo)] // реализация — T-402.3
    pub fn ensure_for_entry(
        &self,
        profile_id: &str,
        vocab_id: i64,
        templates: &[CardTemplate],
        clock: &dyn Clock,
    ) -> Result<u32, StorageError> {
        let _ = (self.conn, profile_id, vocab_id, templates, clock);
        todo!()
    }

    /// Карточка профиля.
    ///
    /// # Errors
    ///
    /// `NotFound { entity: "card" }`; `Sqlite`, `Corrupt`.
    #[allow(clippy::todo)] // реализация — T-402.3
    pub fn get(&self, profile_id: &str, card_id: i64) -> Result<CardRow, StorageError> {
        let _ = (profile_id, card_id);
        todo!()
    }

    /// Повторявшиеся неприостановленные карточки с `due <= now_ms`, `ORDER BY due, id`,
    /// не больше `limit`.
    ///
    /// # Errors
    ///
    /// `Sqlite`, `Corrupt`.
    #[allow(clippy::todo)] // реализация — T-402.3
    pub fn due(
        &self,
        profile_id: &str,
        now_ms: i64,
        limit: u32,
    ) -> Result<Vec<CardRow>, StorageError> {
        let _ = (profile_id, now_ms, limit);
        todo!()
    }

    /// Новые неприостановленные карточки по `vocab_entries.added_at`, `vocab_id`, `id`, не
    /// больше `limit`.
    ///
    /// # Errors
    ///
    /// `Sqlite`, `Corrupt`.
    #[allow(clippy::todo)] // реализация — T-402.3
    pub fn new_cards(&self, profile_id: &str, limit: u32) -> Result<Vec<CardRow>, StorageError> {
        let _ = (profile_id, limit);
        todo!()
    }

    /// Все карточки профиля (для уровня усвоения в `vocab_list`), по `vocab_id`, `id`.
    ///
    /// # Errors
    ///
    /// `Sqlite`, `Corrupt`.
    #[allow(clippy::todo)] // реализация — T-402.3
    pub fn list(&self, profile_id: &str) -> Result<Vec<CardRow>, StorageError> {
        let _ = profile_id;
        todo!()
    }

    /// Сводка на момент `now_ms`.
    ///
    /// # Errors
    ///
    /// `Sqlite`.
    #[allow(clippy::todo)] // реализация — T-402.3
    pub fn counts(&self, profile_id: &str, now_ms: i64) -> Result<CardCounts, StorageError> {
        let _ = (profile_id, now_ms);
        todo!()
    }

    /// Одной транзакцией: обновляет расписание карточки (`stability`, `difficulty`, `due`,
    /// `reps`, `lapses`, `last_review`) и добавляет строку `review_log` с `ts = now`.
    ///
    /// # Errors
    ///
    /// `NotFound { entity: "card" }` — нет карточки у профиля (ничего не пишется); `Sqlite`.
    #[allow(clippy::todo)] // реализация — T-402.3
    pub fn record_review(
        &self,
        profile_id: &str,
        card_id: i64,
        review: &ReviewRecord<'_>,
        clock: &dyn Clock,
    ) -> Result<(), StorageError> {
        let _ = (profile_id, card_id, review, clock);
        todo!()
    }
}

/// Чтение `review_log`. Получается через `Db::review_log()`.
#[derive(Debug, Clone, Copy)]
pub struct ReviewLog<'c> {
    conn: &'c Connection,
}

impl<'c> ReviewLog<'c> {
    pub(crate) const fn new(conn: &'c Connection) -> Self {
        Self { conn }
    }

    /// Счётчики профиля с `since_ms` (начало местных суток): `new_cards` — карточки, чья
    /// первая строка журнала вообще имеет `ts >= since_ms`; `reviews` — строки с
    /// `ts >= since_ms`, у карточки которых есть более ранняя строка.
    ///
    /// # Errors
    ///
    /// `Sqlite`.
    #[allow(clippy::todo)] // реализация — T-402.3
    pub fn day_counts(&self, profile_id: &str, since_ms: i64) -> Result<DayCounts, StorageError> {
        let _ = (self.conn, profile_id, since_ms);
        todo!()
    }

    /// `duration_ms` последних (по `ts DESC, id DESC`) строк профиля с шаблоном `template`,
    /// `rating IN (Good, Easy)` и `duration_ms IS NOT NULL`, не больше `limit` — образцы для
    /// `srs::median_ms`.
    ///
    /// # Errors
    ///
    /// `Sqlite`.
    #[allow(clippy::todo)] // реализация — T-402.3
    pub fn recent_durations(
        &self,
        profile_id: &str,
        template: CardTemplate,
        limit: u32,
    ) -> Result<Vec<u32>, StorageError> {
        let _ = (profile_id, template, limit);
        todo!()
    }

    /// Журнал карточки профиля по `ts`, `id`.
    ///
    /// # Errors
    ///
    /// `NotFound { entity: "card" }`; `Sqlite`, `Corrupt`.
    #[allow(clippy::todo)] // реализация — T-402.3
    pub fn for_card(
        &self,
        profile_id: &str,
        card_id: i64,
    ) -> Result<Vec<ReviewLogEntry>, StorageError> {
        let _ = (profile_id, card_id);
        todo!()
    }
}
