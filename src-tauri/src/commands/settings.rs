//! Команды домена `settings` (T-006): значение настройки и команды `settings_get`/`settings_set`.
//!
//! Контракт — `docs/01_ARCHITECTURE.md` §4, «Профили и настройки».

use mpt_core::clock::Clock;
use mpt_storage::{Db, SettingsScope};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::AppError;
use crate::state::AppState;

/// Значение настройки: произвольный JSON, кроме `null` (`null` в ответе `settings_get`
/// означает «не задано», поэтому `settings_set` отвергает его как `app.invalid_argument`).
///
/// В TS — `unknown`: `serde_json::Value` содержит `i64`/`u64`, которые specta-typescript не
/// экспортирует (ADR-23, как `AppError.details`); UI сужает значение сам. Сериализуется как
/// само значение (newtype).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct JsonValue(#[specta(type = specta_typescript::Unknown)] pub serde_json::Value);

/// Логика `settings_get`: значение или `None`, если не задано.
pub(crate) fn get(
    db: &Db,
    _clock: &dyn Clock,
    scope: &str,
    key: &str,
) -> Result<Option<JsonValue>, AppError> {
    let scope = SettingsScope::parse(scope)?;
    Ok(db.settings().get(&scope, key)?.map(JsonValue))
}

/// Логика `settings_set`: `null` отвергается, потому что в `settings_get` он значит «не задано».
pub(crate) fn set(
    db: &Db,
    _clock: &dyn Clock,
    scope: &str,
    key: &str,
    value: JsonValue,
) -> Result<(), AppError> {
    if value.0.is_null() {
        return Err(
            AppError::invalid_argument("settings value must not be null")
                .with_details(json!({ "field": "value" })),
        );
    }
    let scope = SettingsScope::parse(scope)?;
    Ok(db.settings().set(&scope, key, &value.0)?)
}

/// Значение настройки `key` в `scope` (`"global"` или id профиля); `null` — не задано.
///
/// # Errors
///
/// `app.invalid_argument` (`scope`, `key`), `db.*`.
#[tauri::command]
#[specta::specta]
pub async fn settings_get(
    state: tauri::State<'_, AppState>,
    scope: String,
    key: String,
) -> Result<Option<JsonValue>, AppError> {
    state
        .with_db(move |db, clock| get(db, clock, &scope, &key))
        .await
}

/// Записывает значение настройки (upsert).
///
/// # Errors
///
/// `app.invalid_argument` (`scope`, `key`, `value`), `db.not_found` (профиль `scope`), `db.*`.
#[tauri::command]
#[specta::specta]
pub async fn settings_set(
    state: tauri::State<'_, AppState>,
    scope: String,
    key: String,
    value: JsonValue,
) -> Result<(), AppError> {
    state
        .with_db(move |db, clock| set(db, clock, &scope, &key, value))
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::AppErrorCode;
    use mpt_core::clock::FixedClock;

    #[test]
    fn json_value_is_transparent_on_the_wire() {
        let value = json!({ "theme": "dark", "n": 1 });
        let wrapped = JsonValue(value.clone());
        assert_eq!(serde_json::to_value(&wrapped).unwrap(), value);
        let back: JsonValue = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(back.0, value);
    }
    fn setup() -> (Db, FixedClock) {
        (
            Db::open_in_memory().unwrap(),
            FixedClock::new(1_700_000_000_000),
        )
    }

    #[test]
    fn set_then_get_round_trips_value() {
        let (db, clock) = setup();
        assert_eq!(get(&db, &clock, "global", "ui.theme").unwrap(), None);
        set(&db, &clock, "global", "ui.theme", JsonValue(json!("dark"))).unwrap();
        assert_eq!(
            get(&db, &clock, "global", "ui.theme").unwrap(),
            Some(JsonValue(json!("dark")))
        );
    }

    #[test]
    fn get_rejects_invalid_scope() {
        let (db, clock) = setup();
        let err = get(&db, &clock, "nonsense scope", "ui.theme").unwrap_err();
        assert_eq!(err.code, AppErrorCode::InvalidArgument);
        assert_eq!(err.details, Some(json!({ "field": "scope" })));
    }

    #[test]
    fn set_rejects_null_value() {
        let (db, clock) = setup();
        let err = set(&db, &clock, "global", "ui.theme", JsonValue(json!(null))).unwrap_err();
        assert_eq!(err.code, AppErrorCode::InvalidArgument);
        assert_eq!(err.details, Some(json!({ "field": "value" })));
        assert_eq!(get(&db, &clock, "global", "ui.theme").unwrap(), None);
    }
}
