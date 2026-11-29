//! Команды домена `profile` (T-006): DTO и команды профилей.
//!
//! Контракт — `docs/01_ARCHITECTURE.md` §4, «Профили и настройки». Модели `mpt-core` не
//! экспортируются в TS напрямую (в `mpt-core` нет `specta`): здесь их зеркала `*Dto`.

use mpt_core::clock::Clock;
use mpt_core::model::profile::{NewProfile, Profile, ProfilePatch, UiLevel};
use mpt_storage::Db;
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::state::AppState;

/// Уровень интерфейса (ADR-15). В TS — `"junior" | "middle" | "senior"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum UiLevelDto {
    /// Младший уровень.
    Junior,
    /// Средний уровень (по умолчанию).
    Middle,
    /// Старший уровень.
    Senior,
}

impl From<UiLevel> for UiLevelDto {
    fn from(level: UiLevel) -> Self {
        match level {
            UiLevel::Junior => Self::Junior,
            UiLevel::Middle => Self::Middle,
            UiLevel::Senior => Self::Senior,
        }
    }
}

impl From<UiLevelDto> for UiLevel {
    fn from(level: UiLevelDto) -> Self {
        match level {
            UiLevelDto::Junior => Self::Junior,
            UiLevelDto::Middle => Self::Middle,
            UiLevelDto::Senior => Self::Senior,
        }
    }
}

/// Активный профиль для UI. Архивные профили в IPC не отдаются, поэтому `archivedAtMs` нет.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ProfileDto {
    /// UUID v7 (строка в нижнем регистре).
    pub id: String,
    /// Нормализованное имя.
    pub display_name: String,
    /// Id аватара (`fox`, …).
    pub avatar: String,
    /// Уровень интерфейса.
    pub ui_level: UiLevelDto,
    /// Время создания, unix ms UTC. В TS — `number` (ADR-23).
    #[specta(type = specta_typescript::Number)]
    pub created_at_ms: i64,
}

impl From<Profile> for ProfileDto {
    fn from(p: Profile) -> Self {
        Self {
            id: p.id,
            display_name: p.display_name,
            avatar: p.avatar,
            ui_level: p.ui_level.into(),
            created_at_ms: p.created_at_ms,
        }
    }
}

/// Аргумент `profile_create`. Имя — как ввёл пользователь, нормализует хранилище.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct NewProfileDto {
    /// Имя до `trim`.
    pub display_name: String,
    /// Id аватара; UI передаёт всегда (по умолчанию `fox`).
    pub avatar: String,
    /// Уровень интерфейса.
    pub ui_level: UiLevelDto,
}

impl From<NewProfileDto> for NewProfile {
    fn from(dto: NewProfileDto) -> Self {
        Self {
            display_name: dto.display_name,
            avatar: dto.avatar,
            ui_level: dto.ui_level.into(),
        }
    }
}

/// Аргумент `profile_update`: отсутствующее поле (или `null`) не меняется; `{}` допустим.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ProfilePatchDto {
    /// Новое имя.
    #[serde(default)]
    #[specta(optional)]
    pub display_name: Option<String>,
    /// Новый id аватара.
    #[serde(default)]
    #[specta(optional)]
    pub avatar: Option<String>,
    /// Новый уровень интерфейса.
    #[serde(default)]
    #[specta(optional)]
    pub ui_level: Option<UiLevelDto>,
}

impl From<ProfilePatchDto> for ProfilePatch {
    fn from(dto: ProfilePatchDto) -> Self {
        Self {
            display_name: dto.display_name,
            avatar: dto.avatar,
            ui_level: dto.ui_level.map(Into::into),
        }
    }
}

/// Логика `profile_list`: активные профили по `createdAtMs`, `id`.
pub(crate) fn list(db: &Db, _clock: &dyn Clock) -> Result<Vec<ProfileDto>, AppError> {
    Ok(db.profiles().list()?.into_iter().map(Into::into).collect())
}

/// Логика `profile_create`.
pub(crate) fn create(
    db: &Db,
    clock: &dyn Clock,
    input: NewProfileDto,
) -> Result<ProfileDto, AppError> {
    Ok(db.profiles().create(&input.into(), clock)?.into())
}

/// Логика `profile_update`.
pub(crate) fn update(
    db: &Db,
    _clock: &dyn Clock,
    id: &str,
    patch: ProfilePatchDto,
) -> Result<ProfileDto, AppError> {
    Ok(db.profiles().update(id, &patch.into())?.into())
}

/// Логика `profile_archive`.
pub(crate) fn archive(db: &Db, clock: &dyn Clock, id: &str) -> Result<(), AppError> {
    Ok(db.profiles().archive(id, clock)?)
}

/// Активные профили (архивные не отдаются), по времени создания, затем по `id`.
///
/// # Errors
///
/// `db.*`.
#[tauri::command]
#[specta::specta]
pub async fn profile_list(state: tauri::State<'_, AppState>) -> Result<Vec<ProfileDto>, AppError> {
    state.with_db(list).await
}

