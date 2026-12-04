//! Команды домена `library` (T-201): импорт, список и удаление курсов.
//!
//! Контракт — `docs/01_ARCHITECTURE.md` §4.2, ADR-31. Логика — [`crate::library`].

use std::collections::BTreeMap;

use serde::Serialize;
use tauri::ipc::Channel;

use crate::error::AppError;
use crate::state::AppState;

/// Этап импорта. В TS — `"checking" | "extracting" | "verifying" | "installing"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ImportPhaseDto {
    /// Проверка архива и манифеста.
    Checking,
    /// Распаковка (`done`/`total` — байты).
    Extracting,
    /// Проверка содержимого (`done`/`total` — JSON-файлы).
    Verifying,
    /// Установка.
    Installing,
}

/// Сообщение канала прогресса `library_import`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ImportProgressDto {
    /// Этап.
    pub phase: ImportPhaseDto,
    /// Сделано (≤ 2^53, ADR-23).
    #[specta(type = specta_typescript::Number)]
    pub done: u64,
    /// Всего; `0` — неизвестно (неопределённый индикатор).
    #[specta(type = specta_typescript::Number)]
    pub total: u64,
}

/// Итог импорта. В TS — `"installed" | "updated" | "unchanged"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ImportOutcomeDto {
    /// Курса не было или он был удалён (прогресс восстановлен).
    Installed,
    /// Новая версия или пересборка.
    Updated,
    /// Тот же пакет уже установлен.
    Unchanged,
}

/// Статус урока у профиля. В TS — `"new" | "started" | "completed"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum LessonStatusDto {
    /// Не открывался.
    New,
    /// Начат.
    Started,
    /// Пройден.
    Completed,
}

/// Урок в библиотеке (порядок — как в манифесте).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LibraryLessonDto {
    /// Id урока.
    pub id: String,
    /// Название: язык (BCP-47) → текст.
    pub title: BTreeMap<String, String>,
    /// Статус у профиля.
    pub status: LessonStatusDto,
}

/// Голос синтеза и его атрибуция (ADR-29): показывается на экране курса.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TtsVoiceCreditDto {
    /// Id голоса.
    pub id: String,
    /// Лицензия, SPDX.
    pub license: String,
    /// Атрибуция; пустая строка — не требуется.
    pub attribution: String,
}

/// Установленный курс для экрана библиотеки.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LibraryCourseDto {
    /// Reverse-DNS id.
    pub id: String,
    /// Версия, semver.
    pub version: String,
    /// Название: язык → текст.
    pub title: BTreeMap<String, String>,
    /// Предмет (`english`, `math`, …).
    pub subject: String,
    /// Язык контента, BCP-47.
    pub content_lang: String,
    /// Язык пояснений, BCP-47.
    pub ui_lang: String,
    /// Возраст от, лет.
    pub age_min: u8,
    /// Возраст до, лет.
    pub age_max: u8,
    /// Лицензия контента, SPDX.
    pub license: String,
    /// Авторы.
    pub authors: Vec<String>,
    /// Голоса синтеза.
    pub tts_voices: Vec<TtsVoiceCreditDto>,
    /// Уроки.
    pub lessons: Vec<LibraryLessonDto>,
    /// Первая установка, unix ms UTC.
    #[specta(type = specta_typescript::Number)]
    pub installed_at_ms: i64,
    /// Последнее обновление, unix ms UTC.
    #[specta(type = specta_typescript::Number)]
    pub updated_at_ms: i64,
}

/// Результат `library_import`. Уроки в `course` — со статусом `new`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ImportResultDto {
    /// Курс после импорта.
    pub course: LibraryCourseDto,
    /// Что произошло.
    pub outcome: ImportOutcomeDto,
    /// Сколько элементов словаря стали `retired` (обновление).
    pub retired_items: u32,
    /// Сколько уроков стали `retired` (обновление).
    pub retired_lessons: u32,
}

/// Импортирует пакет `.mpt` по абсолютному пути `path` (из диалога выбора файла).
/// Прогресс — в `on_progress`; одновременно идёт не больше одного импорта или удаления.
///
/// # Errors
///
/// `import.*`, `db.*`, `app.invalid_argument` (`path` не абсолютный).
#[tauri::command]
#[specta::specta]
pub async fn library_import(
    state: tauri::State<'_, AppState>,
    path: String,
    on_progress: Channel<ImportProgressDto>,
) -> Result<ImportResultDto, AppError> {
    let _ = (state, path, on_progress);
    Err(AppError::internal(
        "library_import is not implemented yet (T-201.5)",
    ))
}

/// Установленные курсы (по времени установки) со статусами уроков профиля `profile_id`.
/// Профиль не проверяется: неизвестный id — все уроки `new`.
///
/// # Errors
///
/// `db.*`.
#[tauri::command]
#[specta::specta]
pub async fn library_list(
    state: tauri::State<'_, AppState>,
    profile_id: String,
) -> Result<Vec<LibraryCourseDto>, AppError> {
    let _ = (state, profile_id);
    Err(AppError::internal(
        "library_list is not implemented yet (T-201.5)",
    ))
}

/// Удаляет курс, сохраняя прогресс (ADR-31 п. 9). Повторный импорт восстанавливает его.
///
/// # Errors
///
/// `db.not_found` (`entity: "course"`), `db.*`.
#[tauri::command]
#[specta::specta]
pub async fn library_remove(
    state: tauri::State<'_, AppState>,
    course_id: String,
) -> Result<(), AppError> {
    let _ = (state, course_id);
    Err(AppError::internal(
        "library_remove is not implemented yet (T-201.5)",
    ))
}
