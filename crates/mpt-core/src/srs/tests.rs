//! Тесты SRS. Табличные тесты `rating_from_outcome`, очереди и симуляция 30 дней — T-402.2.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::*;
use crate::clock::{Clock, FixedClock};
use crate::rng::SeededRng;

fn outcome(correct: bool, attempts: u8, hint_used: bool, duration_ms: u32) -> ReviewOutcome {
    ReviewOutcome {
        correct,
        attempts,
        hint_used,
        duration_ms,
    }
}

#[test]
fn rating_round_trips_review_log_column() {
    for rating in [Rating::Again, Rating::Hard, Rating::Good, Rating::Easy] {
        assert_eq!(Rating::from_i64(rating.as_i64()), Some(rating));
    }
    assert_eq!(Rating::from_i64(0), None);
    assert_eq!(Rating::from_i64(5), None);
}

#[test]
fn daily_limits_clamp_and_remaining_saturate() {
    let limits = DailyLimits {
        new_per_day: 1_000,
        reviews_per_day: 10_000,
    }
    .clamped();
    assert_eq!(limits.new_per_day, DailyLimits::MAX_NEW_PER_DAY);
    assert_eq!(limits.reviews_per_day, DailyLimits::MAX_REVIEWS_PER_DAY);

    let left = DailyLimits::default().remaining(DayCounts {
        new_cards: 12,
        reviews: 7,
    });
    assert_eq!(
        left,
        DayCounts {
            new_cards: 0,
            reviews: 43
        }
    );
}

#[test]
fn scheduler_builds_with_default_parameters() {
    assert!(Scheduler::new().is_ok());
}

#[test]
fn rating_from_outcome_follows_adr_table() {
    // Неверно или «не знаю» — Again, даже быстро и с подсказкой.
    assert_eq!(
        rating_from_outcome(&outcome(false, 1, false, 1), Some(100)),
        Rating::Again
    );
    assert_eq!(
        rating_from_outcome(&outcome(false, 2, true, 10), Some(100)),
        Rating::Again
    );

    // Со второй попытки — Hard (быстро или нет).
    assert_eq!(
        rating_from_outcome(&outcome(true, 2, false, 1), Some(100)),
        Rating::Hard
    );
    assert_eq!(
        rating_from_outcome(&outcome(true, 1, true, 1), None),
        Rating::Hard
    );

    // Easy — только если есть медиана и ответ строго быстрее неё.
    assert_eq!(
        rating_from_outcome(&outcome(true, 0, false, 50), Some(100)),
        Rating::Easy
    );
    assert_eq!(
        rating_from_outcome(&outcome(true, 1, false, 99), Some(100)),
        Rating::Easy
    );
    assert_eq!(
        rating_from_outcome(&outcome(true, 1, false, 100), Some(100)),
        Rating::Good
    );
    assert_eq!(
        rating_from_outcome(&outcome(true, 1, false, 150), Some(100)),
        Rating::Good
    );
    assert_eq!(
        rating_from_outcome(&outcome(true, 1, false, 1), None),
        Rating::Good
    );
}

#[test]
fn median_ms_takes_first_window_and_lower_middle() {
    assert_eq!(median_ms(&[]), None);
    assert_eq!(median_ms(&[1, 2, 3, 4]), None);
    assert_eq!(median_ms(&[5, 1, 4, 2, 3]), Some(3));
    assert_eq!(median_ms(&[1, 2, 3, 4, 5, 6]), Some(3));

    let thirty: Vec<u32> = (1..=30).collect();
    // Первые 20 (1…20), чётное число: меньшая средняя — 10, а не 21.
    assert_eq!(median_ms(&thirty), Some(10));
}

#[test]
fn elapsed_days_floors_and_saturates() {
    assert_eq!(elapsed_days(None, 123), 0);
    assert_eq!(elapsed_days(Some(0), DAY_MS - 1), 0);
    assert_eq!(elapsed_days(Some(0), DAY_MS), 1);
    assert_eq!(elapsed_days(Some(0), 3 * DAY_MS + 5), 3);
    assert_eq!(elapsed_days(Some(DAY_MS), 0), 0);
    assert_eq!(elapsed_days(Some(i64::MIN), i64::MAX), u32::MAX);
}

