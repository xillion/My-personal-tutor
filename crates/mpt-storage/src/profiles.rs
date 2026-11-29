//! Репозиторий профилей (таблица `profiles`).

use mpt_core::clock::Clock;
use mpt_core::model::profile::{NewProfile, Profile, ProfilePatch};
use rusqlite::Connection;

use crate::error::StorageError;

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
    #[allow(clippy::todo)] // Контракт T-003: тело пишет исполнитель.
    pub fn list(&self) -> Result<Vec<Profile>, StorageError> {
        let _ = self.conn;
        todo!("T-003")
    }

    /// Профиль по id, в том числе архивный. Нет такого id → `NotFound { entity: "profile" }`.
    #[allow(clippy::todo)] // Контракт T-003: тело пишет исполнитель.
    pub fn get(&self, id: &str) -> Result<Profile, StorageError> {
        let _ = (self.conn, id);
        todo!("T-003")
    }

    /// Создаёт профиль: id — UUID v7 от `clock.now_ms()` (отрицательное время → 0),
    /// `created_at = clock.now_ms()`, `archived_at = NULL`. Возвращает сохранённую запись.
    /// Ошибки: `InvalidName`, `InvalidAvatar`. Дубликаты имён разрешены.
    #[allow(clippy::todo)] // Контракт T-003: тело пишет исполнитель.
    pub fn create(&self, new: &NewProfile, clock: &dyn Clock) -> Result<Profile, StorageError> {
        let _ = (self.conn, new, clock, uuid::Uuid::new_v7);
        todo!("T-003")
    }

    /// Применяет патч к активному профилю и возвращает обновлённую запись.
    /// Нет id или профиль архивный → `NotFound`. Валидация полей — как в `create`, до записи;
    /// при ошибке ничего не меняется. Пустой патч — `get` с той же проверкой.
    #[allow(clippy::todo)] // Контракт T-003: тело пишет исполнитель.
    pub fn update(&self, id: &str, patch: &ProfilePatch) -> Result<Profile, StorageError> {
        let _ = (self.conn, id, patch);
        todo!("T-003")
    }

    /// Архивирует профиль: `archived_at = clock.now_ms()`. Повторный вызов для архивного
    /// профиля — успех без изменений (первое `archived_at` сохраняется). Нет id → `NotFound`.
    /// Данные профиля (прогресс, настройки) не удаляются.
    #[allow(clippy::todo)] // Контракт T-003: тело пишет исполнитель.
    pub fn archive(&self, id: &str, clock: &dyn Clock) -> Result<(), StorageError> {
        let _ = (self.conn, id, clock);
        todo!("T-003")
    }
}
