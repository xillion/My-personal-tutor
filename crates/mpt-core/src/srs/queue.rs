//! Очередь сессии повторения (ADR-08, ADR-34 п. 4): первые показы и повтор ошибок.
//!
//! Повторы ошибок — дело сессии, а не FSRS: они не меняют расписание и не пишутся в
//! `review_log`.

/// Карточка-кандидат в сессию.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueueCard {
    /// `cards.id`.
    pub card_id: i64,
    /// `cards.vocab_id`: карточки одной записи не идут подряд.
    pub vocab_id: i64,
}

/// Текущий показ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueueSlot {
    /// Карточка.
    pub card: QueueCard,
    /// 0 — первый показ в сессии, иначе номер повтора после ошибки.
    pub repeat: u8,
    /// Попыток уже сделано в этом показе.
    pub attempts: u8,
}

/// Итог попытки.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Неверно, попытка ещё есть: правильный ответ не показывать.
    Retry,
    /// Показ окончен.
    Done {
        /// Это первый показ: вызывающий оценивает (`rating_from_outcome`) и пишет FSRS.
        first_showing: bool,
        /// Попыток в показе.
        attempts: u8,
        /// Карточка вернётся в эту сессию (ошибка, лимит повторов не исчерпан).
        requeued: bool,
    },
}

/// Ошибка очереди: ответ не на текущую карточку (устаревший клиент, двойной клик).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum QueueError {
    /// `card_id` не текущая карточка или очередь пуста.
    #[error("card {card_id} is not current in the review session")]
    NotCurrent {
        /// Присланный id.
        card_id: i64,
    },
}

/// Очередь сессии. Детерминирована при фиксированном `seed`.
#[derive(Debug, Clone)]
pub struct SessionQueue {
    // Поля — реализация T-402.2 (порядок показов, счётчики повторов и попыток, seed).
    _private: (),
}

impl SessionQueue {
    /// Строит очередь: сначала `due` (в переданном порядке: срок, id), не больше
    /// `max_reviews`, затем `new` (порядок добавления в словарь), не больше `max_new` и не
    /// больше одной новой карточки на `vocab_id`; всего ≤ [`super::SESSION_MAX_CARDS`].
    /// Затем соседние карточки одной записи разводятся, если это возможно (стабильно, без
    /// случайности). Повторяющиеся `card_id` отбрасываются.
    #[must_use]
    #[allow(clippy::todo)] // реализация — T-402.2
    pub fn build(
        due: &[QueueCard],
        new: &[QueueCard],
        max_reviews: u32,
        max_new: u32,
        seed: u64,
    ) -> Self {
        let _ = (due, new, max_reviews, max_new, seed);
        todo!()
    }

    /// Текущий показ; `None` — сессия окончена.
    #[must_use]
    #[allow(clippy::todo)] // реализация — T-402.2
    pub fn current(&self) -> Option<QueueSlot> {
        todo!()
    }

    /// Попытка ответа на текущую карточку. `gave_up` («не знаю») заканчивает показ.
    /// Показ окончен, если верно, `gave_up` или попыток [`super::MAX_ATTEMPTS`]. Неверный
    /// окончательный ответ возвращает карточку через `REPEAT_GAP_MIN…REPEAT_GAP_MAX` карточек
    /// (`SeededRng::for_key(seed, "{card_id}#{repeat}")`; если очередь короче — в конец),
    /// пока повторов меньше [`super::MAX_SESSION_REPEATS`].
    ///
    /// # Errors
    ///
    /// [`QueueError::NotCurrent`] — `card_id` не текущая; очередь не меняется.
    #[allow(clippy::todo)] // реализация — T-402.2
    pub fn record_attempt(
        &mut self,
        card_id: i64,
        correct: bool,
        gave_up: bool,
    ) -> Result<Step, QueueError> {
        let _ = (card_id, correct, gave_up);
        todo!()
    }

    /// Убирает текущую карточку без оценки (упражнение не построилось: мало дистракторов,
    /// нет аудио у `listen`). Без текущей — ничего.
    #[allow(clippy::todo)] // реализация — T-402.2
    pub fn skip_current(&mut self) {
        todo!()
    }

    /// Убирает все показы карточек записи `vocab_id` (запись удалена во время сессии).
    #[allow(clippy::todo)] // реализация — T-402.2
    pub fn remove_vocab(&mut self, vocab_id: i64) {
        let _ = vocab_id;
        todo!()
    }

    /// Окончено первых показов.
    #[must_use]
    #[allow(clippy::todo)] // реализация — T-402.2
    pub fn done(&self) -> u32 {
        todo!()
    }

    /// Всего первых показов в сессии (без повторов ошибок и без пропущенных).
    #[must_use]
    #[allow(clippy::todo)] // реализация — T-402.2
    pub fn total(&self) -> u32 {
        todo!()
    }
}
