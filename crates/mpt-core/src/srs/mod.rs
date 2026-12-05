//! Интервальное повторение (ADR-08, ADR-34): планировщик FSRS, оценка по исходу упражнения,
//! дневные лимиты, очередь сессии с повтором ошибок, уровень усвоения.
//!
//! Без IO и без системного времени: «сейчас» передаёт вызывающий (`Clock::now_ms`), смещение
//! часового пояса — фронтенд. Типы крейта `fsrs` наружу не выходят: состояние памяти —
//! [`MemoryState`] этого модуля, чтобы смена версии `fsrs` не трогала хранилище и IPC.

mod queue;

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::model::Answer;

pub use queue::{QueueCard, QueueError, QueueSlot, SessionQueue, Step};

/// Сутки, мс.
pub const DAY_MS: i64 = 86_400_000;

/// Желаемая вероятность вспомнить к сроку (ADR-34 п. 1). Настройкой станет после MVP.
pub const DESIRED_RETENTION: f32 = 0.9;

/// Верхняя граница интервала, дней.
pub const MAX_INTERVAL_DAYS: u32 = 365;

/// Попыток на один показ карточки: вторая попытка верно — `Hard` (ADR-08).
pub const MAX_ATTEMPTS: u8 = 2;

/// Ошибочная карточка возвращается через столько карточек (включительно), ADR-08.
pub const REPEAT_GAP_MIN: usize = 3;
/// См. [`REPEAT_GAP_MIN`].
pub const REPEAT_GAP_MAX: usize = 5;

/// Сколько раз за сессию карточка может вернуться после ошибки; дальше — до следующей сессии.
pub const MAX_SESSION_REPEATS: u8 = 3;

/// Карточек в одной сессии (первых показов, без повторов ошибок).
pub const SESSION_MAX_CARDS: usize = 20;

/// Минимум образцов времени для медианы; меньше — `Easy` не ставится.
pub const EASY_MIN_SAMPLES: usize = 5;

/// Сколько последних образцов времени берётся для медианы.
pub const EASY_WINDOW: usize = 20;

/// Допустимое смещение местного времени от UTC, минут (UTC−12…UTC+14 с запасом).
pub const MAX_UTC_OFFSET_MIN: i32 = 14 * 60;

/// Ключ настройки профиля: новых карточек в день (`u32`).
pub const SETTINGS_KEY_NEW_PER_DAY: &str = "srs.new_per_day";
/// Ключ настройки профиля: повторений в день (`u32`).
pub const SETTINGS_KEY_REVIEWS_PER_DAY: &str = "srs.reviews_per_day";

/// Порог стабильности (дней) уровня [`Mastery::Young`].
pub const MASTERY_YOUNG_DAYS: f32 = 7.0;
/// Порог стабильности (дней) уровня [`Mastery::Mature`].
pub const MASTERY_MATURE_DAYS: f32 = 21.0;

/// Оценка FSRS. Числа — как в `review_log.rating` (1–4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rating {
    /// Неверно или «не знаю».
    Again = 1,
    /// Верно с подсказкой или со второй попытки.
    Hard = 2,
    /// Верно.
    Good = 3,
    /// Верно и быстрее медианы ребёнка по шаблону.
    Easy = 4,
}

impl Rating {
    /// Значение колонки `review_log.rating`.
    #[must_use]
    pub const fn as_i64(self) -> i64 {
        self as i64
    }

    /// Из колонки `review_log.rating`; вне 1–4 — `None`.
    #[must_use]
    pub const fn from_i64(value: i64) -> Option<Self> {
        match value {
            1 => Some(Self::Again),
            2 => Some(Self::Hard),
            3 => Some(Self::Good),
            4 => Some(Self::Easy),
            _ => None,
        }
    }
}

