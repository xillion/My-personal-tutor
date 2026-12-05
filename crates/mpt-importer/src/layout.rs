//! Раскладка курсов на диске и атомарная установка (ADR-18, ADR-31 п. 1–2).
//!
//! ```text
//! <data>/courses/<course_id>/<version>-<hash12>/   установленная версия (asset scope)
//! <data>/import-staging/<unique>/                  распаковка до проверки (вне asset scope)
//! ```

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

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
    pub fn install_dir(&self, course_id: &str, version: &str, content_hash: &str) -> PathBuf {
        let hex = content_hash.strip_prefix("sha256:").unwrap_or(content_hash);
        let hash12: String = hex.chars().take(12).collect();
        self.courses_dir
            .join(course_id)
            .join(format!("{version}-{hash12}"))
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
    pub fn commit(self, layout: &CourseLayout, previous: Option<&Path>) {
        let Some(previous) = previous else {
            return;
        };
        if previous == self.path {
            return;
        }
        if !is_in_courses_dir(layout.courses_dir(), previous) {
            tracing::warn!(
                path = %previous.display(),
                courses_dir = %layout.courses_dir().display(),
                "refusing to remove install dir outside courses dir"
            );
            return;
        }
        match fs::remove_dir_all(previous) {
            Ok(()) => {
                if let Some(course_dir) = previous.parent() {
                    remove_empty_course_dir(course_dir, layout.courses_dir(), Some(&self.path));
                }
            }
            Err(err) => {
                tracing::warn!(
                    path = %previous.display(),
                    error = %err,
                    "failed to remove previous install dir"
                );
            }
        }
    }

    /// БД не обновилась: удаляет новый каталог версии.
    ///
    /// # Errors
    ///
    /// `Io { context: "remove_dir" }`.
    pub fn rollback(self) -> Result<(), ImportError> {
        match fs::remove_dir_all(&self.path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(source) => Err(ImportError::Io {
                context: "remove_dir",
                source,
            }),
        }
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
    pub fn activate(mut self, layout: &CourseLayout) -> Result<ActivatedInstall, ImportError> {
        let target = layout.install_dir(
            &self.manifest.id,
            &self.manifest.version,
            &self.manifest.content_hash,
        );
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|source| ImportError::Io {
                context: "rename_install",
                source,
            })?;
        }
        if target.exists() {
            fs::remove_dir_all(&target).map_err(|source| ImportError::Io {
                context: "remove_dir",
                source,
            })?;
        }

        let staging_dir = std::mem::take(&mut self.staging_dir);
        match fs::rename(&staging_dir, &target) {
            Ok(()) => Ok(ActivatedInstall { path: target }),
            Err(source) => {
                // Вернуть путь, чтобы `Drop` удалил staging-каталог.
                self.staging_dir = staging_dir;
                Err(ImportError::Io {
                    context: "rename_install",
                    source,
                })
            }
        }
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
pub fn sweep(layout: &CourseLayout, keep: &[PathBuf]) -> SweepReport {
    let mut report = SweepReport::default();

    for path in read_dir_paths(layout.staging_dir()) {
        remove_path(&path, &mut report);
    }

    for course_dir in read_dir_paths(layout.courses_dir()) {
        let Some(name) = course_dir.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !mpt_core::validate::is_course_id(name) {
            continue;
        }
        let Ok(metadata) = fs::symlink_metadata(&course_dir) else {
            continue;
        };
        if metadata.file_type().is_symlink() {
            // Симлинк не разыменовываем: удаляем сам симлинк, а не его цель.
            remove_path(&course_dir, &mut report);
            continue;
        }
        if !metadata.is_dir() {
            continue;
        }

        for path in read_dir_paths(&course_dir) {
            if keep.iter().any(|kept| kept == &path) {
                continue;
            }
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                continue;
            };
            if metadata.is_dir() || metadata.file_type().is_symlink() {
                remove_path(&path, &mut report);
            }
        }

        if is_empty_dir(&course_dir) {
            remove_path(&course_dir, &mut report);
        }
    }

    report.removed.sort();
    report.failed.sort();
    report
}

/// Удаляет каталог версии удалённого курса. Путь вне `layout.courses_dir()` не трогается
/// (`Ok`, предупреждение в лог); отсутствующий каталог — `Ok`.
///
/// # Errors
///
/// `Io { context: "remove_dir" }`.
pub fn remove_install_dir(layout: &CourseLayout, path: &Path) -> Result<(), ImportError> {
    if !is_in_courses_dir(layout.courses_dir(), path) {
        tracing::warn!(
            path = %path.display(),
            courses_dir = %layout.courses_dir().display(),
            "refusing to remove install dir outside courses dir"
        );
        return Ok(());
    }
    match fs::remove_dir_all(path) {
        Ok(()) => {
            if let Some(course_dir) = path.parent() {
                remove_empty_course_dir(course_dir, layout.courses_dir(), None);
            }
            Ok(())
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(ImportError::Io {
            context: "remove_dir",
            source,
        }),
    }
}

/// Путь лежит внутри `courses_dir` по компонентам (`Path::starts_with`, без `canonicalize`);
/// сам `courses_dir` и путь с компонентом `..` считаются чужими.
fn is_in_courses_dir(courses_dir: &Path, path: &Path) -> bool {
    path != courses_dir
        && path.starts_with(courses_dir)
        && !path
            .components()
            .any(|component| matches!(component, Component::ParentDir))
}

/// Удаляет `course_dir`, если он пуст и не является каталогом нового пути.
fn remove_empty_course_dir(course_dir: &Path, courses_dir: &Path, new_path: Option<&Path>) {
    if course_dir == courses_dir {
        return;
    }
    if new_path.is_some_and(|path| path.parent() == Some(course_dir)) {
        return;
    }
    if !is_empty_dir(course_dir) {
        return;
    }
    if let Err(err) = fs::remove_dir_all(course_dir) {
        tracing::warn!(
            path = %course_dir.display(),
            error = %err,
            "failed to remove empty course dir"
        );
    }
}

fn is_empty_dir(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_none())
}

fn read_dir_paths(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .collect()
}

/// Удаляет запись, не разыменовывая симлинки, и учитывает результат в отчёте.
fn remove_path(path: &Path, report: &mut SweepReport) {
    match remove_path_result(path) {
        Ok(()) => report.removed.push(path.to_path_buf()),
        Err(err) => {
            tracing::warn!(path = %path.display(), error = %err, "failed to remove path");
            report.failed.push(path.to_path_buf());
        }
    }
}

fn remove_path_result(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => fs::remove_file(path),
        Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}
