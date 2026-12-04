//! Сравнение версий (ADR-31 п. 3–4): `min_app_version` и понижение версии курса.

use mpt_core::model::{CourseStatus, InstalledCourse, Manifest};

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
pub fn check_app_version(min_app_version: &str, app_version: &str) -> Result<(), ImportError> {
    let required = semver::Version::parse(min_app_version).map_err(|err| {
        ImportError::BadManifest(format!(
            "invalid min_app_version {min_app_version:?}: {err}"
        ))
    })?;
    let current = semver::Version::parse(app_version).map_err(|err| {
        ImportError::BadManifest(format!("invalid app_version {app_version:?}: {err}"))
    })?;

    let required_core = (required.major, required.minor, required.patch);
    let current_core = (current.major, current.minor, current.patch);
    if required_core > current_core {
        return Err(ImportError::AppTooOld {
            required: min_app_version.to_owned(),
            current: app_version.to_owned(),
        });
    }
    Ok(())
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
pub fn check_upgrade(
    installed: Option<&InstalledCourse>,
    incoming: &Manifest,
) -> Result<UpgradeKind, ImportError> {
    let Some(installed) = installed else {
        return Ok(UpgradeKind::Install);
    };
    if installed.status == CourseStatus::Removed {
        return Ok(UpgradeKind::Install);
    }
    if installed.manifest.content_hash == incoming.content_hash {
        return Ok(UpgradeKind::Unchanged);
    }

    let installed_version = semver::Version::parse(&installed.manifest.version).map_err(|err| {
        ImportError::BadManifest(format!(
            "invalid installed version {:?}: {err}",
            installed.manifest.version
        ))
    })?;
    let incoming_version = semver::Version::parse(&incoming.version).map_err(|err| {
        ImportError::BadManifest(format!(
            "invalid package version {:?}: {err}",
            incoming.version
        ))
    })?;
    if incoming_version < installed_version {
        return Err(ImportError::Downgrade {
            installed: installed.manifest.version.clone(),
            incoming: incoming.version.clone(),
        });
    }
    Ok(UpgradeKind::Update)
}
