//! Команды домена `settings` (T-006): значение настройки и команды `settings_get`/`settings_set`.
//!
//! Контракт — `docs/01_ARCHITECTURE.md` §4, «Профили и настройки».

use serde::{Deserialize, Serialize};

/// Значение настройки: произвольный JSON, кроме `null` (`null` в ответе `settings_get`
/// означает «не задано», поэтому `settings_set` отвергает его как `app.invalid_argument`).
///
/// В TS — `unknown`: `serde_json::Value` содержит `i64`/`u64`, которые specta-typescript не
/// экспортирует (ADR-23, как `AppError.details`); UI сужает значение сам. Сериализуется как
/// само значение (newtype).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct JsonValue(#[specta(type = specta_typescript::Unknown)] pub serde_json::Value);

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn json_value_is_transparent_on_the_wire() {
        let value = json!({ "theme": "dark", "n": 1 });
        let wrapped = JsonValue(value.clone());
        assert_eq!(serde_json::to_value(&wrapped).unwrap(), value);
        let back: JsonValue = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(back.0, value);
    }
}
