//! Репозитории карточек SRS и журнала повторений (таблицы `cards`, `review_log`; ADR-08,
//! ADR-34, `docs/03_DATA_MODEL.md`, «Контракт SRS (T-402)»).
//!
//! Каждый метод фильтрует по `profile_id`: карточка другого профиля —
//! `NotFound { entity: "card" }`. Время — из `&dyn Clock` или параметром `now_ms`.

use mpt_core::clock::Clock;
use mpt_core::model::CardTemplate;
use mpt_core::srs::{CardState, DayCounts, MemoryState, Rating, ReviewLogOutcome};
use rusqlite::{Connection, Row, params};

use crate::error::StorageError;

/// Колонки, из которых собирается [`CardRow`].
const CARD_COLUMNS: &str = "id, vocab_id, template, stability, difficulty, due, reps, lapses, \
                            last_review, suspended";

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
    pub fn ensure_for_entry(
        &self,
        profile_id: &str,
        vocab_id: i64,
        templates: &[CardTemplate],
        clock: &dyn Clock,
    ) -> Result<u32, StorageError> {
        let tx = self.conn.unchecked_transaction()?;

        let entry_exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM vocab_entries WHERE id = ?1 AND profile_id = ?2)",
            params![vocab_id, profile_id],
            |row| row.get(0),
        )?;
        if !entry_exists {
            return Err(StorageError::NotFound {
                entity: "vocab_entry",
                id: vocab_id.to_string(),
            });
        }

        let now = clock.now_ms();
        let mut created = 0_i64;
        for template in templates {
            let changed = tx.execute(
                "INSERT OR IGNORE INTO cards (profile_id, vocab_id, template, due) \
                 VALUES (?1, ?2, ?3, ?4)",
                params![profile_id, vocab_id, template.as_str(), now],
            )?;
            created = created.saturating_add(i64::try_from(changed).unwrap_or(i64::MAX));
        }

        tx.commit()?;
        Ok(u32::try_from(created).unwrap_or(u32::MAX))
    }

    /// Карточка профиля.
    ///
    /// # Errors
    ///
    /// `NotFound { entity: "card" }`; `Sqlite`, `Corrupt`.
    pub fn get(&self, profile_id: &str, card_id: i64) -> Result<CardRow, StorageError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {CARD_COLUMNS} FROM cards WHERE id = ?1 AND profile_id = ?2"
        ))?;
        let mut rows = stmt.query(params![card_id, profile_id])?;
        match rows.next()? {
            Some(row) => row_to_card(row),
            None => Err(card_not_found(card_id)),
        }
    }

    /// Повторявшиеся неприостановленные карточки с `due <= now_ms`, `ORDER BY due, id`,
    /// не больше `limit`.
    ///
    /// # Errors
    ///
    /// `Sqlite`, `Corrupt`.
    pub fn due(
        &self,
        profile_id: &str,
        now_ms: i64,
        limit: u32,
    ) -> Result<Vec<CardRow>, StorageError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {CARD_COLUMNS} FROM cards \
             WHERE profile_id = ?1 AND suspended = 0 AND stability IS NOT NULL AND due <= ?2 \
             ORDER BY due, id LIMIT ?3"
        ))?;
        let mut rows = stmt.query(params![profile_id, now_ms, limit])?;
        collect_cards(&mut rows)
    }

    /// Новые неприостановленные карточки по `vocab_entries.added_at`, `vocab_id`, `id`, не
    /// больше `limit`.
    ///
    /// # Errors
    ///
    /// `Sqlite`, `Corrupt`.
    pub fn new_cards(&self, profile_id: &str, limit: u32) -> Result<Vec<CardRow>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT c.id, c.vocab_id, c.template, c.stability, c.difficulty, c.due, c.reps, \
             c.lapses, c.last_review, c.suspended \
             FROM cards AS c JOIN vocab_entries AS v ON v.id = c.vocab_id \
             WHERE c.profile_id = ?1 AND c.suspended = 0 AND c.stability IS NULL \
             ORDER BY v.added_at, c.vocab_id, c.id LIMIT ?2",
        )?;
        let mut rows = stmt.query(params![profile_id, limit])?;
        collect_cards(&mut rows)
    }

    /// Все карточки профиля (для уровня усвоения в `vocab_list`), по `vocab_id`, `id`.
    ///
    /// # Errors
    ///
    /// `Sqlite`, `Corrupt`.
    pub fn list(&self, profile_id: &str) -> Result<Vec<CardRow>, StorageError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {CARD_COLUMNS} FROM cards WHERE profile_id = ?1 ORDER BY vocab_id, id"
        ))?;
        let mut rows = stmt.query([profile_id])?;
        collect_cards(&mut rows)
    }

    /// Сводка на момент `now_ms`.
    ///
    /// # Errors
    ///
    /// `Sqlite`.
    pub fn counts(&self, profile_id: &str, now_ms: i64) -> Result<CardCounts, StorageError> {
        let (total, new_cards, due, next_due_ms) = self.conn.query_row(
            "SELECT COUNT(*), \
             COALESCE(SUM(CASE WHEN stability IS NULL THEN 1 ELSE 0 END), 0), \
             COALESCE(SUM(CASE WHEN stability IS NOT NULL AND due <= ?2 THEN 1 ELSE 0 END), 0), \
             MIN(CASE WHEN stability IS NOT NULL AND due > ?2 THEN due END) \
             FROM cards WHERE profile_id = ?1 AND suspended = 0",
            params![profile_id, now_ms],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, Option<i64>>(3)?,
                ))
            },
        )?;

        Ok(CardCounts {
            total: saturating_u32(total),
            new_cards: saturating_u32(new_cards),
            due: saturating_u32(due),
            next_due_ms,
        })
    }

    /// Одной транзакцией: обновляет расписание карточки (`stability`, `difficulty`, `due`,
    /// `reps`, `lapses`, `last_review`) и добавляет строку `review_log` с `ts = now`.
    ///
    /// # Errors
    ///
    /// `NotFound { entity: "card" }` — нет карточки у профиля (ничего не пишется); `Sqlite`.
    pub fn record_review(
        &self,
        profile_id: &str,
        card_id: i64,
        review: &ReviewRecord<'_>,
        clock: &dyn Clock,
    ) -> Result<(), StorageError> {
        let outcome_json =
            serde_json::to_string(review.outcome).map_err(|err| StorageError::Corrupt {
                table: "review_log",
                detail: format!("serialize outcome_json: {err}"),
            })?;
        let (stability, difficulty) = match review.state.memory {
            Some(memory) => (Some(memory.stability), Some(memory.difficulty)),
            None => (None, None),
        };

        let tx = self.conn.unchecked_transaction()?;
        let changed = tx.execute(
            "UPDATE cards SET stability = ?1, difficulty = ?2, due = ?3, reps = ?4, \
             lapses = ?5, last_review = ?6 WHERE id = ?7 AND profile_id = ?8",
            params![
                stability,
                difficulty,
                review.state.due_ms,
                review.state.reps,
                review.state.lapses,
                review.state.last_review_ms,
                card_id,
                profile_id,
            ],
        )?;
        if changed == 0 {
            return Err(card_not_found(card_id));
        }

        tx.execute(
            "INSERT INTO review_log (card_id, ts, rating, elapsed_days, duration_ms, outcome_json) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                card_id,
                clock.now_ms(),
                review.rating.as_i64(),
                review.elapsed_days,
                review.duration_ms,
                outcome_json,
            ],
        )?;
        tx.commit()?;
        Ok(())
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
    pub fn day_counts(&self, profile_id: &str, since_ms: i64) -> Result<DayCounts, StorageError> {
        let new_cards: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM ( \
               SELECT c.id FROM cards AS c JOIN review_log AS r ON r.card_id = c.id \
               WHERE c.profile_id = ?1 GROUP BY c.id HAVING MIN(r.ts) >= ?2 \
             )",
            params![profile_id, since_ms],
            |row| row.get(0),
        )?;
        let reviews: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM review_log AS r JOIN cards AS c ON c.id = r.card_id \
             WHERE c.profile_id = ?1 AND r.ts >= ?2 \
             AND EXISTS ( \
               SELECT 1 FROM review_log AS earlier \
               WHERE earlier.card_id = r.card_id \
               AND (earlier.ts < r.ts OR (earlier.ts = r.ts AND earlier.id < r.id)) \
             )",
            params![profile_id, since_ms],
            |row| row.get(0),
        )?;

        Ok(DayCounts {
            new_cards: saturating_u32(new_cards),
            reviews: saturating_u32(reviews),
        })
    }

    /// `duration_ms` последних (по `ts DESC, id DESC`) строк профиля с шаблоном `template`,
    /// `rating IN (Good, Easy)` и `duration_ms IS NOT NULL`, не больше `limit` — образцы для
    /// `srs::median_ms`.
    ///
    /// # Errors
    ///
    /// `Sqlite`.
    pub fn recent_durations(
        &self,
        profile_id: &str,
        template: CardTemplate,
        limit: u32,
    ) -> Result<Vec<u32>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT r.duration_ms FROM review_log AS r JOIN cards AS c ON c.id = r.card_id \
             WHERE c.profile_id = ?1 AND c.template = ?2 AND r.rating IN (3, 4) \
             AND r.duration_ms IS NOT NULL ORDER BY r.ts DESC, r.id DESC LIMIT ?3",
        )?;
        let mut rows = stmt.query(params![profile_id, template.as_str(), limit])?;
        let mut durations = Vec::new();
        while let Some(row) = rows.next()? {
            let duration: i64 = row.get(0)?;
            durations.push(saturating_u32(duration));
        }
        Ok(durations)
    }

    /// Журнал карточки профиля по `ts`, `id`.
    ///
    /// # Errors
    ///
    /// `NotFound { entity: "card" }`; `Sqlite`, `Corrupt`.
    pub fn for_card(
        &self,
        profile_id: &str,
        card_id: i64,
    ) -> Result<Vec<ReviewLogEntry>, StorageError> {
        // Сначала проверка принадлежности карточки профилю (чужой `card_id` — `NotFound`).
        Cards::new(self.conn).get(profile_id, card_id)?;

        let mut stmt = self.conn.prepare(
            "SELECT r.id, r.card_id, r.ts, r.rating, r.elapsed_days, r.duration_ms, \
             r.outcome_json FROM review_log AS r JOIN cards AS c ON c.id = r.card_id \
             WHERE r.card_id = ?1 AND c.profile_id = ?2 ORDER BY r.ts, r.id",
        )?;
        let mut rows = stmt.query(params![card_id, profile_id])?;
        let mut entries = Vec::new();
        while let Some(row) = rows.next()? {
            let raw_rating: i64 = row.get("rating")?;
            let rating = Rating::from_i64(raw_rating).ok_or_else(|| StorageError::Corrupt {
                table: "review_log",
                detail: format!("unknown rating {raw_rating}"),
            })?;
            let outcome_json: String = row.get("outcome_json")?;
            let outcome =
                serde_json::from_str::<ReviewLogOutcome>(&outcome_json).map_err(|err| {
                    StorageError::Corrupt {
                        table: "review_log",
                        detail: format!("outcome_json: {err}"),
                    }
                })?;
            let duration: Option<i64> = row.get("duration_ms")?;
            entries.push(ReviewLogEntry {
                id: row.get("id")?,
                card_id: row.get("card_id")?,
                ts_ms: row.get("ts")?,
                rating,
                elapsed_days: row.get("elapsed_days")?,
                duration_ms: duration.map(saturating_u32),
                outcome,
            });
        }
        Ok(entries)
    }
}