#[test]
fn day_start_ms_handles_offsets_midnight_and_negative_time() {
    assert_eq!(day_start_ms(0, 0), 0);
    assert_eq!(day_start_ms(DAY_MS - 1, 0), 0);
    assert_eq!(day_start_ms(DAY_MS, 0), DAY_MS);
    assert_eq!(day_start_ms(-1, 0), -DAY_MS);
    assert_eq!(day_start_ms(-DAY_MS, 0), -DAY_MS);

    // +180: локальные сутки начинаются в 21:00 UTC предыдущего дня.
    assert_eq!(day_start_ms(0, 180), -3 * 3_600_000);
    assert_eq!(day_start_ms(-10_800_000, 180), -10_800_000);

    // −300: локальные сутки начинаются в 05:00 UTC.
    assert_eq!(day_start_ms(0, -300), -DAY_MS + 5 * 3_600_000);

    // Смещение обрезается до ±840 минут.
    assert_eq!(day_start_ms(0, 900), day_start_ms(0, MAX_UTC_OFFSET_MIN));
    assert_eq!(day_start_ms(0, -900), day_start_ms(0, -MAX_UTC_OFFSET_MIN));

    // Насыщающее сложение на краях `i64` не паникует, даже если начало суток
    // непредставимо.
    let _ = day_start_ms(i64::MIN, -MAX_UTC_OFFSET_MIN);
    let _ = day_start_ms(i64::MAX, MAX_UTC_OFFSET_MIN);
}

#[test]
fn scheduler_new_card_for_every_rating() {
    let scheduler = Scheduler::new().unwrap();
    let now = 1_700_000_000_000;
    for rating in [Rating::Again, Rating::Hard, Rating::Good, Rating::Easy] {
        let scheduled = scheduler
            .review(&CardState::new_card(now), rating, now)
            .unwrap();
        assert!(scheduled.interval_days >= 1, "{rating:?}");
        assert!(scheduled.interval_days <= MAX_INTERVAL_DAYS, "{rating:?}");
        assert_eq!(scheduled.state.reps, 1, "{rating:?}");
        assert_eq!(scheduled.state.lapses, 0, "{rating:?}");
        assert_eq!(scheduled.state.last_review_ms, Some(now), "{rating:?}");
        assert_eq!(scheduled.elapsed_days, 0.0, "{rating:?}");
        assert!(scheduled.state.memory.is_some(), "{rating:?}");
        assert_eq!(
            scheduled.state.due_ms,
            now + i64::from(scheduled.interval_days) * DAY_MS,
            "{rating:?}"
        );
    }
}

#[test]
fn scheduler_new_card_intervals_are_ordered() {
    let scheduler = Scheduler::new().unwrap();
    let now = 1_700_000_000_000;
    let interval = |rating| {
        scheduler
            .review(&CardState::new_card(now), rating, now)
            .unwrap()
            .interval_days
    };
    let again = interval(Rating::Again);
    let hard = interval(Rating::Hard);
    let good = interval(Rating::Good);
    let easy = interval(Rating::Easy);
    assert!(easy >= good, "{easy} >= {good}");
    assert!(good >= hard, "{good} >= {hard}");
    assert!(hard >= again, "{hard} >= {again}");
    assert!(again >= 1);
}

#[test]
fn scheduler_rejects_invalid_memory_state() {
    let scheduler = Scheduler::new().unwrap();
    let now = 1_700_000_000_000;
    for memory in [
        MemoryState {
            stability: f32::NAN,
            difficulty: 5.0,
        },
        MemoryState {
            stability: 0.0,
            difficulty: 5.0,
        },
        MemoryState {
            stability: -1.0,
            difficulty: 5.0,
        },
        MemoryState {
            stability: 1.0,
            difficulty: f32::NAN,
        },
    ] {
        let mut card = CardState::new_card(now);
        card.memory = Some(memory);
        assert_eq!(
            scheduler.review(&card, Rating::Good, now),
            Err(SrsError::Fsrs("invalid memory state".to_string()))
        );
    }
}

