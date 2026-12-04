//! Все IPC-команды приложения (`docs/01_ARCHITECTURE.md` §4).
//!
//! Новая команда: функция с `#[tauri::command] #[specta::specta]` в модуле домена, строка в
//! [`collect`] и `just gen`. Нейминг — `domain_verb`.

pub mod app;
pub mod library;
pub mod platform;
pub mod profile;
pub mod settings;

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
        settings::settings_get,
        settings::settings_set,
        platform::platform_prepare_media,
        platform::platform_media_bytes,
    ]
}
