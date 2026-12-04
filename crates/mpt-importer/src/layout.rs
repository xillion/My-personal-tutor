//! Раскладка курсов на диске и атомарная установка (ADR-18, ADR-31 п. 1–2).
//!
//! ```text
//! <data>/courses/<course_id>/<version>-<hash12>/   установленная версия (asset scope)
//! <data>/import-staging/<unique>/                  распаковка до проверки (вне asset scope)
//! ```

use std::path::{Path, PathBuf};

use crate::{ImportError, StagedPackage};

/// Каталоги импорта внутри каталога данных приложения.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CourseLayout {
    courses_dir: PathBuf,
    staging_dir: PathBuf,
}

impl CourseLayout {
    /// Раскладка для каталога данных `data_dir`: `data_dir/courses`, `data_dir/import-staging`.
    /// Каталоги не создаются.
    #[must_use]
    pub fn new(data_dir: &Path) -> Self {
        Self {
            courses_dir: data_dir.join("courses"),
            staging_dir: data_dir.join("import-staging"),
        }
    }

    /// `<data>/courses`.
    #[must_use]
    pub fn courses_dir(&self) -> &Path {
        &self.courses_dir
    }

    /// `<data>/import-staging`.
    #[must_use]
    pub fn staging_dir(&self) -> &Path {
        &self.staging_dir
    }

    /// Каталог версии: `courses/<course_id>/<version>-<первые 12 hex content_hash>`.
    /// Аргументы уже проверены (`is_course_id`, `is_semver`, `sha256:<hex>`).
    #[must_use]
    #[allow(clippy::todo)] // реализация — T-201.3
    pub fn install_dir(&self, course_id: &str, version: &str, content_hash: &str) -> PathBuf {
        let _ = (course_id, version, content_hash);
        todo!("T-201.3")
    }
}

/// Пакет, перенесённый в каталог курсов, но ещё не записанный в БД.
#[derive(Debug)]
#[must_use = "call commit() after the DB transaction or rollback() on failure"]
pub struct ActivatedInstall {
    pub(crate) path: PathBuf,
}

impl ActivatedInstall {
    /// Абсолютный путь каталога версии (пишется в `courses.install_path`).
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// БД обновлена: удаляет каталог предыдущей версии `previous` (если он другой и лежит в
    /// `layout.courses_dir()`). Ошибка удаления не откатывает установку: пишется в лог,
    /// остаток уберёт [`sweep`].
    #[allow(clippy::todo)] // реализация — T-201.3
    pub fn commit(self, layout: &CourseLayout, previous: Option<&Path>) {
        let _ = (layout, previous);
        todo!("T-201.3")
    }

    /// БД не обновилась: удаляет новый каталог версии.
    ///
    /// # Errors
    ///
    /// `Io { context: "remove_dir" }`.
    #[allow(clippy::todo)] // реализация — T-201.3
    pub fn rollback(self) -> Result<(), ImportError> {
        todo!("T-201.3")
    }
}

impl StagedPackage {
    /// Переносит staging-каталог в [`CourseLayout::install_dir`] одним `rename` (создаёт
    /// `courses/<course_id>/` при необходимости).
    ///
    /// Если целевой каталог уже существует (остаток сбоя — в БД его нет, иначе был бы
    /// `Unchanged`), он сначала удаляется.
    ///
    /// # Errors
    ///
    /// `Io { context: "rename_install" | "remove_dir" }`; staging-каталог при ошибке удалён.
    #[allow(clippy::todo)] // реализация — T-201.3
    pub fn activate(self, layout: &CourseLayout) -> Result<ActivatedInstall, ImportError> {
        let _ = layout;
        todo!("T-201.3")
    }
}

/// Итог [`sweep`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SweepReport {
    /// Удалённые каталоги.
    pub removed: Vec<PathBuf>,
    /// Каталоги, которые не удалось удалить (ошибки — в лог).
    pub failed: Vec<PathBuf>,
}

/// Уборка при запуске: удаляет всё в `staging_dir()` и каждый каталог
/// `courses/<id>/<dir>`, где `<id>` проходит `is_course_id`, а путь не входит в `keep`
/// (`install_path` установленных курсов). Каталоги с другими именами (`courses/_spike`)
/// не трогаются; пустой `courses/<id>/` удаляется. Нет каталогов — пустой отчёт.
#[must_use]
#[allow(clippy::todo)] // реализация — T-201.3
pub fn sweep(layout: &CourseLayout, keep: &[PathBuf]) -> SweepReport {
    let _ = (layout, keep);
    todo!("T-201.3")
}

/// Удаляет каталог версии удалённого курса. Путь вне `layout.courses_dir()` не трогается
/// (`Ok`, предупреждение в лог); отсутствующий каталог — `Ok`.
///
/// # Errors
///
/// `Io { context: "remove_dir" }`.
#[allow(clippy::todo)] // реализация — T-201.3
pub fn remove_install_dir(layout: &CourseLayout, path: &Path) -> Result<(), ImportError> {
    let _ = (layout, path);
    todo!("T-201.3")
}
