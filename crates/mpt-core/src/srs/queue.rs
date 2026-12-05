//! Очередь сессии повторения (ADR-08, ADR-34 п. 4): первые показы и повтор ошибок.
//!
//! Повторы ошибок — дело сессии, а не FSRS: они не меняют расписание и не пишутся в
//! `review_log`.

use std::collections::HashSet;

use crate::rng::SeededRng;

use super::{MAX_ATTEMPTS, MAX_SESSION_REPEATS, REPEAT_GAP_MAX, REPEAT_GAP_MIN, SESSION_MAX_CARDS};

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
    /// Показы в порядке прохождения; голова — текущий.
    slots: Vec<QueueSlot>,
    /// Первых показов осталось (без повторов ошибок и пропущенных).
    total: u32,
    /// Первых показов окончено.
    done: u32,
    /// Seed сессии: выбор позиции повтора ошибки.
    seed: u64,
}

impl SessionQueue {
    /// Строит очередь: сначала `due` (в переданном порядке: срок, id), не больше
    /// `max_reviews`, затем `new` (порядок добавления в словарь), не больше `max_new` и не
    /// больше одной новой карточки на `vocab_id`; всего ≤ [`super::SESSION_MAX_CARDS`].
    /// Затем соседние карточки одной записи разводятся, если это возможно (стабильно, без
    /// случайности). Повторяющиеся `card_id` отбрасываются.
    #[must_use]
    pub fn build(
        due: &[QueueCard],
        new: &[QueueCard],
        max_reviews: u32,
        max_new: u32,
        seed: u64,
    ) -> Self {
        let mut slots = Vec::new();
        let mut seen_cards = HashSet::new();
        let mut reviews = 0u32;

        for card in due {
            if reviews >= max_reviews || slots.len() >= SESSION_MAX_CARDS {
                break;
            }
            if !seen_cards.insert(card.card_id) {
                continue;
            }
            slots.push(QueueSlot {
                card: *card,
                repeat: 0,
                attempts: 0,
            });
            reviews += 1;
        }

        let mut new_count = 0u32;
        let mut new_vocab = HashSet::new();
        for card in new {
            if new_count >= max_new || slots.len() >= SESSION_MAX_CARDS {
                break;
            }
            if seen_cards.contains(&card.card_id) {
                continue;
            }
            if !new_vocab.insert(card.vocab_id) {
                continue;
            }
            seen_cards.insert(card.card_id);
            slots.push(QueueSlot {
                card: *card,
                repeat: 0,
                attempts: 0,
            });
            new_count += 1;
        }

        // Развести соседей одной записи: ближайший отличающийся элемент переезжает на
        // позицию повторяющегося (стабильный сдвиг вправо).
        let mut index = 1;
        while index < slots.len() {
            let previous_vocab = slots[index - 1].card.vocab_id;
            if slots[index].card.vocab_id == previous_vocab {
                let different = (index + 1..slots.len())
                    .find(|&candidate| slots[candidate].card.vocab_id != previous_vocab);
                if let Some(candidate) = different {
                    let moved = slots.remove(candidate);
                    slots.insert(index, moved);
                }
            }
            index += 1;
        }

        Self {
            total: u32::try_from(slots.len()).unwrap_or(u32::MAX),
            slots,
            done: 0,
            seed,
        }
    }