/// Исход одного показа карточки (последняя попытка).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReviewOutcome {
    /// Последняя попытка верна. «Не знаю» — `false`.
    pub correct: bool,
    /// Номер последней попытки, с 1 (≤ [`MAX_ATTEMPTS`]).
    pub attempts: u8,
    /// Ребёнок открывал подсказку.
    pub hint_used: bool,
    /// Время показа до последнего ответа, мс (от фронтенда, не доверенное: только для `Easy`).
    pub duration_ms: u32,
}

/// Оценка по таблице ADR-08. `median_ms` — [`median_ms`] времени верных ответов ребёнка
/// по этому шаблону; `None` — `Easy` не ставится.
#[must_use]
pub fn rating_from_outcome(outcome: &ReviewOutcome, median_ms: Option<u32>) -> Rating {
    if !outcome.correct {
        Rating::Again
    } else if outcome.attempts >= 2 || outcome.hint_used {
        Rating::Hard
    } else if median_ms.is_some_and(|median| outcome.duration_ms < median) {
        Rating::Easy
    } else {
        Rating::Good
    }
}

/// Медиана образцов (для чётного числа — меньшая из двух средних); меньше
/// [`EASY_MIN_SAMPLES`] — `None`. Берутся первые [`EASY_WINDOW`] образцов (вызывающий
/// передаёт их от новых к старым).
#[must_use]
pub fn median_ms(samples: &[u32]) -> Option<u32> {
    let window = &samples[..samples.len().min(EASY_WINDOW)];
    if window.len() < EASY_MIN_SAMPLES {
        return None;
    }
    let mut sorted = window.to_vec();
    sorted.sort_unstable();
    let len = sorted.len();
    let median = if len % 2 == 1 {
        sorted[len / 2]
    } else {
        // Чётное число: меньшая из двух средних.
        sorted[len / 2 - 1]
    };
    Some(median)
}

/// Состояние памяти FSRS-6 (колонки `cards.stability`, `cards.difficulty`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MemoryState {
    /// Стабильность, дней.
    pub stability: f32,
    /// Сложность, 1–10.
    pub difficulty: f32,
}

/// Расписание карточки.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CardState {
    /// `None` — новая (ещё не повторялась).
    pub memory: Option<MemoryState>,
    /// Срок, unix ms UTC.
    pub due_ms: i64,
    /// Последнее повторение, unix ms UTC.
    pub last_review_ms: Option<i64>,
    /// Повторений (первых показов в сессиях).
    pub reps: u32,
    /// Забываний: `Again` у уже повторявшейся карточки.
    pub lapses: u32,
}

impl CardState {
    /// Новая карточка со сроком `now_ms`.
    #[must_use]
    pub const fn new_card(now_ms: i64) -> Self {
        Self {
            memory: None,
            due_ms: now_ms,
            last_review_ms: None,
            reps: 0,
            lapses: 0,
        }
    }

    /// Ещё не повторялась.
    #[must_use]
    pub const fn is_new(&self) -> bool {
        self.memory.is_none()
    }
}

/// Итог [`Scheduler::review`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scheduled {
    /// Новое расписание: `last_review_ms = now`, `reps + 1`, `lapses` по правилу.
    pub state: CardState,
    /// Интервал до `due`, целых дней (1…[`MAX_INTERVAL_DAYS`]).
    pub interval_days: u32,
    /// Дней с прошлого повторения (`review_log.elapsed_days`); новая — 0.
    pub elapsed_days: f64,
}

/// Ошибка планировщика.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SrsError {
    /// `fsrs` отверг параметры или вход (стабильность ≤ 0, NaN из БД).
    #[error("fsrs: {0}")]
    Fsrs(String),
}

/// Обёртка над `fsrs::FSRS` с параметрами FSRS-6 по умолчанию (ADR-34 п. 1).
#[derive(Clone)]
pub struct Scheduler {
    fsrs: fsrs::FSRS,
}

impl fmt::Debug for Scheduler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Scheduler").finish_non_exhaustive()
    }
}

