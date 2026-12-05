//! Хранилище SQLite и миграции My Personal Tutor.
//!
//! Зависит только от `mpt-core` (`docs/01_ARCHITECTURE.md` §2). Контракт T-003 и решения по
//! спорным местам — `docs/03_DATA_MODEL.md`, раздел «Контракт хранилища (T-003)».
//!
//! Использование: `Db::open(path)?`, затем `db.profiles().list()?`,
//! `db.settings().get(&SettingsScope::Global, "session.last_profile_id")?`.

mod cards;
mod clock;
mod courses;
mod db;
mod error;
mod profiles;
mod settings;
mod vocab;

pub use cards::{CardCounts, CardRow, Cards, ReviewLog, ReviewLogEntry, ReviewRecord};
pub use clock::SystemClock;
pub use courses::{CourseInstall, Courses, InstallReport};
pub use db::{Db, SCHEMA_VERSION};
pub use error::StorageError;
pub use profiles::Profiles;
pub use settings::{SETTINGS_KEY_MAX_LEN, SETTINGS_VALUE_MAX_BYTES, Settings, SettingsScope};
pub use vocab::{
    CourseEntryAdd, CourseEntrySync, CourseSyncTarget, EntryMedia, Vocab, VocabEdit,
    VocabSyncReport,
};

/// Версия крейта `mpt-storage` (совпадает с версией workspace).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_workspace_version_with_core() {
        assert_eq!(VERSION, mpt_core::VERSION);
    }
}