    /// Текущий показ; `None` — сессия окончена.
    #[must_use]
    pub fn current(&self) -> Option<QueueSlot> {
        self.slots.first().copied()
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
    pub fn record_attempt(
        &mut self,
        card_id: i64,
        correct: bool,
        gave_up: bool,
    ) -> Result<Step, QueueError> {
        let Some(head) = self.slots.first().copied() else {
            return Err(QueueError::NotCurrent { card_id });
        };
        if head.card.card_id != card_id {
            return Err(QueueError::NotCurrent { card_id });
        }

        let attempts = head.attempts.saturating_add(1);
        if !correct && !gave_up && attempts < MAX_ATTEMPTS {
            if let Some(slot) = self.slots.first_mut() {
                slot.attempts = attempts;
            }
            return Ok(Step::Retry);
        }

        self.slots.remove(0);
        let first_showing = head.repeat == 0;
        if first_showing {
            self.done = self.done.saturating_add(1);
        }

        let mut requeued = false;
        if !correct && head.repeat < MAX_SESSION_REPEATS {
            let key = format!("{}#{}", head.card.card_id, head.repeat);
            let gap = REPEAT_GAP_MIN
                + SeededRng::for_key(self.seed, &key).below(REPEAT_GAP_MAX - REPEAT_GAP_MIN + 1);
            let at = gap.min(self.slots.len());
            self.slots.insert(
                at,
                QueueSlot {
                    card: head.card,
                    repeat: head.repeat.saturating_add(1),
                    attempts: 0,
                },
            );
            requeued = true;
        }

        Ok(Step::Done {
            first_showing,
            attempts,
            requeued,
        })
    }

    /// Убирает текущую карточку без оценки (упражнение не построилось: мало дистракторов,
    /// нет аудио у `listen`). Без текущей — ничего.
    pub fn skip_current(&mut self) {
        if let Some(head) = self.slots.first().copied() {
            self.slots.remove(0);
            if head.repeat == 0 {
                self.total = self.total.saturating_sub(1);
            }
        }
    }

    /// Убирает все показы карточек записи `vocab_id` (запись удалена во время сессии).
    pub fn remove_vocab(&mut self, vocab_id: i64) {
        let mut removed_first_showings = 0u32;
        self.slots.retain(|slot| {
            if slot.card.vocab_id != vocab_id {
                return true;
            }
            if slot.repeat == 0 {
                removed_first_showings = removed_first_showings.saturating_add(1);
            }
            false
        });
        self.total = self.total.saturating_sub(removed_first_showings);
    }

    /// Окончено первых показов.
    #[must_use]
    pub fn done(&self) -> u32 {
        self.done
    }

    /// Всего первых показов в сессии (без повторов ошибок и без пропущенных).
    #[must_use]
    pub fn total(&self) -> u32 {
        self.total
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    fn card(card_id: i64, vocab_id: i64) -> QueueCard {
        QueueCard { card_id, vocab_id }
    }

    fn ids(queue: &SessionQueue) -> Vec<i64> {
        queue.slots.iter().map(|slot| slot.card.card_id).collect()
    }

    fn complete_wrong(queue: &mut SessionQueue, card_id: i64) -> Step {
        assert_eq!(queue.record_attempt(card_id, false, false), Ok(Step::Retry));
        queue.record_attempt(card_id, false, false).unwrap()
    }

    #[test]
    fn build_takes_due_then_new_up_to_limits() {
        let due: Vec<QueueCard> = (1..=30).map(|id| card(id, id)).collect();
        let new: Vec<QueueCard> = (100..=130).map(|id| card(id, id)).collect();

        let queue = SessionQueue::build(&due, &new, 5, 3, 1);
        assert_eq!(ids(&queue), vec![1, 2, 3, 4, 5, 100, 101, 102]);
        assert_eq!(queue.total(), 8);
        assert_eq!(queue.done(), 0);
    }

    #[test]
    fn build_caps_session_and_keeps_due_first() {
        let due: Vec<QueueCard> = (1..=25).map(|id| card(id, id)).collect();
        let new: Vec<QueueCard> = (100..=110).map(|id| card(id, id)).collect();

        let queue = SessionQueue::build(&due, &new, 100, 100, 1);
        assert_eq!(queue.slots.len(), SESSION_MAX_CARDS);
        assert_eq!(ids(&queue), (1..=20).collect::<Vec<_>>());

        let due: Vec<QueueCard> = (1..=18).map(|id| card(id, id)).collect();
        let new: Vec<QueueCard> = (100..=110).map(|id| card(id, id)).collect();
        let queue = SessionQueue::build(&due, &new, 100, 100, 1);
        assert_eq!(queue.slots.len(), SESSION_MAX_CARDS);
        assert_eq!(ids(&queue), (1..=18).chain(100..=101).collect::<Vec<_>>());
    }

    #[test]
    fn build_keeps_one_new_card_per_vocab() {
        let new = vec![
            card(10, 7),
            card(11, 7),
            card(12, 8),
            card(13, 8),
            card(14, 9),
        ];
        let queue = SessionQueue::build(&[], &new, 0, 10, 1);
        assert_eq!(ids(&queue), vec![10, 12, 14]);
    }

    #[test]
    fn build_drops_duplicate_card_ids_across_due_and_new() {
        let due = vec![card(1, 1), card(1, 2), card(2, 3)];
        let new = vec![card(2, 4), card(3, 5), card(3, 6)];
        let queue = SessionQueue::build(&due, &new, 10, 10, 1);
        assert_eq!(ids(&queue), vec![1, 2, 3]);
        assert_eq!(queue.total(), 3);
    }

    #[test]
    fn build_spreads_same_vocab_neighbours_stably() {
        let due = vec![card(1, 1), card(2, 1), card(3, 2)];
        let queue = SessionQueue::build(&due, &[], 10, 0, 1);
        assert_eq!(
            queue
                .slots
                .iter()
                .map(|slot| (slot.card.card_id, slot.card.vocab_id))
                .collect::<Vec<_>>(),
            vec![(1, 1), (3, 2), (2, 1)]
        );

        // Сдвиг вправо стабилен: [a, a, a, b] → [a, b, a, a].
        let due = vec![card(1, 1), card(2, 1), card(3, 1), card(4, 2)];
        let queue = SessionQueue::build(&due, &[], 10, 0, 1);
        assert_eq!(ids(&queue), vec![1, 4, 2, 3]);
    }

    #[test]
    fn build_leaves_same_vocab_neighbours_when_impossible() {
        let due = vec![card(1, 1), card(2, 1)];
        let queue = SessionQueue::build(&due, &[], 10, 0, 1);
        assert_eq!(ids(&queue), vec![1, 2]);
        assert_eq!(queue.slots[0].card.vocab_id, queue.slots[1].card.vocab_id);
    }

    #[test]
    fn first_wrong_attempt_retries_same_card() {
        let mut queue = SessionQueue::build(&[card(1, 1), card(2, 2)], &[], 10, 0, 3);
        assert_eq!(queue.record_attempt(1, false, false), Ok(Step::Retry));
        assert_eq!(queue.current().unwrap().attempts, 1);
        assert_eq!(queue.done(), 0);
        assert_eq!(queue.total(), 2);
        assert_eq!(ids(&queue), vec![1, 2]);
    }

    #[test]
    fn give_up_ends_showing_immediately() {
        let mut queue = SessionQueue::build(&[card(1, 1)], &[], 10, 0, 3);
        assert_eq!(
            queue.record_attempt(1, false, true),
            Ok(Step::Done {
                first_showing: true,
                attempts: 1,
                requeued: true,
            })
        );
        assert_eq!(queue.done(), 1);
        assert_eq!(queue.total(), 1);
        assert_eq!(queue.current().unwrap().repeat, 1);
    }

    #[test]
    fn wrong_card_returns_after_three_to_five_cards() {
        let due: Vec<QueueCard> = (1..=10).map(|id| card(id, id)).collect();
        let seed = 42;
        let mut queue = SessionQueue::build(&due, &[], 10, 0, seed);

        let step = complete_wrong(&mut queue, 1);
        assert_eq!(
            step,
            Step::Done {
                first_showing: true,
                attempts: 2,
                requeued: true,
            }
        );

        let gap = REPEAT_GAP_MIN
            + SeededRng::for_key(seed, "1#0").below(REPEAT_GAP_MAX - REPEAT_GAP_MIN + 1);
        assert!((REPEAT_GAP_MIN..=REPEAT_GAP_MAX).contains(&gap));
        assert_eq!(queue.slots[gap].card.card_id, 1);
        assert_eq!(queue.slots[gap].repeat, 1);
        assert_eq!(queue.slots[gap].attempts, 0);
        // Первый показ уже окончен: в счёте он не повторяется.
        assert_eq!(queue.total(), 10);
        assert_eq!(queue.done(), 1);
    }

    #[test]
    fn wrong_card_goes_to_the_end_of_a_short_queue() {
        let mut queue = SessionQueue::build(&[card(1, 1), card(2, 2)], &[], 10, 0, 5);
        complete_wrong(&mut queue, 1);
        assert_eq!(queue.slots.len(), 2);
        assert_eq!(queue.slots[0].card.card_id, 2);
        assert_eq!(queue.slots[1].card.card_id, 1);
        assert_eq!(queue.slots[1].repeat, 1);
    }

    #[test]
    fn card_leaves_after_max_session_repeats() {
        let mut queue = SessionQueue::build(&[card(1, 1)], &[], 10, 0, 7);
        for repeat in 0..=MAX_SESSION_REPEATS {
            let step = complete_wrong(&mut queue, 1);
            assert_eq!(
                step,
                Step::Done {
                    first_showing: repeat == 0,
                    attempts: 2,
                    requeued: repeat < MAX_SESSION_REPEATS,
                }
            );
        }
        assert!(queue.current().is_none());
        assert_eq!(queue.done(), 1);
        assert_eq!(queue.total(), 1);
    }

    #[test]
    fn not_current_attempt_does_not_change_queue() {
        let mut queue = SessionQueue::build(&[card(1, 1), card(2, 2)], &[], 10, 0, 3);
        let before = queue.clone();
        assert_eq!(
            queue.record_attempt(999, true, false),
            Err(QueueError::NotCurrent { card_id: 999 })
        );
        assert_eq!(queue.slots, before.slots);
        assert_eq!(queue.total(), before.total());
        assert_eq!(queue.done(), before.done());

        let mut empty = SessionQueue::build(&[], &[], 10, 0, 3);
        assert_eq!(
            empty.record_attempt(1, true, false),
            Err(QueueError::NotCurrent { card_id: 1 })
        );
    }

    #[test]
    fn skip_and_remove_vocab_update_total_and_done() {
        let due = vec![card(1, 1), card(2, 2), card(3, 1), card(4, 4), card(5, 5)];
        let mut queue = SessionQueue::build(&due, &[], 10, 0, 3);
        assert_eq!(queue.total(), 5);

        queue.skip_current();
        assert_eq!(queue.current().unwrap().card.card_id, 2);
        assert_eq!(queue.total(), 4);
        assert_eq!(queue.done(), 0);

        assert_eq!(
            queue.record_attempt(2, true, false),
            Ok(Step::Done {
                first_showing: true,
                attempts: 1,
                requeued: false,
            })
        );
        assert_eq!(queue.total(), 4);
        assert_eq!(queue.done(), 1);

        queue.remove_vocab(1);
        assert_eq!(queue.total(), 3);
        assert_eq!(queue.current().unwrap().card.card_id, 4);

        complete_wrong(&mut queue, 4);
        assert_eq!(queue.total(), 3);
        assert_eq!(queue.done(), 2);
        assert_eq!(queue.slots.last().unwrap().card.card_id, 4);

        // Повтор ошибки удалённой записи не уменьшает `total` (первый показ уже окончен).
        queue.remove_vocab(4);
        assert_eq!(queue.total(), 3);
        assert_eq!(queue.current().unwrap().card.card_id, 5);
    }

    #[test]
    fn same_seed_gives_same_order() {
        let due: Vec<QueueCard> = (1..=8).map(|id| card(id, id)).collect();
        let mut first = SessionQueue::build(&due, &[], 8, 0, 2026);
        let mut second = SessionQueue::build(&due, &[], 8, 0, 2026);
        for queue in [&mut first, &mut second] {
            complete_wrong(queue, 1);
            complete_wrong(queue, 2);
        }
        assert_eq!(ids(&first), ids(&second));
    }
}
