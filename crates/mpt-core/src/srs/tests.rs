//! Тесты SRS. Табличные тесты `rating_from_outcome`, очереди и симуляция 30 дней — T-402.2.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::*;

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