/// Собирает [`CardRow`] из подготовленного запроса.
fn collect_cards(rows: &mut rusqlite::Rows<'_>) -> Result<Vec<CardRow>, StorageError> {
    let mut cards = Vec::new();
    while let Some(row) = rows.next()? {
        cards.push(row_to_card(row)?);
    }
    Ok(cards)
}

/// Разбирает строку `cards`; неизвестный шаблон или несогласованные колонки — `Corrupt`.
fn row_to_card(row: &Row<'_>) -> Result<CardRow, StorageError> {
    let raw_template: String = row.get("template")?;
    let template = parse_template(&raw_template).ok_or_else(|| StorageError::Corrupt {
        table: "cards",
        detail: format!("unknown template {raw_template:?}"),
    })?;

    let stability: Option<f64> = row.get("stability")?;
    let difficulty: Option<f64> = row.get("difficulty")?;
    let memory = match (stability, difficulty) {
        (None, None) => None,
        (Some(stability), Some(difficulty)) => Some(MemoryState {
            stability: stability as f32,
            difficulty: difficulty as f32,
        }),
        _ => {
            return Err(StorageError::Corrupt {
                table: "cards",
                detail: "stability and difficulty must be both NULL or both set".to_owned(),
            });
        }
    };

    Ok(CardRow {
        id: row.get("id")?,
        vocab_id: row.get("vocab_id")?,
        template,
        state: CardState {
            memory,
            due_ms: row.get("due")?,
            last_review_ms: row.get("last_review")?,
            reps: card_counter(row, "reps")?,
            lapses: card_counter(row, "lapses")?,
        },
        suspended: row.get::<_, i64>("suspended")? != 0,
    })
}

