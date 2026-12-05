//! Все IPC-команды приложения (`docs/01_ARCHITECTURE.md` §4).
//!
//! Новая команда: функция с `#[tauri::command] #[specta::specta]` в модуле домена, строка в
//! [`collect`] и `just gen`. Нейминг — `domain_verb`.

pub mod app;
pub mod library;
pub mod platform;
pub mod profile;
pub mod quiz_dto;
pub mod review;
pub mod settings;
pub mod vocab;

/// Id строки БД (`INTEGER PRIMARY KEY`) в аргументе команды: в TS — `number` (≤ 2^53,
/// ADR-23). Аргументы команд не принимают `#[specta(type = …)]`, поэтому — обёртка.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(transparent)]
pub struct DbId(#[specta(type = specta_typescript::Number)] pub i64);

/// Список всех команд для `tauri_specta::Builder::commands` (регистрируются в `invoke_handler`).
pub fn collect() -> tauri_specta::Commands<tauri::Wry> {
    tauri_specta::collect_commands![
        app::app_ping,
        app::app_info,
        library::library_import,
        library::library_list,
        library::library_remove,
        profile::profile_list,
        profile::profile_create,
        profile::profile_update,
        profile::profile_archive,
        vocab::vocab_add,
        vocab::vocab_remove,
        vocab::vocab_list,
        review::review_stats,
        review::review_next,
        review::review_answer,
        review::review_prompt_audio,
        settings::settings_get,
        settings::settings_set,
        platform::platform_prepare_media,
        platform::platform_media_bytes,
    ]
}
