//! `mptc schema --out <dir>`: JSON Schema формата курса из `mpt-core::model` (ADR-23).
//!
//! Вывод детерминирован: фиксированный набор файлов, отступ 2 пробела, `\n` в конце, LF.
//! Лишние `*.schema.json` в каталоге удаляются, чтобы переименование схемы не оставляло
//! устаревший файл (`just gen-check` его бы не заметил).

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;

use mpt_core::model::schema::course_format_schemas;

/// Суффикс файлов, которыми владеет `mptc schema`.
const SUFFIX: &str = ".schema.json";

/// Ошибка записи схем.
#[derive(Debug)]
pub enum SchemaError {
    /// Сбой файловой системы.
    Io {
        /// Что делали.
        action: &'static str,
        /// Путь.
        path: String,
        /// Причина.
        source: io::Error,
    },
    /// Схема не сериализуется (не должно случаться: это JSON-значение).
    Json(serde_json::Error),
}

impl std::fmt::Display for SchemaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io {
                action,
                path,
                source,
            } => write!(f, "cannot {action} {path}: {source}"),
            Self::Json(err) => write!(f, "cannot serialize schema: {err}"),
        }
    }
}

impl std::error::Error for SchemaError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Json(err) => Some(err),
        }
    }
}

fn io_err(action: &'static str, path: &Path) -> impl FnOnce(io::Error) -> SchemaError {
    let path = path.display().to_string();
    move |source| SchemaError::Io {
        action,
        path,
        source,
    }
}

/// Пишет все схемы в `out` (создаёт каталог) и удаляет чужие `*.schema.json`.
/// Возвращает число записанных файлов.
pub fn write_schemas(out: &Path) -> Result<usize, SchemaError> {
    fs::create_dir_all(out).map_err(io_err("create directory", out))?;
    let schemas = course_format_schemas();
    let mut expected = BTreeSet::new();
    for named in &schemas {
        let path = out.join(named.file_name);
        let mut text = serde_json::to_string_pretty(&named.schema).map_err(SchemaError::Json)?;
        text.push('\n');
        // Не трогаем файл без изменений: mtime не меняется, лишних пересборок нет.
        if fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
            fs::write(&path, text).map_err(io_err("write", &path))?;
        }
        expected.insert(named.file_name);
    }
    for entry in fs::read_dir(out).map_err(io_err("read directory", out))? {
        let entry = entry.map_err(io_err("read directory", out))?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if name.ends_with(SUFFIX) && !expected.contains(name) {
            let path = entry.path();
            fs::remove_file(&path).map_err(io_err("remove stale", &path))?;
        }
    }
    Ok(schemas.len())
}
