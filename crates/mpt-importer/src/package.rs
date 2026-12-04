//! Чтение и проверка `.mpt` в staging-каталог (ADR-18, ADR-31 п. 2, 5).

use std::path::{Path, PathBuf};

use mpt_core::model::{CompiledLexicon, Manifest};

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
#[allow(clippy::todo)] // реализация — T-201.2
pub fn stage_package(
    src: &Path,
    layout: &CourseLayout,
    limits: &Limits,
    app_version: &str,
    progress: &mut dyn FnMut(ImportProgress),
) -> Result<StagedPackage, ImportError> {
    let _ = (src, layout, limits, app_version, progress);
    todo!("T-201.2")
}