impl Scheduler {
    /// Планировщик с параметрами по умолчанию.
    ///
    /// # Errors
    ///
    /// [`SrsError::Fsrs`], если `fsrs` отверг параметры (не бывает для встроенных).
    pub fn new() -> Result<Self, SrsError> {
        let fsrs = fsrs::FSRS::new(&[]).map_err(|e| SrsError::Fsrs(format!("{e:?}")))?;
        Ok(Self { fsrs })
    }

    /// Применяет оценку: `next_states(memory, DESIRED_RETENTION, elapsed_days(last, now))`,
    /// выбирает состояние по `rating`, `interval_days = round(interval)` в
    /// 1…[`MAX_INTERVAL_DAYS`], `due = now + interval_days · DAY_MS`. `lapses + 1` только
    /// для `Again` у неновой карточки.
    ///
    /// # Errors
    ///
    /// [`SrsError::Fsrs`] — `fsrs` отверг состояние.
    pub fn review(
        &self,
        card: &CardState,
        rating: Rating,
        now_ms: i64,
    ) -> Result<Scheduled, SrsError> {
        let days = elapsed_days(card.last_review_ms, now_ms);

        // `fsrs` проверяет только конечность; NaN и неположительную стабильность
        // отвергаем сами, чтобы не отдавать в библиотеку заведомо битое состояние БД.
        if let Some(memory) = card.memory
            && (memory.stability.is_nan() || memory.stability <= 0.0 || memory.difficulty.is_nan())
        {
            return Err(SrsError::Fsrs("invalid memory state".to_string()));
        }
        let memory = card.memory.map(|memory| fsrs::MemoryState {
            stability: memory.stability,
            difficulty: memory.difficulty,
        });

        let next = self
            .fsrs
            .next_states(memory, DESIRED_RETENTION, days)
            .map_err(|error| SrsError::Fsrs(format!("{error:?}")))?;
        let item = match rating {
            Rating::Again => next.again,
            Rating::Hard => next.hard,
            Rating::Good => next.good,
            Rating::Easy => next.easy,
        };

        let rounded = item.interval.round();
        let interval_days = if rounded.is_nan() || rounded < 1.0 {
            1
        } else if rounded > MAX_INTERVAL_DAYS as f32 {
            MAX_INTERVAL_DAYS
        } else {
            rounded as u32
        };
        let due_ms = now_ms.saturating_add(i64::from(interval_days) * DAY_MS);
        let lapsed = rating == Rating::Again && !card.is_new();
        let state = CardState {
            memory: Some(MemoryState {
                stability: item.memory.stability,
                difficulty: item.memory.difficulty,
            }),
            due_ms,
            last_review_ms: Some(now_ms),
            reps: card.reps.saturating_add(1),
            lapses: card.lapses.saturating_add(u32::from(lapsed)),
        };

        Ok(Scheduled {
            state,
            interval_days,
            elapsed_days: f64::from(days),
        })
    }
}

/// Целых дней между `last_review_ms` и `now_ms` (вниз, не меньше 0); `None` — 0.
#[must_use]
pub fn elapsed_days(last_review_ms: Option<i64>, now_ms: i64) -> u32 {
    let Some(last_review_ms) = last_review_ms else {
        return 0;
    };
    let elapsed_ms = now_ms.saturating_sub(last_review_ms).max(0);
    u32::try_from(elapsed_ms / DAY_MS).unwrap_or(u32::MAX)
}

/// Начало местных суток, содержащих `now_ms`, unix ms UTC. `utc_offset_min` — смещение
/// местного времени от UTC (`-Date.getTimezoneOffset()`), обрезается до
/// ±[`MAX_UTC_OFFSET_MIN`].
#[must_use]
pub fn day_start_ms(now_ms: i64, utc_offset_min: i32) -> i64 {
    let offset_min = i64::from(utc_offset_min.clamp(-MAX_UTC_OFFSET_MIN, MAX_UTC_OFFSET_MIN));
    let offset_ms = offset_min * 60_000;
    let local_ms = now_ms.saturating_add(offset_ms);
    // `rem_euclid` — начало суток и для отрицательного `local_ms`; вычитание вместо
    // `div_euclid * DAY_MS` не переполняет на краю `i64`.
    let start_local_ms = local_ms.saturating_sub(local_ms.rem_euclid(DAY_MS));
    start_local_ms.saturating_sub(offset_ms)
}

