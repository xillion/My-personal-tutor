//! Шаг 7: распаковка с подсчётом фактических байтов, SHA-256 и контролем лимитов.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use mpt_core::model::Manifest;
use sha2::{Digest, Sha256};
use zip::ZipArchive;

use super::scan::Scanned;
use crate::{CourseLayout, ImportError, ImportPhase, ImportProgress, LimitKind, Limits};

/// Буфер копирования записи.
const CHUNK: usize = 64 * 1024;

/// Уникальный каталог распаковки; при ошибке после создания удаляется.
#[derive(Debug)]
pub(crate) struct StagingGuard {
    path: Option<PathBuf>,
}

impl StagingGuard {
    fn new(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }

    /// Оставляет каталог на диске (успешный импорт).
    pub(crate) fn disarm(&mut self) {
        self.path = None;
    }
}

impl Drop for StagingGuard {
    fn drop(&mut self) {
        if let Some(path) = self.path.take()
            && let Err(err) = fs::remove_dir_all(&path)
        {
            tracing::debug!(path = %path.display(), error = %err, "failed to remove staging dir");
        }
    }
}

/// Результат шага 7.
#[derive(Debug)]
pub(crate) struct Extracted {
    /// Подкаталог с распакованными файлами.
    pub(crate) staging_dir: PathBuf,
    /// Фактически записанные байты (без манифеста).
    pub(crate) unpacked_bytes: u64,
    /// JSON-файлы пакета (без манифеста) для строгого разбора.
    pub(crate) json: BTreeMap<String, Vec<u8>>,
    /// Удаляет каталог при ошибке на шаге 8.
    pub(crate) guard: StagingGuard,
}

/// Распаковывает записи `manifest.files` в новый каталог внутри `layout.staging_dir()`.
pub(crate) fn extract<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    manifest: &Manifest,
    scanned: &Scanned,
    layout: &CourseLayout,
    limits: &Limits,
    progress: &mut dyn FnMut(ImportProgress),
) -> Result<Extracted, ImportError> {
    let staging_dir = create_unique_dir(layout)?;
    let guard = StagingGuard::new(staging_dir.clone());

    let total = manifest
        .files
        .keys()
        .filter_map(|path| scanned.entries.get(path))
        .fold(0_u64, |sum, entry| sum.saturating_add(entry.size));
    let mut unpacked_bytes = 0_u64;
    let mut json = BTreeMap::new();
    let mut last_progress = None;

    for path in manifest.files.keys() {
        let entry = scanned
            .entries
            .get(path)
            .ok_or_else(|| ImportError::Integrity {
                path: path.clone(),
                issue: crate::IntegrityIssue::MissingFile,
            })?;
        let has_json = path.ends_with(".json");
        let entry_limit = if has_json {
            limits.max_json_bytes
        } else {
            limits.max_entry_bytes
        };

        if let Some(parent) = Path::new(path)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
        {
            fs::create_dir_all(staging_dir.join(parent)).map_err(|source| ImportError::Io {
                context: "write_entry",
                source,
            })?;
        }
        let target = staging_dir.join(path);
        let mut output = File::create_new(&target).map_err(|source| ImportError::Io {
            context: "write_entry",
            source,
        })?;

        let mut file = archive
            .by_index(entry.index)
            .map_err(|err| ImportError::NotAPackage(err.to_string()))?;
        let mut hasher = Sha256::new();
        let mut buffer = [0_u8; CHUNK];
        let mut json_bytes = has_json.then(Vec::new);
        let mut bytes_read = 0_u64;

        loop {
            let read = file
                .read(&mut buffer)
                .map_err(|err| ImportError::NotAPackage(err.to_string()))?;
            if read == 0 {
                break;
            }
            bytes_read = bytes_read.saturating_add(read as u64);
            hasher.update(&buffer[..read]);

            if bytes_read > entry_limit {
                return Err(ImportError::LimitExceeded {
                    limit: if has_json {
                        LimitKind::JsonSize
                    } else {
                        LimitKind::EntrySize
                    },
                    actual: bytes_read,
                    max: entry_limit,
                });
            }
            if unpacked_bytes.saturating_add(bytes_read) > limits.max_total_bytes {
                return Err(ImportError::LimitExceeded {
                    limit: LimitKind::TotalSize,
                    actual: unpacked_bytes.saturating_add(bytes_read),
                    max: limits.max_total_bytes,
                });
            }
            let compressed = entry.compressed_size.max(1);
            if bytes_read > limits.ratio_threshold_bytes
                && bytes_read > limits.max_ratio.saturating_mul(compressed)
            {
                return Err(ImportError::LimitExceeded {
                    limit: LimitKind::CompressionRatio,
                    actual: bytes_read / compressed,
                    max: limits.max_ratio,
                });
            }

            output
                .write_all(&buffer[..read])
                .map_err(|source| ImportError::Io {
                    context: "write_entry",
                    source,
                })?;
            if let Some(bytes) = json_bytes.as_mut() {
                bytes.extend_from_slice(&buffer[..read]);
            }
        }
        drop(file);

        let actual_hash = format!("sha256:{}", hex_lower(&hasher.finalize()));
        let expected = manifest
            .files
            .get(path)
            .ok_or_else(|| ImportError::Integrity {
                path: path.clone(),
                issue: crate::IntegrityIssue::MissingFile,
            })?;
        if &actual_hash != expected {
            return Err(ImportError::Integrity {
                path: path.clone(),
                issue: crate::IntegrityIssue::HashMismatch,
            });
        }

        if let Some(bytes) = json_bytes {
            json.insert(path.clone(), bytes);
        }
        unpacked_bytes = unpacked_bytes.saturating_add(bytes_read);
        let shown = unpacked_bytes.min(total);
        last_progress = Some(shown);
        progress(ImportProgress {
            phase: ImportPhase::Extracting,
            done: shown,
            total,
        });
    }

    if last_progress != Some(total) {
        progress(ImportProgress {
            phase: ImportPhase::Extracting,
            done: total,
            total,
        });
    }

    Ok(Extracted {
        staging_dir,
        unpacked_bytes,
        json,
        guard,
    })
}

fn hex_lower(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    out
}

/// Создаёт `staging_dir()`, затем уникальный подкаталог (`<pid>-<nanos>-<counter>`).
fn create_unique_dir(layout: &CourseLayout) -> Result<PathBuf, ImportError> {
    fs::create_dir_all(layout.staging_dir()).map_err(|source| ImportError::Io {
        context: "create_staging",
        source,
    })?;

    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let mut last_error = None;
    for _ in 0..16 {
        let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
        let name = format!("{}-{nanos}-{counter}", std::process::id());
        let path = layout.staging_dir().join(name);
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => last_error = Some(err),
            Err(source) => {
                return Err(ImportError::Io {
                    context: "create_staging",
                    source,
                });
            }
        }
    }

    Err(ImportError::Io {
        context: "create_staging",
        source: last_error.unwrap_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "could not create unique staging directory",
            )
        }),
    })
}
