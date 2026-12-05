//! Доменное ядро My Personal Tutor: модель курса, разметка, токенизация, валидация,
//! выравнивание слов по фонемам синтеза, проверка ответов, интервальное повторение.
//!
//! Крейт не делает IO, не зависит от Tauri и других крейтов проекта
//! (`docs/01_ARCHITECTURE.md` §2). Весь код детерминирован.

pub mod align;
pub mod cards;
pub mod clock;
pub mod markup;
pub mod model;
pub mod package;
pub mod quiz;
pub mod rng;
pub mod srs;
pub mod tokenize;
pub mod validate;

/// Версия крейта `mpt-core` (совпадает с версией workspace).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    /// Версия — `MAJOR.MINOR.PATCH`, для предварительных сборок с суффиксом `-alpha.N` или
    /// `-beta.N` (ADR-26).
    #[test]
    fn version_is_semver_release_or_prerelease() {
        let (core, pre) = VERSION.split_once('-').unwrap_or((VERSION, ""));
        let parts: Vec<&str> = core.split('.').collect();
        assert_eq!(
            parts.len(),
            3,
            "version {VERSION} must be MAJOR.MINOR.PATCH[-alpha.N|-beta.N]"
        );
        assert!(parts.iter().all(|p| p.parse::<u64>().is_ok()));
        if !pre.is_empty() {
            let (channel, n) = pre.split_once('.').unwrap_or((pre, ""));
            assert!(matches!(channel, "alpha" | "beta"), "channel in {VERSION}");
            assert!(n.parse::<u64>().is_ok(), "pre-release number in {VERSION}");
        }
    }
}
