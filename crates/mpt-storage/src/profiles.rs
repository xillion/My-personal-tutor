//! Репозиторий профилей (таблица `profiles`).

use mpt_core::clock::Clock;
use mpt_core::model::profile::{
    NewProfile, Profile, ProfilePatch, UiLevel, is_valid_avatar_id, normalize_display_name,
};
use rusqlite::{Connection, Row, params};
use uuid::{NoContext, Timestamp, Uuid};

use crate::error::StorageError;

const PROFILE_COLUMNS: &str = "id, display_name, avatar, ui_level, created_at, archived_at";

/// Операции над профилями. Получается через `Db::profiles()`.
///
/// Имя нормализуется `normalize_display_name`, аватар проверяется `is_valid_avatar_id`
/// (оба — `mpt_core::model::profile`) при `create` и `update`.
#[derive(Debug, Clone, Copy)]
pub struct Profiles<'c> {
    conn: &'c Connection,
}

impl<'c> Profiles<'c> {
    pub(crate) const fn new(conn: &'c Connection) -> Self {
        Self { conn }
    }

    /// Активные профили (`archived_at IS NULL`), по `created_at`, затем по `id`, по возрастанию.
    pub fn list(&self) -> Result<Vec<Profile>, StorageError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {PROFILE_COLUMNS} FROM profiles \
             WHERE archived_at IS NULL ORDER BY created_at, id"
        ))?;
        let mut rows = stmt.query([])?;
        let mut profiles = Vec::new();
        while let Some(row) = rows.next()? {
            profiles.push(row_to_profile(row)?);
        }
        Ok(profiles)
    }

    /// Профиль по id, в том числе архивный. Нет такого id → `NotFound { entity: "profile" }`.
    pub fn get(&self, id: &str) -> Result<Profile, StorageError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {PROFILE_COLUMNS} FROM profiles WHERE id = ?1"
        ))?;
        let mut rows = stmt.query([id])?;
        match rows.next()? {
            Some(row) => row_to_profile(row),
            None => Err(not_found(id)),
        }
    }

    /// Создаёт профиль: id — UUID v7 от `clock.now_ms()` (отрицательное время → 0),
    /// `created_at = clock.now_ms()`, `archived_at = NULL`. Возвращает сохранённую запись.
    /// Ошибки: `InvalidName`, `InvalidAvatar`. Дубликаты имён разрешены.
    pub fn create(&self, new: &NewProfile, clock: &dyn Clock) -> Result<Profile, StorageError> {
        let display_name = normalize_display_name(&new.display_name)?;
        if !is_valid_avatar_id(&new.avatar) {
            return Err(StorageError::InvalidAvatar {
                avatar: new.avatar.clone(),
            });
        }

        let now_ms = clock.now_ms();
        let id = profile_id(now_ms);

        self.conn.execute(
            "INSERT INTO profiles (id, display_name, avatar, ui_level, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                id.to_string(),
                display_name,
                new.avatar,
                new.ui_level.as_str(),
                now_ms
            ],
        )?;

        Ok(Profile {
            id: id.to_string(),
            display_name,
            avatar: new.avatar.clone(),
            ui_level: new.ui_level,
            created_at_ms: now_ms,
            archived_at_ms: None,
        })
    }

    /// Применяет патч к активному профилю и возвращает обновлённую запись.
    /// Нет id или профиль архивный → `NotFound`. Валидация полей — как в `create`, до записи;
    /// при ошибке ничего не меняется. Пустой патч — `get` с той же проверкой.
    pub fn update(&self, id: &str, patch: &ProfilePatch) -> Result<Profile, StorageError> {
        // Сначала валидация присутствующих полей — до любого обращения к БД.
        let display_name = match &patch.display_name {
            Some(raw) => Some(normalize_display_name(raw)?),
            None => None,
        };
        let avatar = match &patch.avatar {
            Some(avatar) => {
                if !is_valid_avatar_id(avatar) {
                    return Err(StorageError::InvalidAvatar {
                        avatar: avatar.clone(),
                    });
                }
                Some(avatar.clone())
            }
            None => None,
        };

        let current = self.get_active(id)?;
        if display_name.is_none() && avatar.is_none() && patch.ui_level.is_none() {
            return Ok(current);
        }

        let display_name = display_name.unwrap_or(current.display_name);
        let avatar = avatar.unwrap_or(current.avatar);
        let ui_level = patch.ui_level.unwrap_or(current.ui_level);

        let changed = self.conn.execute(
            "UPDATE profiles SET display_name = ?1, avatar = ?2, ui_level = ?3 \
             WHERE id = ?4 AND archived_at IS NULL",
            params![display_name, avatar, ui_level.as_str(), id],
        )?;
        if changed == 0 {
            return Err(not_found(id));
        }

        self.get(id)
    }

    /// Архивирует профиль: `archived_at = clock.now_ms()`. Повторный вызов для архивного
    /// профиля — успех без изменений (первое `archived_at` сохраняется). Нет id → `NotFound`.
    /// Данные профиля (прогресс, настройки) не удаляются.
    pub fn archive(&self, id: &str, clock: &dyn Clock) -> Result<(), StorageError> {
        let now_ms = clock.now_ms();
        let changed = self.conn.execute(
            "UPDATE profiles SET archived_at = ?1 WHERE id = ?2 AND archived_at IS NULL",
            params![now_ms, id],
        )?;
        if changed > 0 {
            return Ok(());
        }

        let exists: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM profiles WHERE id = ?1)",
            [id],
            |row| row.get(0),
        )?;
        if exists {
            // Уже архивный: первое `archived_at` не перезаписываем.
            Ok(())
        } else {
            Err(not_found(id))
        }
    }

    /// Активный профиль или `NotFound` (общая проверка для `update`).
    fn get_active(&self, id: &str) -> Result<Profile, StorageError> {
        let profile = self.get(id)?;
        if profile.archived_at_ms.is_some() {
            return Err(not_found(id));
        }
        Ok(profile)
    }
}

fn row_to_profile(row: &Row<'_>) -> Result<Profile, StorageError> {
    let ui_level_raw: String = row.get("ui_level")?;
    let ui_level = UiLevel::parse(&ui_level_raw).ok_or_else(|| StorageError::Corrupt {
        table: "profiles",
        detail: format!("unknown ui_level {ui_level_raw:?}"),
    })?;

    Ok(Profile {
        id: row.get("id")?,
        display_name: row.get("display_name")?,
        avatar: row.get("avatar")?,
        ui_level,
        created_at_ms: row.get("created_at")?,
        archived_at_ms: row.get("archived_at")?,
    })
}

fn not_found(id: &str) -> StorageError {
    StorageError::NotFound {
        entity: "profile",
        id: id.to_owned(),
    }
}

/// UUID v7 с временной меткой из `now_ms` (отрицательное время → 0).
fn profile_id(now_ms: i64) -> Uuid {
    let ms = u64::try_from(now_ms.max(0)).unwrap_or(0);
    let secs = ms / 1000;
    let nanos = u32::try_from((ms % 1000) * 1_000_000).unwrap_or(0);
    Uuid::new_v7(Timestamp::from_unix(NoContext, secs, nanos))
}
