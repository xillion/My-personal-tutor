//! Репозиторий настроек (таблица `settings`, ключ `(scope, key)`, значение — JSON в `TEXT`).

use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

use crate::error::StorageError;

/// Максимальная длина ключа настройки, байт.
pub const SETTINGS_KEY_MAX_LEN: usize = 64;

/// Максимальный размер значения (компактный JSON), байт.
pub const SETTINGS_VALUE_MAX_BYTES: usize = 64 * 1024;

/// Область настройки. В колонке `scope`: `"global"` или id профиля как есть (без префикса).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SettingsScope {
    /// Настройки устройства (`"global"`).
    Global,
    /// Настройки профиля: каноничный UUID (нижний регистр, с дефисами).
    /// Строку из IPC превращать в scope только через [`SettingsScope::parse`]; напрямую вариант
    /// собирать лишь из `Profile::id`, который уже каноничен.
    Profile(String),
}

impl SettingsScope {
    /// Разбор строки из IPC: `"global"` → `Global`; каноничный UUID (36 символов, нижний
    /// регистр, с дефисами; `Uuid::parse_str(s)` успешен и `to_string() == s`) → `Profile`;
    /// иначе — `InvalidSettingsScope`. Существование профиля здесь не проверяется.
    pub fn parse(s: &str) -> Result<Self, StorageError> {
        if s == "global" {
            return Ok(Self::Global);
        }
        match Uuid::parse_str(s) {
            Ok(uuid) if uuid.to_string() == s => Ok(Self::Profile(s.to_owned())),
            _ => Err(StorageError::InvalidSettingsScope {
                scope: s.to_owned(),
            }),
        }
    }

    /// Значение колонки `scope`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Global => "global",
            Self::Profile(id) => id,
        }
    }
}

/// Операции над настройками. Получается через `Db::settings()`.
///
/// Правило ключа (иначе `InvalidSettingsKey`): 1–[`SETTINGS_KEY_MAX_LEN`] байт, сегменты
/// `[a-z0-9_]+`, разделённые одной точкой (`session.last_profile_id`); точка в начале, в
/// конце или две подряд запрещены. Ключ проверяется в `get`, `set` и `delete`.
#[derive(Debug, Clone, Copy)]
pub struct Settings<'c> {
    conn: &'c Connection,
}

impl<'c> Settings<'c> {
    pub(crate) const fn new(conn: &'c Connection) -> Self {
        Self { conn }
    }

    /// Значение или `None`, если записи нет. Нечитаемый JSON в БД → `Corrupt`.
    pub fn get(
        &self,
        scope: &SettingsScope,
        key: &str,
    ) -> Result<Option<serde_json::Value>, StorageError> {
        check_key(key)?;
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT value_json FROM settings WHERE scope = ?1 AND key = ?2",
                params![scope.as_str(), key],
                |row| row.get(0),
            )
            .optional()?;

        match raw {
            None => Ok(None),
            Some(raw) => {
                serde_json::from_str(&raw)
                    .map(Some)
                    .map_err(|err| StorageError::Corrupt {
                        table: "settings",
                        detail: err.to_string(),
                    })
            }
        }
    }

    /// Вставляет или заменяет значение (upsert). Хранится `serde_json::to_string(value)`
    /// (компактно); больше [`SETTINGS_VALUE_MAX_BYTES`] → `SettingsValueTooLarge`.
    /// Для `Profile(id)` профиль с таким id обязан существовать (архивный допустим),
    /// иначе `NotFound { entity: "profile" }`.
    pub fn set(
        &self,
        scope: &SettingsScope,
        key: &str,
        value: &serde_json::Value,
    ) -> Result<(), StorageError> {
        check_key(key)?;

        // `Value` сериализуется в компактную строку и не может дать ошибку; `to_string()`
        // даёт тот же результат, что `serde_json::to_string`, без несуществующего варианта ошибки.
        let value_json = value.to_string();
        let len = value_json.len();
        if len > SETTINGS_VALUE_MAX_BYTES {
            return Err(StorageError::SettingsValueTooLarge {
                len,
                max: SETTINGS_VALUE_MAX_BYTES,
            });
        }

        if let SettingsScope::Profile(id) = scope {
            let exists: bool = self.conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM profiles WHERE id = ?1)",
                [id],
                |row| row.get(0),
            )?;
            if !exists {
                return Err(StorageError::NotFound {
                    entity: "profile",
                    id: id.clone(),
                });
            }
        }

        self.conn.execute(
            "INSERT INTO settings (scope, key, value_json) VALUES (?1, ?2, ?3) \
             ON CONFLICT(scope, key) DO UPDATE SET value_json = excluded.value_json",
            params![scope.as_str(), key, value_json],
        )?;
        Ok(())
    }

    /// Удаляет запись. `true` — запись была, `false` — её не было (это не ошибка).
    pub fn delete(&self, scope: &SettingsScope, key: &str) -> Result<bool, StorageError> {
        check_key(key)?;
        let changed = self.conn.execute(
            "DELETE FROM settings WHERE scope = ?1 AND key = ?2",
            params![scope.as_str(), key],
        )?;
        Ok(changed > 0)
    }
}

/// `^[a-z0-9_]+(\.[a-z0-9_]+)*$`, длина 1..=[`SETTINGS_KEY_MAX_LEN`] байт.
fn is_valid_key(key: &str) -> bool {
    if key.is_empty() || key.len() > SETTINGS_KEY_MAX_LEN {
        return false;
    }
    key.split('.').all(|segment| {
        !segment.is_empty()
            && segment
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    })
}

fn check_key(key: &str) -> Result<(), StorageError> {
    if is_valid_key(key) {
        Ok(())
    } else {
        Err(StorageError::InvalidSettingsKey {
            key: key.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use rusqlite::Connection;

    use super::*;
    use crate::StorageError;

    #[test]
    fn corrupt_json_reports_corrupt_error() {
        let mut conn = Connection::open_in_memory().expect("open in-memory db");
        crate::db::MIGRATIONS
            .to_latest(&mut conn)
            .expect("apply migrations");
        conn.execute(
            "INSERT INTO settings (scope, key, value_json) VALUES ('global', 'ui.theme', 'not json')",
            [],
        )
        .expect("insert raw row");

        let settings = Settings::new(&conn);
        let result = settings.get(&SettingsScope::Global, "ui.theme");
        assert!(matches!(
            result,
            Err(StorageError::Corrupt {
                table: "settings",
                ..
            })
        ));
    }

    #[test]
    fn settings_key_rule_matches_segments() {
        for valid in ["a", "a.b", "a_b.c1", "x.y.z", "0", "a"] {
            assert!(is_valid_key(valid), "{valid:?} must be valid");
        }
        for invalid in ["", ".a", "a.", "a..b", "A", "-a", "a-b", "a b", "a.b.", "é"] {
            assert!(!is_valid_key(invalid), "{invalid:?} must be invalid");
        }
        assert!(is_valid_key(&"a".repeat(SETTINGS_KEY_MAX_LEN)));
        assert!(!is_valid_key(&"a".repeat(SETTINGS_KEY_MAX_LEN + 1)));
    }
}
