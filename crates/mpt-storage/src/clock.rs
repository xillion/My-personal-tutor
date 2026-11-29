//! Системные часы (`docs/01_ARCHITECTURE.md` §4): первый потребитель с IO — хранилище.

use std::time::{SystemTime, UNIX_EPOCH};

use mpt_core::clock::Clock;

/// Часы ОС: `SystemTime::now()` в unix ms UTC.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> i64 {
        // Время до эпохи — отрицательное; значения за пределами i64 насыщаются.
        match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(d) => i64::try_from(d.as_millis()).unwrap_or(i64::MAX),
            Err(e) => i64::try_from(e.duration().as_millis()).map_or(i64::MIN, |ms| -ms),
        }
    }
}
