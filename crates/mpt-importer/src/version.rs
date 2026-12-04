//! Сравнение версий (ADR-31 п. 3–4): `min_app_version` и понижение версии курса.

use mpt_core::model::{InstalledCourse, Manifest};

use crate::ImportError;

/// Минимальный поддерживаемый `format_version` (максимальный —
/// `mpt_core::model::FORMAT_VERSION`).
pub const MIN_FORMAT_VERSION: u32 = 1;

/// Что делает импорт относительно установленной версии курса.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpgradeKind {
    /// Курса нет в БД (или он удалён — восстановление тоже `Install`).
    Install,
    /// Версия пакета выше установленной, либо та же версия с другим `content_hash`
    /// (пересборка автором).
    Update,
    /// Тот же `content_hash`, курс установлен: ничего не меняется.
    Unchanged,
}

/// Проверяет `min_app_version` пакета против версии приложения `app_version`.
///
/// Сравниваются только `MAJOR.MINOR.PATCH` (pre-release и build отбрасываются с обеих
/// сторон), поэтому `0.1.0-alpha.1` принимает пакет с `min_app_version = "0.1.0"`.
///
/// # Errors
///
/// `AppTooOld`, если ядро `min_app_version` больше ядра `app_version`; `BadManifest`, если
/// `min_app_version` не semver. `app_version` не semver — инвариант сборки (версия из
/// `Cargo.toml`), такой случай тоже даёт `BadManifest` с пометкой `app_version`.
#[allow(clippy::todo)] // реализация — T-201.2
pub fn check_app_version(min_app_version: &str, app_version: &str) -> Result<(), ImportError> {
    let _ = (min_app_version, app_version);
    todo!("T-201.2")
}

/// Решает, что делать с пакетом `incoming` при строке курса `installed` из БД (`None` —
/// курса в БД нет).
///
/// Порядок: курса нет или он `Removed` → `Install` (версия не сравнивается); тот же
/// `content_hash` → `Unchanged`; `incoming.version < installed.version` по полному semver
/// (с pre-release) → `Downgrade`; иначе `Update`.
///
/// # Errors
///
/// `Downgrade`; `BadManifest`, если версии не semver.
#[allow(clippy::todo)] // реализация — T-201.2
pub fn check_upgrade(
    installed: Option<&InstalledCourse>,
    incoming: &Manifest,
) -> Result<UpgradeKind, ImportError> {
    let _ = (installed, incoming);
    todo!("T-201.2")
}
