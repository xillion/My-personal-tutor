//! Чтение и проверка `.mpt` в staging-каталог (ADR-18, ADR-31 п. 2, 5).

mod content;
mod extract;
mod manifest_check;
mod scan;

use std::fs::File;
use std::path::{Path, PathBuf};

use mpt_core::model::{CompiledLexicon, Manifest};
use mpt_core::package::content_hash;

use crate::{CourseLayout, ImportError, Limits};

/// Этап импорта для индикатора прогресса.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportPhase {
    /// Центральный каталог и манифест; `done`/`total` — `0`/`0`.
    Checking,
    /// Распаковка с хэшированием; `done`/`total` — байты (сумма `files` по заголовкам).
    Extracting,
    /// Строгий разбор JSON содержимого; `done`/`total` — число JSON-файлов.
    Verifying,
    /// Перенос в каталог курсов и запись в БД (шлёт `src-tauri`); `0`/`0`.
    Installing,
}

/// Событие прогресса. `done ≤ total`; внутри этапа `done` не убывает.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportProgress {
    /// Этап.
    pub phase: ImportPhase,
    /// Сделано.
    pub done: u64,
    /// Всего.
    pub total: u64,
}

/// Проверенный пакет, распакованный в staging-каталог.
///
/// `Drop` удаляет staging-каталог, если пакет не был активирован (ошибки удаления — в лог).
#[derive(Debug)]
pub struct StagedPackage {
    pub(crate) manifest: Manifest,
    pub(crate) lexicon: CompiledLexicon,
    pub(crate) staging_dir: PathBuf,
    pub(crate) unpacked_bytes: u64,
}

impl StagedPackage {
    /// Манифест (прошёл строгий разбор и все проверки).
    #[must_use]
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// Словарь курса (строгий разбор, ссылочные проверки ADR-31 п. 5).
    #[must_use]
    pub fn lexicon(&self) -> &CompiledLexicon {
        &self.lexicon
    }

    /// Каталог с распакованными файлами.
    #[must_use]
    pub fn staging_dir(&self) -> &Path {
        &self.staging_dir
    }

    /// Сумма распакованных байтов.
    #[must_use]
    pub fn unpacked_bytes(&self) -> u64 {
        self.unpacked_bytes
    }
}

impl Drop for StagedPackage {
    fn drop(&mut self) {
        // `activate` забирает путь через `mem::take`: пустой путь — пакет уже перенесён.
        if self.staging_dir.as_os_str().is_empty() {
            return;
        }
        let path = std::mem::take(&mut self.staging_dir);
        if let Err(err) = std::fs::remove_dir_all(&path) {
            tracing::warn!(
                path = %path.display(),
                error = %err,
                "failed to remove staging dir"
            );
        }
    }
}

/// Читает `.mpt` по пути `src`, проверяет его и распаковывает в новый каталог внутри
/// `layout.staging_dir()`.
///
/// Порядок проверок (первая сработавшая — результат): размер файла → zip → число записей →
/// перекрытия → каждая запись центрального каталога (тип, шифрование, метод, имя, белый
/// список, дубликаты, заявленные размеры) → `manifest.json`: нестрого `format_version`, затем
/// `min_app_version` против `app_version`, затем строгий разбор и проверки полей → множество
/// записей = ключи `files` → распаковка с подсчётом фактических байтов и SHA-256 → строгий
/// разбор `lexicon.json`, уроков и экзаменов и ссылочные проверки.
///
/// # Errors
///
/// Любой вариант [`ImportError`], кроме `Downgrade`. При ошибке staging-каталог удалён.
pub fn stage_package(
    src: &Path,
    layout: &CourseLayout,
    limits: &Limits,
    app_version: &str,
    progress: &mut dyn FnMut(ImportProgress),
) -> Result<StagedPackage, ImportError> {
    let metadata = std::fs::metadata(src).map_err(|source| ImportError::Io {
        context: "open_package",
        source,
    })?;
    if !metadata.is_file() {
        return Err(ImportError::NotAPackage(
            "source is not a regular file".to_owned(),
        ));
    }
    let archive_len = metadata.len();
    if archive_len > limits.max_archive_bytes {
        return Err(ImportError::LimitExceeded {
            limit: crate::LimitKind::ArchiveSize,
            actual: archive_len,
            max: limits.max_archive_bytes,
        });
    }

    let file = File::open(src).map_err(|source| ImportError::Io {
        context: "open_package",
        source,
    })?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|err| ImportError::NotAPackage(err.to_string()))?;
    if archive.len() as u64 > limits.max_entries {
        return Err(ImportError::LimitExceeded {
            limit: crate::LimitKind::EntryCount,
            actual: archive.len() as u64,
            max: limits.max_entries,
        });
    }
    match archive.has_overlapping_entries() {
        Ok(true) => {
            return Err(ImportError::UnsafeEntry {
                path: String::new(),
                issue: crate::EntryIssue::Overlapping,
            });
        }
        Ok(false) => {}
        Err(err) => return Err(ImportError::NotAPackage(err.to_string())),
    }
    progress(ImportProgress {
        phase: ImportPhase::Checking,
        done: 0,
        total: 0,
    });

    let scanned = scan::scan(&mut archive, limits)?;
    let manifest_entry = scanned
        .manifest()
        .ok_or_else(|| ImportError::BadManifest("missing manifest.json".to_owned()))?;
    let manifest = manifest_check::read(&mut archive, manifest_entry, limits, app_version)?;
    manifest_check::validate(&manifest)?;
    check_integrity(&manifest, &scanned)?;

    let mut extracted =
        extract::extract(&mut archive, &manifest, &scanned, layout, limits, progress)?;
    let lexicon = content::validate(&manifest, &extracted.json, progress)?;

    extracted.guard.disarm();
    let extract::Extracted {
        staging_dir,
        unpacked_bytes,
        ..
    } = extracted;

    tracing::debug!(
        package = %src.display(),
        files = manifest.files.len(),
        bytes = unpacked_bytes,
        "package staged"
    );

    Ok(StagedPackage {
        manifest,
        lexicon,
        staging_dir,
        unpacked_bytes,
    })
}

fn check_integrity(manifest: &Manifest, scanned: &scan::Scanned) -> Result<(), ImportError> {
    for (path, tag) in &manifest.files {
        if !is_sha256_tag(tag) {
            return Err(ImportError::Integrity {
                path: path.clone(),
                issue: crate::IntegrityIssue::BadHashFormat,
            });
        }
    }
    if content_hash(&manifest.files) != manifest.content_hash {
        return Err(ImportError::Integrity {
            path: "manifest.json".to_owned(),
            issue: crate::IntegrityIssue::ContentHashMismatch,
        });
    }
    for path in manifest.files.keys() {
        if !scanned.entries.contains_key(path) {
            return Err(ImportError::Integrity {
                path: path.clone(),
                issue: crate::IntegrityIssue::MissingFile,
            });
        }
    }
    for path in &scanned.order {
        if path != "manifest.json" && !manifest.files.contains_key(path) {
            return Err(ImportError::Integrity {
                path: path.clone(),
                issue: crate::IntegrityIssue::UnlistedFile,
            });
        }
    }
    Ok(())
}

fn is_sha256_tag(value: &str) -> bool {
    let Some(hex) = value.strip_prefix("sha256:") else {
        return false;
    };
    hex.len() == 64
        && hex
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}