/// `reps`/`lapses` — счётчики `u32`; отрицательное значение или переполнение — `Corrupt`.
fn card_counter(row: &Row<'_>, column: &'static str) -> Result<u32, StorageError> {
    let value: i64 = row.get(column)?;
    u32::try_from(value).map_err(|_| StorageError::Corrupt {
        table: "cards",
        detail: format!("{column} out of range: {value}"),
    })
}

/// Обратное к [`CardTemplate::as_str`]; неизвестная строка — `None`.
fn parse_template(raw: &str) -> Option<CardTemplate> {
    [
        CardTemplate::Recognize,
        CardTemplate::Recall,
        CardTemplate::Listen,
        CardTemplate::FormulaMeaning,
        CardTemplate::MeaningFormula,
    ]
    .into_iter()
    .find(|template| template.as_str() == raw)
}

/// Насыщающее приведение счётчика/длительности из SQLite к `u32`.
fn saturating_u32(value: i64) -> u32 {
    u32::try_from(value.clamp(0, i64::from(u32::MAX))).unwrap_or(u32::MAX)
}

fn card_not_found(card_id: i64) -> StorageError {
    StorageError::NotFound {
        entity: "card",
        id: card_id.to_string(),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use mpt_core::clock::FixedClock;
    use mpt_core::model::profile::{NewProfile, UiLevel};
    use mpt_core::model::{LexiconEntry, LocalizedList, WordEntry};
    use mpt_core::srs::{DAY_MS, Scheduler, day_start_ms};
    use rusqlite::params;

    use super::*;
    use crate::Db;
    use crate::vocab::{CourseEntryAdd, EntryMedia};

    fn create_profile(db: &Db, clock: &FixedClock, name: &str) -> String {
        db.profiles()
            .create(
                &NewProfile {
                    display_name: name.to_owned(),
                    avatar: "fox".to_owned(),
                    ui_level: UiLevel::Middle,
                },
                clock,
            )
            .expect("create profile")
            .id
    }

    fn word(id: &str, headword: &str) -> LexiconEntry {
        LexiconEntry::Word(WordEntry {
            id: id.to_owned(),
            lang: "en".to_owned(),
            headword: headword.to_owned(),
            pos: None,
            ipa: None,
            translations: LocalizedList::from([("ru".to_owned(), vec!["перевод".to_owned()])]),
            rules: Vec::new(),
            audio: None,
            image: None,
            examples: Vec::new(),
            aliases: Vec::new(),
            cards: None,
        })
    }

    fn add_vocab(db: &Db, clock: &FixedClock, profile_id: &str, entry: &LexiconEntry) -> i64 {
        let headword = entry.display_headword("ru", "ru");
        db.vocab()
            .add_from_course(
                &CourseEntryAdd {
                    profile_id,
                    course_id: "dev.test.srs",
                    lesson_id: None,
                    entry,
                    headword: &headword,
                    media: EntryMedia::default(),
                },
                clock,
            )
            .expect("add vocab")
            .vocab_id
    }

    fn setup(db: &Db, clock: &FixedClock) -> (String, i64) {
        let profile = create_profile(db, clock, "Аня");
        let vocab_id = add_vocab(db, clock, &profile, &word("knight", "Knight"));
        (profile, vocab_id)
    }

    fn ensure(
        db: &Db,
        clock: &FixedClock,
        profile_id: &str,
        vocab_id: i64,
        templates: &[CardTemplate],
    ) -> u32 {
        db.cards()
            .ensure_for_entry(profile_id, vocab_id, templates, clock)
            .expect("ensure cards")
    }

    fn card_id(db: &Db, profile_id: &str, vocab_id: i64, template: CardTemplate) -> i64 {
        db.cards()
            .list(profile_id)
            .expect("list cards")
            .into_iter()
            .find(|card| card.vocab_id == vocab_id && card.template == template)
            .expect("card")
            .id
    }

    fn card_ids(cards: &[CardRow]) -> Vec<i64> {
        cards.iter().map(|card| card.id).collect()
    }

    fn set_schedule(
        db: &Db,
        card_id: i64,
        stability: f64,
        difficulty: f64,
        due_ms: i64,
        suspended: bool,
    ) {
        let suspended = if suspended { 1_i64 } else { 0 };
        db.raw_conn()
            .execute(
                "UPDATE cards SET stability = ?1, difficulty = ?2, due = ?3, suspended = ?4 \
                 WHERE id = ?5",
                params![stability, difficulty, due_ms, suspended, card_id],
            )
            .expect("update card schedule");
    }

    fn set_suspended(db: &Db, card_id: i64) {
        db.raw_conn()
            .execute("UPDATE cards SET suspended = 1 WHERE id = ?1", [card_id])
            .expect("suspend card");
    }

    fn set_due(db: &Db, card_id: i64, due_ms: i64) {
        db.raw_conn()
            .execute(
                "UPDATE cards SET due = ?1 WHERE id = ?2",
                params![due_ms, card_id],
            )
            .expect("update card due");
    }

    fn memory_state(
        stability: f32,
        difficulty: f32,
        due_ms: i64,
        last_review_ms: Option<i64>,
        reps: u32,
        lapses: u32,
    ) -> CardState {
        CardState {
            memory: Some(MemoryState {
                stability,
                difficulty,
            }),
            due_ms,
            last_review_ms,
            reps,
            lapses,
        }
    }

    fn outcome() -> ReviewLogOutcome {
        ReviewLogOutcome {
            correct: true,
            attempts: 1,
            hints: 0,
            answer: None,
        }
    }

    fn record(
        db: &Db,
        clock: &FixedClock,
        profile_id: &str,
        card_id: i64,
        state: &CardState,
        rating: Rating,
    ) -> Result<(), StorageError> {
        let outcome = outcome();
        db.cards().record_review(
            profile_id,
            card_id,
            &ReviewRecord {
                state,
                rating,
                elapsed_days: 1.5,
                duration_ms: Some(500),
                outcome: &outcome,
            },
            clock,
        )
    }

    fn insert_log(
        db: &Db,
        card_id: i64,
        ts_ms: i64,
        rating: i64,
        duration_ms: Option<i64>,
        outcome_json: &str,
    ) {
        db.raw_conn()
            .execute(
                "INSERT INTO review_log (card_id, ts, rating, elapsed_days, duration_ms, \
                 outcome_json) VALUES (?1, ?2, ?3, 0.5, ?4, ?5)",
                params![card_id, ts_ms, rating, duration_ms, outcome_json],
            )
            .expect("insert review log");
    }

    fn outcome_json() -> String {
        serde_json::to_string(&outcome()).expect("serialize outcome")
    }

    fn count_rows(db: &Db, sql: &str) -> i64 {
        db.raw_conn()
            .query_row(sql, [], |row| row.get(0))
            .expect("count rows")
    }

    #[test]
    fn ensure_for_entry_creates_cards_and_is_idempotent() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let (profile, vocab_id) = setup(&db, &clock);
        let templates = [
            CardTemplate::Recognize,
            CardTemplate::Recall,
            CardTemplate::Listen,
        ];

        assert_eq!(ensure(&db, &clock, &profile, vocab_id, &templates), 3);
        let cards = db.cards().list(&profile).expect("list");
        assert_eq!(cards.len(), 3);
        for (card, template) in cards.iter().zip(templates) {
            assert_eq!(card.vocab_id, vocab_id);
            assert_eq!(card.template, template);
            assert_eq!(card.state, CardState::new_card(1_000));
            assert!(!card.suspended);
        }

        clock.set(2_000);
        assert_eq!(ensure(&db, &clock, &profile, vocab_id, &templates), 0);
        let cards = db.cards().list(&profile).expect("list");
        assert_eq!(cards.len(), 3);
        assert!(
            cards.iter().all(|card| card.state.due_ms == 1_000),
            "existing cards keep their due"
        );
    }

    #[test]
    fn ensure_for_entry_rejects_vocab_entry_of_another_profile() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let (profile, _) = setup(&db, &clock);
        let other = create_profile(&db, &clock, "Боря");
        let foreign_vocab = add_vocab(&db, &clock, &other, &word("cat", "Cat"));

        let error = db
            .cards()
            .ensure_for_entry(&profile, foreign_vocab, &[CardTemplate::Recognize], &clock)
            .expect_err("foreign entry must fail");

        assert!(matches!(
            error,
            StorageError::NotFound {
                entity: "vocab_entry",
                ref id,
            } if id == &foreign_vocab.to_string()
        ));
        assert!(db.cards().list(&profile).expect("profile cards").is_empty());
        assert!(db.cards().list(&other).expect("other cards").is_empty());
    }

    #[test]
    fn get_returns_card_and_isolates_profiles() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let (profile, vocab_id) = setup(&db, &clock);
        ensure(&db, &clock, &profile, vocab_id, &[CardTemplate::Recognize]);
        let id = card_id(&db, &profile, vocab_id, CardTemplate::Recognize);

        assert_eq!(
            db.cards().get(&profile, id).expect("get card"),
            CardRow {
                id,
                vocab_id,
                template: CardTemplate::Recognize,
                state: CardState::new_card(1_000),
                suspended: false,
            }
        );

        let other = create_profile(&db, &clock, "Боря");
        assert!(matches!(
            db.cards().get(&other, id),
            Err(StorageError::NotFound { entity: "card", .. })
        ));
        assert!(matches!(
            db.cards().get(&profile, id + 100),
            Err(StorageError::NotFound { entity: "card", .. })
        ));
    }

    #[test]
    fn due_orders_by_due_then_id_excludes_new_and_suspended_and_limits() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        let mut vocab_ids = Vec::new();
        for (id, headword) in [("a", "a"), ("b", "b"), ("c", "c"), ("d", "d")] {
            vocab_ids.push(add_vocab(&db, &clock, &profile, &word(id, headword)));
        }
        for vocab_id in &vocab_ids {
            ensure(&db, &clock, &profile, *vocab_id, &[CardTemplate::Recognize]);
        }
        let cards: Vec<i64> = vocab_ids
            .iter()
            .map(|vocab_id| card_id(&db, &profile, *vocab_id, CardTemplate::Recognize))
            .collect();

        set_schedule(&db, cards[0], 2.0, 4.0, 5_000, false);
        set_schedule(&db, cards[1], 3.0, 5.0, 3_000, false);
        set_schedule(&db, cards[2], 4.0, 6.0, 3_000, true);
        // cards[3] остаётся новой, несмотря на due = 1_000.

        assert_eq!(
            card_ids(&db.cards().due(&profile, 10_000, 10).expect("due")),
            vec![cards[1], cards[0]]
        );
        assert_eq!(
            card_ids(&db.cards().due(&profile, 10_000, 1).expect("due limit")),
            vec![cards[1]]
        );
        assert!(
            db.cards()
                .due(&profile, 2_000, 10)
                .expect("nothing due yet")
                .is_empty()
        );
    }

    #[test]
    fn new_cards_follow_vocab_added_at_and_limit() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        clock.set(1_000);
        let vocab_a = add_vocab(&db, &clock, &profile, &word("a", "a"));
        clock.set(3_000);
        let vocab_b = add_vocab(&db, &clock, &profile, &word("b", "b"));
        clock.set(2_000);
        let vocab_c = add_vocab(&db, &clock, &profile, &word("c", "c"));
        for vocab_id in [vocab_a, vocab_b, vocab_c] {
            ensure(&db, &clock, &profile, vocab_id, &[CardTemplate::Recognize]);
        }
        let card_a = card_id(&db, &profile, vocab_a, CardTemplate::Recognize);
        let card_b = card_id(&db, &profile, vocab_b, CardTemplate::Recognize);
        let card_c = card_id(&db, &profile, vocab_c, CardTemplate::Recognize);

        assert_eq!(
            card_ids(&db.cards().new_cards(&profile, 10).expect("new cards")),
            vec![card_a, card_c, card_b]
        );
        assert_eq!(
            card_ids(&db.cards().new_cards(&profile, 2).expect("new limit")),
            vec![card_a, card_c]
        );

        set_schedule(&db, card_c, 2.0, 4.0, 9_000, false);
        assert_eq!(
            card_ids(&db.cards().new_cards(&profile, 10).expect("scheduled")),
            vec![card_a, card_b]
        );
        set_suspended(&db, card_b);
        assert_eq!(
            card_ids(&db.cards().new_cards(&profile, 10).expect("suspended")),
            vec![card_a]
        );
    }

    #[test]
    fn list_orders_cards_by_vocab_then_id() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        let vocab_1 = add_vocab(&db, &clock, &profile, &word("a", "a"));
        let vocab_2 = add_vocab(&db, &clock, &profile, &word("b", "b"));

        ensure(&db, &clock, &profile, vocab_2, &[CardTemplate::Listen]);
        ensure(
            &db,
            &clock,
            &profile,
            vocab_1,
            &[CardTemplate::Recognize, CardTemplate::Recall],
        );

        let cards = db.cards().list(&profile).expect("list");
        assert_eq!(
            cards
                .iter()
                .map(|card| (card.vocab_id, card.template))
                .collect::<Vec<_>>(),
            vec![
                (vocab_1, CardTemplate::Recognize),
                (vocab_1, CardTemplate::Recall),
                (vocab_2, CardTemplate::Listen),
            ]
        );
    }

    #[test]
    fn counts_splits_new_due_and_future_for_active_cards() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        let mut vocab_ids = Vec::new();
        for (id, headword) in [("a", "a"), ("b", "b"), ("c", "c"), ("d", "d"), ("e", "e")] {
            vocab_ids.push(add_vocab(&db, &clock, &profile, &word(id, headword)));
        }
        for vocab_id in &vocab_ids {
            ensure(&db, &clock, &profile, *vocab_id, &[CardTemplate::Recognize]);
        }
        let cards: Vec<i64> = vocab_ids
            .iter()
            .map(|vocab_id| card_id(&db, &profile, *vocab_id, CardTemplate::Recognize))
            .collect();

        set_due(&db, cards[0], 500);
        set_schedule(&db, cards[1], 2.0, 4.0, 1_000, false);
        set_schedule(&db, cards[2], 3.0, 5.0, 5_000, false);
        set_schedule(&db, cards[3], 4.0, 6.0, 1_000, true);
        set_suspended(&db, cards[4]);

        assert_eq!(
            db.cards().counts(&profile, 2_000).expect("counts"),
            CardCounts {
                total: 3,
                new_cards: 1,
                due: 1,
                next_due_ms: Some(5_000),
            }
        );
        assert_eq!(
            db.cards().counts(&profile, 10_000).expect("counts later"),
            CardCounts {
                total: 3,
                new_cards: 1,
                due: 2,
                next_due_ms: None,
            }
        );
    }

    #[test]
    fn record_review_updates_card_and_appends_log() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let (profile, vocab_id) = setup(&db, &clock);
        ensure(&db, &clock, &profile, vocab_id, &[CardTemplate::Recognize]);
        let id = card_id(&db, &profile, vocab_id, CardTemplate::Recognize);

        clock.set(10_000);
        let state = memory_state(3.5, 4.5, 100_000, Some(10_000), 4, 2);
        record(&db, &clock, &profile, id, &state, Rating::Good).expect("record review");

        assert_eq!(db.cards().get(&profile, id).expect("get").state, state);
        let entries = db.review_log().for_card(&profile, id).expect("log");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].card_id, id);
        assert_eq!(entries[0].ts_ms, 10_000);
        assert_eq!(entries[0].rating, Rating::Good);
        assert_eq!(entries[0].elapsed_days, 1.5);
        assert_eq!(entries[0].duration_ms, Some(500));
        assert_eq!(entries[0].outcome, outcome());
    }

    #[test]
    fn record_review_of_missing_or_foreign_card_keeps_log_empty() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let (profile_a, vocab_a) = setup(&db, &clock);
        ensure(&db, &clock, &profile_a, vocab_a, &[CardTemplate::Recognize]);
        let card_a = card_id(&db, &profile_a, vocab_a, CardTemplate::Recognize);
        let state = memory_state(2.0, 4.0, 9_000, Some(1_000), 1, 0);

        assert!(matches!(
            record(&db, &clock, &profile_a, card_a + 100, &state, Rating::Good),
            Err(StorageError::NotFound { entity: "card", .. })
        ));
        assert_eq!(count_rows(&db, "SELECT COUNT(*) FROM review_log"), 0);

        let profile_b = create_profile(&db, &clock, "Боря");
        let vocab_b = add_vocab(&db, &clock, &profile_b, &word("cat", "Cat"));
        ensure(&db, &clock, &profile_b, vocab_b, &[CardTemplate::Recognize]);
        let card_b = card_id(&db, &profile_b, vocab_b, CardTemplate::Recognize);

        assert!(matches!(
            record(&db, &clock, &profile_a, card_b, &state, Rating::Good),
            Err(StorageError::NotFound { entity: "card", .. })
        ));
        assert_eq!(count_rows(&db, "SELECT COUNT(*) FROM review_log"), 0);
        assert!(
            db.cards()
                .get(&profile_b, card_b)
                .expect("card b")
                .state
                .is_new()
        );

        record(&db, &clock, &profile_b, card_b, &state, Rating::Good).expect("own card");
        assert_eq!(count_rows(&db, "SELECT COUNT(*) FROM review_log"), 1);
    }

    #[test]
    fn corrupt_memory_pair_reports_corrupt() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let (profile, vocab_id) = setup(&db, &clock);
        ensure(
            &db,
            &clock,
            &profile,
            vocab_id,
            &[CardTemplate::Recognize, CardTemplate::Recall],
        );
        let recognize = card_id(&db, &profile, vocab_id, CardTemplate::Recognize);
        let recall = card_id(&db, &profile, vocab_id, CardTemplate::Recall);

        db.raw_conn()
            .execute(
                "UPDATE cards SET stability = 2.5 WHERE id = ?1",
                [recognize],
            )
            .expect("set stability only");
        assert!(matches!(
            db.cards().get(&profile, recognize),
            Err(StorageError::Corrupt { table: "cards", .. })
        ));

        db.raw_conn()
            .execute("UPDATE cards SET difficulty = 2.5 WHERE id = ?1", [recall])
            .expect("set difficulty only");
        assert!(matches!(
            db.cards().get(&profile, recall),
            Err(StorageError::Corrupt { table: "cards", .. })
        ));
    }

    #[test]
    fn corrupt_template_and_counters_report_corrupt() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let (profile, vocab_id) = setup(&db, &clock);
        ensure(
            &db,
            &clock,
            &profile,
            vocab_id,
            &[
                CardTemplate::Recognize,
                CardTemplate::Recall,
                CardTemplate::Listen,
            ],
        );
        let recognize = card_id(&db, &profile, vocab_id, CardTemplate::Recognize);
        let recall = card_id(&db, &profile, vocab_id, CardTemplate::Recall);
        let listen = card_id(&db, &profile, vocab_id, CardTemplate::Listen);

        db.raw_conn()
            .execute(
                "UPDATE cards SET template = 'spell' WHERE id = ?1",
                [recognize],
            )
            .expect("corrupt template");
        assert!(matches!(
            db.cards().get(&profile, recognize),
            Err(StorageError::Corrupt { table: "cards", .. })
        ));

        db.raw_conn()
            .execute("UPDATE cards SET reps = -1 WHERE id = ?1", [recall])
            .expect("negative reps");
        assert!(matches!(
            db.cards().get(&profile, recall),
            Err(StorageError::Corrupt { table: "cards", .. })
        ));

        db.raw_conn()
            .execute(
                "UPDATE cards SET lapses = ?1 WHERE id = ?2",
                params![i64::MAX, listen],
            )
            .expect("overflow lapses");
        assert!(matches!(
            db.cards().get(&profile, listen),
            Err(StorageError::Corrupt { table: "cards", .. })
        ));
    }

    #[test]
    fn for_card_orders_by_ts_then_id_and_isolates_profiles() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let (profile, vocab_id) = setup(&db, &clock);
        ensure(
            &db,
            &clock,
            &profile,
            vocab_id,
            &[CardTemplate::Recognize, CardTemplate::Recall],
        );
        let recognize = card_id(&db, &profile, vocab_id, CardTemplate::Recognize);
        let recall = card_id(&db, &profile, vocab_id, CardTemplate::Recall);
        let json = outcome_json();

        // Вставка не по порядку: результат должен следовать `ts`, затем `id`.
        insert_log(&db, recall, 2_000, 3, Some(300), &json);
        insert_log(&db, recognize, 2_000, 3, Some(100), &json);
        insert_log(&db, recognize, 1_000, 4, Some(200), &json);

        let entries = db.review_log().for_card(&profile, recognize).expect("log");
        assert_eq!(entries.len(), 2);
        assert_eq!(
            entries
                .iter()
                .map(|entry| (entry.ts_ms, entry.rating, entry.duration_ms))
                .collect::<Vec<_>>(),
            vec![
                (1_000, Rating::Easy, Some(200)),
                (2_000, Rating::Good, Some(100))
            ]
        );
        assert!(entries.iter().all(|entry| entry.outcome == outcome()));

        let other = create_profile(&db, &clock, "Боря");
        assert!(matches!(
            db.review_log().for_card(&other, recognize),
            Err(StorageError::NotFound { entity: "card", .. })
        ));
        assert!(matches!(
            db.review_log().for_card(&profile, recognize + 100),
            Err(StorageError::NotFound { entity: "card", .. })
        ));
    }

    #[test]
    fn for_card_rejects_unknown_rating_and_broken_outcome() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let (profile, vocab_id) = setup(&db, &clock);
        ensure(&db, &clock, &profile, vocab_id, &[CardTemplate::Recognize]);
        let id = card_id(&db, &profile, vocab_id, CardTemplate::Recognize);
        insert_log(&db, id, 1_000, 3, Some(100), &outcome_json());

        db.raw_conn()
            .execute_batch("PRAGMA ignore_check_constraints = ON;")
            .expect("ignore rating check");
        db.raw_conn()
            .execute("UPDATE review_log SET rating = 5 WHERE card_id = ?1", [id])
            .expect("write invalid rating");
        db.raw_conn()
            .execute_batch("PRAGMA ignore_check_constraints = OFF;")
            .expect("restore rating check");
        assert!(matches!(
            db.review_log().for_card(&profile, id),
            Err(StorageError::Corrupt {
                table: "review_log",
                ..
            })
        ));

        db.raw_conn()
            .execute(
                "UPDATE review_log SET rating = 3, outcome_json = 'not json' WHERE card_id = ?1",
                [id],
            )
            .expect("break outcome json");
        assert!(matches!(
            db.review_log().for_card(&profile, id),
            Err(StorageError::Corrupt {
                table: "review_log",
                ..
            })
        ));
    }

    #[test]
    fn day_counts_treats_row_exactly_at_since_as_today() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let (profile, vocab_id) = setup(&db, &clock);
        ensure(&db, &clock, &profile, vocab_id, &[CardTemplate::Recognize]);
        let id = card_id(&db, &profile, vocab_id, CardTemplate::Recognize);
        insert_log(&db, id, 1_000, 3, Some(100), &outcome_json());

        assert_eq!(
            db.review_log().day_counts(&profile, 1_000).expect("today"),
            DayCounts {
                new_cards: 1,
                reviews: 0,
            }
        );
        assert_eq!(
            db.review_log().day_counts(&profile, 1_001).expect("later"),
            DayCounts::default()
        );
    }

    #[test]
    fn day_counts_counts_follow_up_review_as_review_not_new() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let (profile, vocab_id) = setup(&db, &clock);
        ensure(&db, &clock, &profile, vocab_id, &[CardTemplate::Recognize]);
        let id = card_id(&db, &profile, vocab_id, CardTemplate::Recognize);
        let json = outcome_json();
        insert_log(&db, id, 1_000, 3, Some(100), &json);
        insert_log(&db, id, 2_000, 3, Some(100), &json);

        assert_eq!(
            db.review_log().day_counts(&profile, 2_000).expect("today"),
            DayCounts {
                new_cards: 0,
                reviews: 1,
            }
        );
        assert_eq!(
            db.review_log()
                .day_counts(&profile, 1_500)
                .expect("since midday"),
            DayCounts {
                new_cards: 0,
                reviews: 1,
            }
        );
    }

    #[test]
    fn read_methods_do_not_see_other_profiles() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile_a = create_profile(&db, &clock, "Аня");
        let vocab_a = add_vocab(&db, &clock, &profile_a, &word("a", "a"));
        ensure(
            &db,
            &clock,
            &profile_a,
            vocab_a,
            &[CardTemplate::Recognize, CardTemplate::Recall],
        );
        let card_a_due = card_id(&db, &profile_a, vocab_a, CardTemplate::Recognize);
        let card_a_new = card_id(&db, &profile_a, vocab_a, CardTemplate::Recall);
        set_schedule(&db, card_a_due, 2.0, 4.0, 3_000, false);

        let profile_b = create_profile(&db, &clock, "Боря");
        let vocab_b = add_vocab(&db, &clock, &profile_b, &word("b", "b"));
        ensure(&db, &clock, &profile_b, vocab_b, &[CardTemplate::Recognize]);
        let card_b = card_id(&db, &profile_b, vocab_b, CardTemplate::Recognize);
        set_schedule(&db, card_b, 5.0, 5.0, 3_000, false);

        let json = outcome_json();
        insert_log(&db, card_a_due, 3_000, 3, Some(111), &json);
        insert_log(&db, card_b, 3_000, 3, Some(999), &json);

        assert_eq!(
            card_ids(&db.cards().due(&profile_a, 10_000, 10).expect("due")),
            vec![card_a_due]
        );
        assert_eq!(
            card_ids(&db.cards().new_cards(&profile_a, 10).expect("new")),
            vec![card_a_new]
        );
        assert_eq!(db.cards().list(&profile_a).expect("list").len(), 2);
        assert_eq!(
            db.cards().counts(&profile_a, 10_000).expect("counts"),
            CardCounts {
                total: 2,
                new_cards: 1,
                due: 1,
                next_due_ms: None,
            }
        );
        assert_eq!(
            db.review_log()
                .day_counts(&profile_a, 0)
                .expect("day counts"),
            DayCounts {
                new_cards: 1,
                reviews: 0,
            }
        );
        assert_eq!(
            db.review_log()
                .recent_durations(&profile_a, CardTemplate::Recognize, 10)
                .expect("durations"),
            vec![111]
        );
    }

    #[test]
    fn recent_durations_filters_template_rating_and_null_and_orders() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let (profile, vocab_id) = setup(&db, &clock);
        ensure(
            &db,
            &clock,
            &profile,
            vocab_id,
            &[CardTemplate::Recognize, CardTemplate::Recall],
        );
        let recognize = card_id(&db, &profile, vocab_id, CardTemplate::Recognize);
        let recall = card_id(&db, &profile, vocab_id, CardTemplate::Recall);
        let json = outcome_json();

        insert_log(&db, recognize, 100, 3, Some(100), &json);
        insert_log(&db, recognize, 300, 4, Some(300), &json);
        insert_log(&db, recognize, 200, 2, Some(200), &json);
        insert_log(&db, recognize, 400, 3, None, &json);
        insert_log(&db, recognize, 500, 3, Some(i64::MAX), &json);
        insert_log(&db, recognize, 600, 3, Some(-5), &json);
        insert_log(&db, recall, 700, 3, Some(500), &json);

        assert_eq!(
            db.review_log()
                .recent_durations(&profile, CardTemplate::Recognize, 10)
                .expect("durations"),
            vec![0, u32::MAX, 300, 100]
        );
        assert_eq!(
            db.review_log()
                .recent_durations(&profile, CardTemplate::Recognize, 3)
                .expect("limited"),
            vec![0, u32::MAX, 300]
        );
        assert_eq!(
            db.review_log()
                .recent_durations(&profile, CardTemplate::Recall, 10)
                .expect("recall"),
            vec![500]
        );
    }

    #[test]
    fn thirty_day_scheduler_storage_integration() {
        let db = Db::open_in_memory().expect("open db");
        let scheduler = Scheduler::new().expect("scheduler");
        let start = DAY_MS;
        let clock = FixedClock::new(start);
        let profile = create_profile(&db, &clock, "Аня");
        let vocab_id = add_vocab(&db, &clock, &profile, &word("knight", "Knight"));
        ensure(&db, &clock, &profile, vocab_id, &[CardTemplate::Recognize]);
        let id = card_id(&db, &profile, vocab_id, CardTemplate::Recognize);

        let mut intervals = Vec::new();
        let mut again_count = 0_u32;
        for review_index in 0..30_u32 {
            let now = clock.now_ms();
            let cards = if review_index == 0 {
                db.cards().new_cards(&profile, 10).expect("new card")
            } else {
                db.cards().due(&profile, now, 10).expect("due card")
            };
            assert_eq!(cards.len(), 1, "review {review_index}: card is due");
            let card = cards[0].clone();
            let rating = if review_index == 9 {
                Rating::Again
            } else {
                Rating::Good
            };
            let scheduled = scheduler
                .review(&card.state, rating, now)
                .expect("schedule review");
            let review = ReviewRecord {
                state: &scheduled.state,
                rating,
                elapsed_days: scheduled.elapsed_days,
                duration_ms: Some(900),
                outcome: &outcome(),
            };
            db.cards()
                .record_review(&profile, id, &review, &clock)
                .expect("record review");

            // `due - last_review` — целые дни интервала, не меньше суток.
            let last_review = scheduled.state.last_review_ms.expect("last review");
            let interval_ms = scheduled.state.due_ms - last_review;
            assert_eq!(
                interval_ms,
                i64::from(scheduled.interval_days) * DAY_MS,
                "review {review_index}"
            );
            assert!(interval_ms >= DAY_MS);
            intervals.push(interval_ms);
            if rating == Rating::Again {
                again_count += 1;
            }

            // Счётчики суток: первая строка за всё время — новая, остальные — повторения.
            assert_eq!(
                db.review_log()
                    .day_counts(&profile, day_start_ms(now, 0))
                    .expect("day counts"),
                DayCounts {
                    new_cards: u32::from(review_index == 0),
                    reviews: u32::from(review_index > 0),
                },
                "review {review_index}"
            );

            clock.set(scheduled.state.due_ms);
        }

        assert_eq!(again_count, 1);
        let stored = db.cards().get(&profile, id).expect("card");
        assert_eq!(stored.state.reps, 30);
        assert_eq!(stored.state.lapses, 1);
        assert_eq!(
            db.review_log().for_card(&profile, id).expect("log").len(),
            30
        );
        assert!(
            intervals.last() > intervals.first(),
            "interval must grow: {intervals:?}"
        );
        assert!(
            intervals[10] > intervals[9],
            "interval recovers after Again: {intervals:?}"
        );
    }
}