/// Дневные лимиты профиля (ADR-08: настройка профиля).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DailyLimits {
    /// Новых карточек в день, 0…[`DailyLimits::MAX_NEW_PER_DAY`].
    pub new_per_day: u32,
    /// Повторений в день, 0…[`DailyLimits::MAX_REVIEWS_PER_DAY`].
    pub reviews_per_day: u32,
}

impl DailyLimits {
    /// Верхняя граница `new_per_day`.
    pub const MAX_NEW_PER_DAY: u32 = 100;
    /// Верхняя граница `reviews_per_day`.
    pub const MAX_REVIEWS_PER_DAY: u32 = 500;

    /// Значения вне диапазона обрезаются.
    #[must_use]
    pub fn clamped(self) -> Self {
        Self {
            new_per_day: self.new_per_day.min(Self::MAX_NEW_PER_DAY),
            reviews_per_day: self.reviews_per_day.min(Self::MAX_REVIEWS_PER_DAY),
        }
    }

    /// Остаток на сегодня (насыщающее вычитание).
    #[must_use]
    pub const fn remaining(self, done: DayCounts) -> DayCounts {
        DayCounts {
            new_cards: self.new_per_day.saturating_sub(done.new_cards),
            reviews: self.reviews_per_day.saturating_sub(done.reviews),
        }
    }
}

impl Default for DailyLimits {
    /// 10 новых и 50 повторений: ~10–15 минут для ребёнка 8–11 лет.
    fn default() -> Self {
        Self {
            new_per_day: 10,
            reviews_per_day: 50,
        }
    }
}

/// Счётчики за сутки (или остаток лимита).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DayCounts {
    /// Новые карточки (первое повторение в эти сутки).
    pub new_cards: u32,
    /// Повторения карточек, повторявшихся раньше.
    pub reviews: u32,
}

/// Что пишется в `review_log.outcome_json` (`03_DATA_MODEL.md`). Только локально.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewLogOutcome {
    /// Последняя попытка верна.
    pub correct: bool,
    /// Попыток.
    pub attempts: u8,
    /// Подсказок (0 или 1).
    pub hints: u8,
    /// Последний ответ; `None` — «не знаю».
    pub answer: Option<Answer>,
}

/// Уровень усвоения записи словаря (метафора T-405: семечко → росток → куст → дерево).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mastery {
    /// Ни одна карточка не повторялась (или карточек нет).
    New,
    /// Есть неповторённая карточка или минимальная стабильность < [`MASTERY_YOUNG_DAYS`].
    Learning,
    /// Минимальная стабильность < [`MASTERY_MATURE_DAYS`].
    Young,
    /// Минимальная стабильность ≥ [`MASTERY_MATURE_DAYS`].
    Mature,
}

/// Уровень записи по состояниям её неприостановленных карточек.
#[must_use]
pub fn mastery(cards: &[Option<MemoryState>]) -> Mastery {
    if cards.is_empty() || cards.iter().all(Option::is_none) {
        return Mastery::New;
    }
    if cards.iter().any(Option::is_none) {
        return Mastery::Learning;
    }
    let min_stability = cards
        .iter()
        .flatten()
        .map(|memory| memory.stability)
        .fold(f32::INFINITY, f32::min);
    if min_stability < MASTERY_YOUNG_DAYS {
        Mastery::Learning
    } else if min_stability < MASTERY_MATURE_DAYS {
        Mastery::Young
    } else {
        Mastery::Mature
    }
}

#[cfg(test)]
mod tests;
