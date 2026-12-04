//! Репозиторий курсов (таблицы `courses`, `lessons`, `content_items`, `item_aliases`; прогресс
//! `vocab`/`cards` при обновлении и удалении). Правила — `docs/03_DATA_MODEL.md`, ADR-18,
//! ADR-31 п. 8–9.

use std::collections::BTreeMap;

use mpt_core::clock::Clock;
use mpt_core::model::{CompiledLexicon, InstalledCourse, LessonProgressStatus, Manifest};
use rusqlite::Connection;

use crate::error::StorageError;

/// Что записать при установке или обновлении. Данные уже проверены импортёром.
#[derive(Debug, Clone, Copy)]
pub struct CourseInstall<'a> {
    /// Манифест новой версии.
    pub manifest: &'a Manifest,
    /// Словарь новой версии.
    pub lexicon: &'a CompiledLexicon,
    /// Абсолютный путь каталога версии (`ActivatedInstall::path`, строкой).
    pub install_path: &'a str,
}

/// Итог [`Courses::install`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallReport {
    /// Строка курса до транзакции (`None` — курса не было).
    pub previous: Option<InstalledCourse>,
    /// Строка курса после транзакции.
    pub course: InstalledCourse,
    /// Элементы, ставшие `retired` в этой транзакции (были `active`).
    pub retired_items: u32,
    /// Уроки, ставшие `retired` в этой транзакции (были `active`).
    pub retired_lessons: u32,
    /// Псевдонимы, по которым перенесён прогресс (`vocab`/`cards` перепривязаны).
    pub aliased_items: u32,
}

/// Операции над курсами. Получается через `Db::courses()`.
#[derive(Debug, Clone, Copy)]
pub struct Courses<'c> {
    conn: &'c Connection,
}

impl<'c> Courses<'c> {
    pub(crate) const fn new(conn: &'c Connection) -> Self {
        Self { conn }
    }

    /// Установленные курсы (`status = 'installed'`), по `installed_at`, затем `id`.
    ///
    /// # Errors
    ///
    /// `Sqlite`; `Corrupt` — `manifest_json` не разбирается строго или неизвестный `status`.
    #[allow(clippy::todo)] // реализация — T-201.4
    pub fn list(&self) -> Result<Vec<InstalledCourse>, StorageError> {
        let _ = self.conn;
        todo!("T-201.4")
    }

    /// Курс в любом статусе; нет строки — `Ok(None)`.
    ///
    /// # Errors
    ///
    /// `Sqlite`, `Corrupt`.
    #[allow(clippy::todo)] // реализация — T-201.4
    pub fn get(&self, id: &str) -> Result<Option<InstalledCourse>, StorageError> {
        let _ = id;
        todo!("T-201.4")
    }

    /// Устанавливает, обновляет или восстанавливает курс одной транзакцией (ADR-31 п. 8).
    /// При любой ошибке БД не меняется.
    ///
    /// # Errors
    ///
    /// `Sqlite`; `Corrupt` при битой существующей строке.
    #[allow(clippy::todo)] // реализация — T-201.4
    pub fn install(
        &self,
        install: &CourseInstall<'_>,
        clock: &dyn Clock,
    ) -> Result<InstallReport, StorageError> {
        let _ = (install, clock);
        todo!("T-201.4")
    }

    /// Удаление курса без потери прогресса (ADR-31 п. 9): `status = 'removed'`, элементы и
    /// уроки `retired`, карточки элементов курса `suspended = 1`. Возвращает строку до
    /// удаления (вызывающий удаляет `install_path`).
    ///
    /// # Errors
    ///
    /// `NotFound { entity: "course" }` — нет строки или курс уже `removed`; `Sqlite`.
    #[allow(clippy::todo)] // реализация — T-201.4
    pub fn remove(&self, id: &str, clock: &dyn Clock) -> Result<InstalledCourse, StorageError> {
        let _ = (id, clock);
        todo!("T-201.4")
    }

    /// Статусы уроков курса у профиля: только уроки со строкой в `lesson_progress`
    /// (отсутствующий ключ = `LessonProgressStatus::New`). Профиль не проверяется.
    ///
    /// # Errors
    ///
    /// `Sqlite`; `Corrupt` — неизвестный `status`.
    #[allow(clippy::todo)] // реализация — T-201.4
    pub fn lesson_statuses(
        &self,
        profile_id: &str,
        course_id: &str,
    ) -> Result<BTreeMap<String, LessonProgressStatus>, StorageError> {
        let _ = (profile_id, course_id);
        todo!("T-201.4")
    }
}
