//! Команды домена `library` (T-201): импорт, список и удаление курсов.
//!
//! Контракт — `docs/01_ARCHITECTURE.md` §4.2, ADR-31. Логика — [`crate::library`].

use std::collections::BTreeMap;
use std::path::PathBuf;

use mpt_core::model::{InstalledCourse, LessonProgressStatus, TtsVoiceCredit};
use mpt_importer::{ImportPhase, ImportProgress, Limits};
use serde::Serialize;
use tauri::ipc::Channel;

use crate::error::AppError;
use crate::library::{self, ImportOutcome, ImportReport, LibraryEntry};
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

impl From<ImportProgress> for ImportProgressDto {
    fn from(progress: ImportProgress) -> Self {
        let phase = match progress.phase {
            ImportPhase::Checking => ImportPhaseDto::Checking,
            ImportPhase::Extracting => ImportPhaseDto::Extracting,
            ImportPhase::Verifying => ImportPhaseDto::Verifying,
            ImportPhase::Installing => ImportPhaseDto::Installing,
        };
        Self {
            phase,
            done: progress.done,
            total: progress.total,
        }
    }
}

impl From<ImportOutcome> for ImportOutcomeDto {
    fn from(outcome: ImportOutcome) -> Self {
        match outcome {
            ImportOutcome::Installed => Self::Installed,
            ImportOutcome::Updated => Self::Updated,
            ImportOutcome::Unchanged => Self::Unchanged,
        }
    }
}

impl From<LessonProgressStatus> for LessonStatusDto {
    fn from(status: LessonProgressStatus) -> Self {
        match status {
            LessonProgressStatus::New => Self::New,
            LessonProgressStatus::Started => Self::Started,
            LessonProgressStatus::Completed => Self::Completed,
        }
    }
}

impl From<TtsVoiceCredit> for TtsVoiceCreditDto {
    fn from(voice: TtsVoiceCredit) -> Self {
        Self {
            id: voice.id,
            license: voice.license,
            attribution: voice.attribution,
        }
    }
}

impl From<InstalledCourse> for LibraryCourseDto {
    fn from(course: InstalledCourse) -> Self {
        course_dto(course, &BTreeMap::new())
    }
}

impl From<LibraryEntry> for LibraryCourseDto {
    fn from(entry: LibraryEntry) -> Self {
        course_dto(entry.course, &entry.lesson_statuses)
    }
}

impl From<ImportReport> for ImportResultDto {
    fn from(report: ImportReport) -> Self {
        Self {
            course: report.course.into(),
            outcome: report.outcome.into(),
            retired_items: report.retired_items,
            retired_lessons: report.retired_lessons,
        }
    }
}

/// Поля `LibraryCourseDto` из манифеста; уроки — в порядке манифеста, статус — из карты.
fn course_dto(
    course: InstalledCourse,
    statuses: &BTreeMap<String, LessonProgressStatus>,
) -> LibraryCourseDto {
    let manifest = course.manifest;
    let lessons = manifest
        .lessons
        .iter()
        .map(|lesson| LibraryLessonDto {
            id: lesson.id.clone(),
            title: lesson.title.clone(),
            status: statuses.get(&lesson.id).copied().unwrap_or_default().into(),
        })
        .collect();
    LibraryCourseDto {
        id: manifest.id,
        version: manifest.version,
        title: manifest.title,
        subject: manifest.subject,
        content_lang: manifest.content_lang,
        ui_lang: manifest.ui_lang,
        age_min: manifest.age[0],
        age_max: manifest.age[1],
        license: manifest.license,
        authors: manifest.authors,
        tts_voices: manifest.tts_voices.into_iter().map(Into::into).collect(),
        lessons,
        installed_at_ms: course.installed_at_ms,
        updated_at_ms: course.updated_at_ms,
    }
}