/// Создаёт профиль.
///
/// # Errors
///
/// `profile.invalid_name`, `app.invalid_argument` (`avatar`), `db.*`.
#[tauri::command]
#[specta::specta]
pub async fn profile_create(
    state: tauri::State<'_, AppState>,
    input: NewProfileDto,
) -> Result<ProfileDto, AppError> {
    state
        .with_db(move |db, clock| create(db, clock, input))
        .await
}

/// Меняет поля активного профиля; отсутствующие поля патча не меняются.
///
/// # Errors
///
/// Как у `profile_create`, плюс `db.not_found` (нет профиля или он архивный).
#[tauri::command]
#[specta::specta]
pub async fn profile_update(
    state: tauri::State<'_, AppState>,
    id: String,
    patch: ProfilePatchDto,
) -> Result<ProfileDto, AppError> {
    state
        .with_db(move |db, clock| update(db, clock, &id, patch))
        .await
}

/// Архивирует профиль; повторное архивирование — не ошибка.
///
/// # Errors
///
/// `db.not_found`, `db.*`.
#[tauri::command]
#[specta::specta]
pub async fn profile_archive(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<(), AppError> {
    state
        .with_db(move |db, clock| archive(db, clock, &id))
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::AppErrorCode;
    use mpt_core::clock::FixedClock;
    use serde_json::json;

    #[test]
    fn profile_dto_serializes_camel_case_without_archived_at() {
        let dto = ProfileDto::from(Profile {
            id: "p1".into(),
            display_name: "Маша".into(),
            avatar: "fox".into(),
            ui_level: UiLevel::Junior,
            created_at_ms: 1_700_000_000_000,
            archived_at_ms: None,
        });
        assert_eq!(
            serde_json::to_value(dto).unwrap(),
            json!({
                "id": "p1",
                "displayName": "Маша",
                "avatar": "fox",
                "uiLevel": "junior",
                "createdAtMs": 1_700_000_000_000_i64
            })
        );
    }

    #[test]
    fn patch_dto_accepts_missing_and_null_fields() {
        let empty: ProfilePatchDto = serde_json::from_value(json!({})).unwrap();
        assert_eq!(empty, ProfilePatchDto::default());
        let patch: ProfilePatchDto =
            serde_json::from_value(json!({ "displayName": null, "uiLevel": "senior" })).unwrap();
        assert_eq!(
            ProfilePatch::from(patch),
            ProfilePatch {
                display_name: None,
                avatar: None,
                ui_level: Some(UiLevel::Senior),
            }
        );
    }

    #[test]
    fn ui_level_dto_matches_core_serialization() {
        for level in [UiLevel::Junior, UiLevel::Middle, UiLevel::Senior] {
            let dto = UiLevelDto::from(level);
            assert_eq!(serde_json::to_value(dto).unwrap(), json!(level.as_str()));
            assert_eq!(UiLevel::from(dto), level);
        }
    }
    fn new_profile(name: &str) -> NewProfileDto {
        NewProfileDto {
            display_name: name.into(),
            avatar: "fox".into(),
            ui_level: UiLevelDto::Junior,
        }
    }

    fn setup() -> (Db, FixedClock) {
        (
            Db::open_in_memory().unwrap(),
            FixedClock::new(1_700_000_000_000),
        )
    }

    #[test]
    fn create_then_list_returns_dto() {
        let (db, clock) = setup();
        let created = create(&db, &clock, new_profile("  Маша ")).unwrap();
        assert_eq!(created.display_name, "Маша");
        assert_eq!(created.ui_level, UiLevelDto::Junior);
        assert_eq!(created.created_at_ms, 1_700_000_000_000);
        assert_eq!(list(&db, &clock).unwrap(), [created]);
    }

    #[test]
    fn create_rejects_empty_name_with_profile_invalid_name() {
        let (db, clock) = setup();
        let err = create(&db, &clock, new_profile("   ")).unwrap_err();
        assert_eq!(err.code, AppErrorCode::ProfileInvalidName);
        assert_eq!(err.details, Some(json!({ "reason": "empty" })));
    }

    #[test]
    fn update_changes_fields_and_rejects_unknown_id() {
        let (db, clock) = setup();
        let created = create(&db, &clock, new_profile("Маша")).unwrap();
        let patch = ProfilePatchDto {
            ui_level: Some(UiLevelDto::Senior),
            ..ProfilePatchDto::default()
        };
        let updated = update(&db, &clock, &created.id, patch.clone()).unwrap();
        assert_eq!(updated.ui_level, UiLevelDto::Senior);
        assert_eq!(updated.display_name, "Маша");

        let err = update(&db, &clock, "missing", patch).unwrap_err();
        assert_eq!(err.code, AppErrorCode::DbNotFound);
        assert_eq!(
            err.details,
            Some(json!({ "entity": "profile", "id": "missing" }))
        );
    }

    #[test]
    fn archive_hides_profile_and_rejects_unknown_id() {
        let (db, clock) = setup();
        let created = create(&db, &clock, new_profile("Маша")).unwrap();
        archive(&db, &clock, &created.id).unwrap();
        archive(&db, &clock, &created.id).unwrap();
        assert!(list(&db, &clock).unwrap().is_empty());

        let err = archive(&db, &clock, "missing").unwrap_err();
        assert_eq!(err.code, AppErrorCode::DbNotFound);
    }
}
