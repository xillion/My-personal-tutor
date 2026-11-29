//! Часы домена (`docs/01_ARCHITECTURE.md` §4, §7).
//!
//! Время везде — unix-миллисекунды UTC в `i64` (`docs/03_DATA_MODEL.md`). Системные часы
//! (`SystemClock`) живут в `mpt-storage`: `mpt-core` не делает IO.

use std::sync::atomic::{AtomicI64, Ordering};

/// Источник текущего времени.
///
/// `Send + Sync`: экземпляр хранится в состоянии Tauri и разделяется между потоками.
pub trait Clock: Send + Sync {
    /// Текущее время, unix ms UTC. До 1970 года — отрицательное значение.
    fn now_ms(&self) -> i64;
}

/// Фиктивные часы для тестов: возвращают заданное время, пока его не изменят.
///
/// Изменение через `&self` (атомик), чтобы часы можно было передавать как `&dyn Clock` и
/// двигать между вызовами.
#[derive(Debug, Default)]
pub struct FixedClock {
    ms: AtomicI64,
}

impl FixedClock {
    /// Часы, показывающие `ms`.
    #[must_use]
    pub const fn new(ms: i64) -> Self {
        Self {
            ms: AtomicI64::new(ms),
        }
    }

    /// Устанавливает текущее время.
    pub fn set(&self, ms: i64) {
        self.ms.store(ms, Ordering::SeqCst);
    }

    /// Сдвигает время на `delta_ms` (может быть отрицательным; переполнение насыщается).
    pub fn advance(&self, delta_ms: i64) {
        // try_update с Some(..) никогда не возвращает Err.
        let _ = self.ms.try_update(Ordering::SeqCst, Ordering::SeqCst, |v| {
            Some(v.saturating_add(delta_ms))
        });
    }
}

impl Clock for FixedClock {
    fn now_ms(&self) -> i64 {
        self.ms.load(Ordering::SeqCst)
    }
}