/// Проверяет, что `path` — абсолютный путь к пакету (иначе `app.invalid_argument`).
fn package_path(path: &str) -> Result<PathBuf, AppError> {
    let path = PathBuf::from(path);
    if path.is_absolute() {
        Ok(path)
    } else {
        Err(AppError::invalid_argument("package path must be absolute")
            .with_details(serde_json::json!({ "field": "path" })))
    }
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
    let src = package_path(&path)?;
    let media = state.media().clone();
    let report = state
        .with_library(move |db, clock, layout| {
            library::import(
                db,
                clock,
                layout,
                &media,
                &Limits::default(),
                env!("CARGO_PKG_VERSION"),
                &src,
                &mut |progress| {
                    // Окно могли закрыть: ошибка отправки не должна отменять импорт.
                    let _ = on_progress.send(progress.into());
                },
            )
        })
        .await?;
    Ok(report.into())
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
    let entries = state
        .with_db(move |db, _| library::list(db, &profile_id))
        .await?;
    Ok(entries.into_iter().map(Into::into).collect())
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
    state
        .with_library(move |db, clock, layout| library::remove(db, clock, layout, &course_id))
        .await
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use mpt_core::model::{CompilerInfo, LessonRef, LocalizedText, Manifest};

    use super::*;
    use crate::error::AppErrorCode;

    fn manifest() -> Manifest {
        Manifest {
            format_version: 1,
            id: "dev.rnd-center.sample-en".to_owned(),
            version: "0.1.0".to_owned(),
            title: LocalizedText::from([("ru".to_owned(), "Английский".to_owned())]),
            subject: "english".to_owned(),
            content_lang: "en".to_owned(),
            ui_lang: "ru".to_owned(),
            age: [8, 11],
            authors: vec!["Автор".to_owned()],
            license: "CC-BY-4.0".to_owned(),
            tts_voices: vec![TtsVoiceCredit {
                id: "en_GB-alba-medium".to_owned(),
                license: "CC-BY-4.0".to_owned(),
                attribution: "Piper voice".to_owned(),
            }],
            lessons: vec![
                LessonRef {
                    id: "park".to_owned(),
                    title: LocalizedText::from([("ru".to_owned(), "Парк".to_owned())]),
                    file: "lessons/park.json".to_owned(),
                },
                LessonRef {
                    id: "pets".to_owned(),
                    title: LocalizedText::from([("ru".to_owned(), "Питомцы".to_owned())]),
                    file: "lessons/pets.json".to_owned(),
                },
            ],
            exams: Vec::new(),
            compiler: CompilerInfo {
                name: "mptc".to_owned(),
                version: "0.1.0-alpha.1".to_owned(),
            },
            min_app_version: "0.1.0".to_owned(),
            built_at: "2026-12-04T10:54:32Z".to_owned(),
            files: BTreeMap::new(),
            content_hash: "sha256:hash".to_owned(),
            signature: None,
        }
    }

    #[test]
    fn package_path_rejects_relative_path() {
        let err = package_path("relative.mpt").unwrap_err();
        assert_eq!(err.code, AppErrorCode::InvalidArgument);
        assert_eq!(err.details, Some(serde_json::json!({ "field": "path" })));

        let absolute = std::env::temp_dir().join("course.mpt");
        assert_eq!(
            package_path(absolute.to_string_lossy().as_ref()).unwrap(),
            absolute
        );
    }

    #[test]
    fn import_report_dto_maps_manifest_order_and_new_lessons() {
        let course = InstalledCourse {
            manifest: manifest(),
            install_path: "/data/courses/dev.rnd-center.sample-en/0.1.0-hash".to_owned(),
            status: mpt_core::model::CourseStatus::Installed,
            installed_at_ms: 1_700_000_000_000,
            updated_at_ms: 1_700_000_001_000,
        };
        let dto = ImportResultDto::from(ImportReport {
            course,
            outcome: ImportOutcome::Updated,
            retired_items: 2,
            retired_lessons: 1,
        });

        assert_eq!(dto.outcome, ImportOutcomeDto::Updated);
        assert_eq!(dto.retired_items, 2);
        assert_eq!(dto.retired_lessons, 1);
        assert_eq!(dto.course.id, "dev.rnd-center.sample-en");
        assert_eq!(dto.course.age_min, 8);
        assert_eq!(dto.course.age_max, 11);
        assert_eq!(dto.course.installed_at_ms, 1_700_000_000_000);
        assert_eq!(dto.course.updated_at_ms, 1_700_000_001_000);
        assert_eq!(dto.course.tts_voices[0].attribution, "Piper voice");
        assert_eq!(
            dto.course
                .lessons
                .iter()
                .map(|lesson| lesson.id.as_str())
                .collect::<Vec<_>>(),
            ["park", "pets"]
        );
        assert!(
            dto.course
                .lessons
                .iter()
                .all(|lesson| lesson.status == LessonStatusDto::New)
        );
    }

    #[test]
    fn import_progress_dto_maps_every_phase() {
        for (phase, expected) in [
            (ImportPhase::Checking, ImportPhaseDto::Checking),
            (ImportPhase::Extracting, ImportPhaseDto::Extracting),
            (ImportPhase::Verifying, ImportPhaseDto::Verifying),
            (ImportPhase::Installing, ImportPhaseDto::Installing),
        ] {
            let dto = ImportProgressDto::from(ImportProgress {
                phase,
                done: 3,
                total: 7,
            });
            assert_eq!(dto.phase, expected);
            assert_eq!(dto.done, 3);
            assert_eq!(dto.total, 7);
        }
    }
}