#[test]
fn simulation_30_days_good_card_grows() {
    let scheduler = Scheduler::new().unwrap();
    let clock = FixedClock::new(1_700_000_000_000);
    let mut card = CardState::new_card(clock.now_ms());
    let mut intervals = Vec::new();

    for _ in 0..30 {
        let now = clock.now_ms();
        if card.due_ms <= now {
            let scheduled = scheduler.review(&card, Rating::Good, now).unwrap();
            assert!(scheduled.state.due_ms > now);
            intervals.push(scheduled.interval_days);
            card = scheduled.state;
        }
        clock.advance(DAY_MS);
    }

    assert!(intervals.len() >= 2, "{intervals:?}");
    assert!(
        intervals.windows(2).all(|pair| pair[1] >= pair[0]),
        "{intervals:?}"
    );
    assert!(intervals.last() > intervals.first(), "{intervals:?}");
}

#[test]
fn simulation_lapse_lowers_interval_then_recovers() {
    let scheduler = Scheduler::new().unwrap();
    let mut now = 1_700_000_000_000;
    let mut card = CardState::new_card(now);
    let mut previous = 0;

    for _ in 0..3 {
        let scheduled = scheduler.review(&card, Rating::Good, now).unwrap();
        previous = scheduled.interval_days;
        card = scheduled.state;
        now = card.due_ms;
    }

    let lapse = scheduler.review(&card, Rating::Again, now).unwrap();
    assert!(lapse.interval_days < previous, "{lapse:?} < {previous}");
    assert_eq!(lapse.state.lapses, 1);
    assert_eq!(lapse.state.reps, 4);

    let recovered = scheduler
        .review(&lapse.state, Rating::Good, lapse.state.due_ms)
        .unwrap();
    assert!(
        recovered.interval_days > lapse.interval_days,
        "{recovered:?} > {lapse:?}"
    );
    assert_eq!(recovered.state.lapses, 1);
}

#[test]
fn simulation_random_cards_keep_invariants() {
    let scheduler = Scheduler::new().unwrap();
    let ratings = [Rating::Again, Rating::Hard, Rating::Good, Rating::Easy];
    let mut rng = SeededRng::new(0x00C0_FFEE);
    let mut now = 1_700_000_000_000;

    for card_index in 0..20 {
        let mut card = CardState::new_card(now);
        let reviews = 1 + rng.below(6);
        for review_index in 0..reviews {
            let rating = ratings[rng.below(ratings.len())];
            let previous_review = card.last_review_ms;
            let scheduled = scheduler.review(&card, rating, now).unwrap();
            card = scheduled.state;

            let last_review = card.last_review_ms.unwrap();
            assert!(
                card.due_ms > last_review,
                "card {card_index}, review {review_index}"
            );
            assert_eq!(card.reps, (review_index + 1) as u32);
            assert!(scheduled.interval_days >= 1 && scheduled.interval_days <= MAX_INTERVAL_DAYS);
            assert_eq!(
                scheduled.elapsed_days,
                elapsed_days(previous_review, now) as f64
            );

            now = now.saturating_add(rng.below(10) as i64 * DAY_MS);
        }
    }
}

#[test]
fn mastery_levels_and_boundaries() {
    let memory = |stability: f32| {
        Some(MemoryState {
            stability,
            difficulty: 5.0,
        })
    };

    assert_eq!(mastery(&[]), Mastery::New);
    assert_eq!(mastery(&[None]), Mastery::New);
    assert_eq!(mastery(&[None, None]), Mastery::New);

    assert_eq!(mastery(&[None, memory(30.0)]), Mastery::Learning);

    assert_eq!(mastery(&[memory(6.9)]), Mastery::Learning);
    assert_eq!(mastery(&[memory(MASTERY_YOUNG_DAYS)]), Mastery::Young);
    assert_eq!(mastery(&[memory(20.9)]), Mastery::Young);
    assert_eq!(mastery(&[memory(MASTERY_MATURE_DAYS)]), Mastery::Mature);

    // Уровень — по минимальной стабильности неприостановленных карточек.
    assert_eq!(mastery(&[memory(30.0), memory(5.0)]), Mastery::Learning);
    assert_eq!(mastery(&[memory(30.0), memory(10.0)]), Mastery::Young);
    assert_eq!(mastery(&[memory(30.0), memory(25.0)]), Mastery::Mature);
}
