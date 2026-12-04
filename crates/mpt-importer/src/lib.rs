//! Безопасный импорт и обновление курсов (архивы — недоверенные данные, ADR-18, ADR-31).
//!
//! Зависит только от `mpt-core` (`docs/01_ARCHITECTURE.md` §2): БД обновляет `src-tauri`
//! (`library.rs`) между [`StagedPackage::activate`] и [`ActivatedInstall::commit`].
//!
//! Поток: [`stage_package`] → [`check_upgrade`] → [`StagedPackage::activate`] →
//! `mpt_storage::Courses::install` → [`ActivatedInstall::commit`] (или
//! [`ActivatedInstall::rollback`]). При запуске — [`sweep`].

mod error;
mod layout;
mod limits;
mod package;
mod version;

pub use error::{EntryIssue, ImportError, IntegrityIssue, LimitKind};
pub use layout::{ActivatedInstall, CourseLayout, SweepReport, remove_install_dir, sweep};
pub use limits::Limits;
pub use package::{ImportPhase, ImportProgress, StagedPackage, stage_package};
pub use version::{MIN_FORMAT_VERSION, UpgradeKind, check_app_version, check_upgrade};

/// Версия крейта `mpt-importer` (совпадает с версией workspace).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_workspace_version_with_core() {
        assert_eq!(VERSION, mpt_core::VERSION);
    }
}
