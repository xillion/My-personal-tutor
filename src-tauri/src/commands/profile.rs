//! Команды домена `profile` (T-006): DTO и команды профилей.
//!
//! Контракт — `docs/01_ARCHITECTURE.md` §4, «Профили и настройки». Модели `mpt-core` не
//! экспортируются в TS напрямую (в `mpt-core` нет `specta`): здесь их зеркала `*Dto`.

use mpt_core::model::profile::{NewProfile, Profile, ProfilePatch, UiLevel};
use serde::{Deserialize, Serialize};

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

#[cfg(test)]
mod tests {
    use super::*;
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
}
