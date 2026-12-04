//! IPC-команды стенда «Проверка платформы» (`/author/platform`, ADR-30).
//!
//! Стенд есть во всех сборках и открывается ролью автора. Новых `AppErrorCode` он не вводит:
//! ошибки — `app.internal` (сбой ФС) и `app.invalid_argument` (аргументы), детали в `message`.

use serde::Serialize;
use tauri::Manager;

use crate::error::AppError;
use crate::platform::{self, PLATFORM_MEDIA, find_media};

/// Записанный тестовый медиафайл.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlatformMediaFileDto {
    /// Имя файла (`speech.m4a`).
    pub name: String,
    /// MIME-тип (`audio/mp4`).
    pub mime: String,
    /// Абсолютный путь внутри `$APPDATA/courses/_spike/` — для `convertFileSrc`.
    pub path: String,
    /// Размер, байт.
    pub size_bytes: u32,
}

/// Результат `platform_prepare_media`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlatformMediaDto {
    /// Каталог `$APPDATA/courses/_spike`.
    pub dir: String,
    /// Файлы: один `speech.m4a` (AAC-LC).
    pub files: Vec<PlatformMediaFileDto>,
}

/// Копирует тестовое аудио (`speech.m4a`) в `$APPDATA/courses/_spike/` и возвращает путь —
/// проверка настоящего asset scope. Повторный вызов перезаписывает файл.
///
/// # Errors
///
/// `app.internal`: ОС не сообщила каталог данных или запись не удалась.
#[tauri::command]
#[specta::specta]
pub async fn platform_prepare_media(app: tauri::AppHandle) -> Result<PlatformMediaDto, AppError> {
    let courses_dir = app.path().app_data_dir()?.join("courses");
    let (dir, written) = tauri::async_runtime::spawn_blocking(move || {
        platform::write_media(&courses_dir, &PLATFORM_MEDIA)
    })
    .await
    .map_err(|err| AppError::internal(format!("platform media task failed: {err}")))?
    .map_err(|err| AppError::internal(format!("failed to write platform media: {err}")))?;
    let files = written
        .into_iter()
        .map(|file| {
            Ok(PlatformMediaFileDto {
                name: file.name.to_owned(),
                mime: file.mime.to_owned(),
                path: file.path.to_string_lossy().into_owned(),
                size_bytes: u32::try_from(file.size)
                    .map_err(|_| AppError::internal("platform media file is too large"))?,
            })
        })
        .collect::<Result<_, AppError>>()?;
    Ok(PlatformMediaDto {
        dir: dir.to_string_lossy().into_owned(),
        files,
    })
}

/// Сырые байты встроенного тестового файла: в TS — `ArrayBuffer`.
///
/// Внутри — [`tauri::ipc::Response`]: Tauri отдаёт тело как `application/octet-stream`, и
/// `invoke` резолвится `ArrayBuffer` без JSON-массива чисел. Своя обёртка нужна потому, что
/// `Response` не реализует `specta::Type`; тип в TS задан через `specta_typescript::define`.
pub struct PlatformMediaBytes(tauri::ipc::Response);

impl specta::Type for PlatformMediaBytes {
    fn definition(_: &mut specta::Types) -> specta::datatype::DataType {
        specta::datatype::DataType::Reference(specta_typescript::define("ArrayBuffer"))
    }
}

impl tauri::ipc::IpcResponse for PlatformMediaBytes {
    fn body(self) -> tauri::Result<tauri::ipc::InvokeResponseBody> {
        self.0.body()
    }
}

/// Байты встроенного тестового аудио `name` (`speech.m4a`) — чтобы стенд строил `Blob` URL
/// без `fetch` к asset-URL (его блокирует CSP `connect-src`). MIME — `audio/mp4` (см.
/// `platform_prepare_media`). Данные встроены в бинарник, ФС не читается.
///
/// # Errors
///
/// `app.invalid_argument`: имя не из фиксированного списка (сравнение точное, без путей).
#[tauri::command]
#[specta::specta]
pub fn platform_media_bytes(name: String) -> Result<PlatformMediaBytes, AppError> {
    let media = find_media(&PLATFORM_MEDIA, &name).ok_or_else(|| {
        AppError::invalid_argument(format!("unknown platform media file {name:?}"))
    })?;
    Ok(PlatformMediaBytes(tauri::ipc::Response::new(
        media.bytes.to_vec(),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::AppErrorCode;

    #[test]
    fn platform_media_bytes_returns_embedded_file_and_rejects_other_names() {
        use tauri::ipc::{InvokeResponseBody, IpcResponse};
        for media in PLATFORM_MEDIA {
            let body = platform_media_bytes(media.name.to_owned())
                .unwrap()
                .body()
                .unwrap();
            assert!(
                matches!(&body, InvokeResponseBody::Raw(bytes) if bytes.as_slice() == media.bytes),
                "{}",
                media.name
            );
        }
        for bad in ["", "speech.ogg", "../spikes/speech.m4a", "SPEECH.M4A"] {
            let err = platform_media_bytes(bad.to_owned()).err().unwrap();
            assert_eq!(err.code, AppErrorCode::InvalidArgument, "{bad:?}");
        }
    }
}
