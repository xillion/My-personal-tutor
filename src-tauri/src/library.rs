//! Библиотека курсов: склейка `mpt-importer` (файлы) и `mpt-storage` (БД) — ADR-31 п. 2, 7.
//!
//! Функции синхронные и блокирующие: команды вызывают их в `spawn_blocking` под замком
//! библиотеки (один импорт или удаление за раз). Замок БД берётся только на чтение строки
//! курса и на транзакцию установки, не на распаковку. IPC-обёртки — [`crate::commands::library`].

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use mpt_core::clock::Clock;
use mpt_core::model::{InstalledCourse, LessonProgressStatus};
use mpt_importer::{CourseLayout, ImportProgress, Limits, SweepReport};
use mpt_storage::Db;

use crate::error::AppError;

/// Итог импорта.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportOutcome {
    /// Курса не было или он был удалён (прогресс восстановлен).
    Installed,
    /// Новая версия или пересборка той же версии.
    Updated,
    /// Тот же `content_hash` уже установлен: ничего не изменилось.
    Unchanged,
}

/// Результат [`import`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportReport {
    /// Курс после импорта.
    pub course: InstalledCourse,
    /// Что произошло.
    pub outcome: ImportOutcome,
    /// Элементы, ставшие `retired`.
    pub retired_items: u32,
    /// Уроки, ставшие `retired`.
    pub retired_lessons: u32,
}

/// Курс для экрана библиотеки: строка БД и статусы уроков профиля.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryEntry {
    /// Установленный курс.
    pub course: InstalledCourse,
    /// Статусы уроков (нет ключа — `New`).
    pub lesson_statuses: BTreeMap<String, LessonProgressStatus>,
}

/// Импорт пакета `src` (ADR-31 п. 2): `stage_package` → `check_upgrade` → `activate` →
/// `Courses::install` → `commit` (ошибка БД → `rollback`). Прогресс: этапы импортёра, затем
/// `Installing`.
///
/// # Errors
///
/// `import.*` из [`mpt_importer::ImportError`], `db.*`.
#[allow(clippy::todo)] // реализация — T-201.5
pub fn import(
    db: &Mutex<Db>,
    clock: &dyn Clock,
    layout: &CourseLayout,
    limits: &Limits,
    app_version: &str,
    src: &Path,
    progress: &mut dyn FnMut(ImportProgress),
) -> Result<ImportReport, AppError> {
    let _ = (db, clock, layout, limits, app_version, src, progress);
    todo!("T-201.5")
}

/// Установленные курсы со статусами уроков профиля `profile_id`.
///
/// # Errors
///
/// `db.*`.
#[allow(clippy::todo)] // реализация — T-201.5
pub fn list(db: &Db, profile_id: &str) -> Result<Vec<LibraryEntry>, AppError> {
    let _ = (db, profile_id);
    todo!("T-201.5")
}

/// Удаление курса с сохранением прогресса: `Courses::remove`, затем `remove_install_dir`
/// (ошибка удаления файлов — в лог, не в результат; остаток уберёт [`sweep`]).
///
/// # Errors
///
/// `db.not_found` (`entity: "course"`), `db.*`.
#[allow(clippy::todo)] // реализация — T-201.5
pub fn remove(
    db: &Mutex<Db>,
    clock: &dyn Clock,
    layout: &CourseLayout,
    course_id: &str,
) -> Result<(), AppError> {
    let _ = (db, clock, layout, course_id);
    todo!("T-201.5")
}

/// Уборка при запуске: `mpt_importer::sweep` с `install_path` установленных курсов.
///
/// # Errors
///
/// `db.*` (тогда уборка не выполняется).
#[allow(clippy::todo)] // реализация — T-201.5
pub fn sweep(db: &Db, layout: &CourseLayout) -> Result<SweepReport, AppError> {
    let _ = (db, layout);
    todo!("T-201.5")
}
