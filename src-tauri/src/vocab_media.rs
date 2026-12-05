//! Медиа профиля: копии `audio`/`image` словаря ученика (`<app_data>/profiles/<id>/media/`,
//! ADR-32 п. 6).
//!
//! Имя файла — SHA-256 содержимого и расширение в нижнем регистре, поэтому одинаковые файлы
//! разных курсов занимают одно место, а запись идемпотентна. Каталог профилей вне asset scope:
//! файлы отдаёт команда байтами, путь во фронтенд не уходит (T-402).

use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use mpt_core::model::{VOCAB_MEDIA_EXTENSIONS, is_valid_media_name};
use mpt_storage::StorageError;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::{AppError, AppErrorCode};

/// Каталог медиа всех профилей: `<data_dir>/profiles`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileMedia {
    root: PathBuf,
}

impl ProfileMedia {
    /// Корень — `data_dir.join("profiles")`.
    #[must_use]
    pub fn new(data_dir: &Path) -> Self {
        Self {
            root: data_dir.join("profiles"),
        }
    }

    /// Каталог медиа профиля: `root/<profile_id>/media`.
    #[must_use]
    pub fn dir(&self, profile_id: &str) -> PathBuf {
        self.root.join(profile_id).join("media")
    }

    /// Копирует `src` в медиа профиля и возвращает имя `<sha256>.<ext>` (расширение в нижнем
    /// регистре). Файл с тем же именем уже есть — не перезаписывается.
    ///
    /// # Errors
    ///
    /// `app.invalid_argument` — не каноничный `profile_id` или расширение не из
    /// [`VOCAB_MEDIA_EXTENSIONS`]; `app.internal` — ошибка ФС (`details: {"op": "vocab_media"}`).
    pub fn import(&self, profile_id: &str, src: &Path) -> Result<String, AppError> {
        check_profile_id(profile_id)?;
        let ext = media_extension(src)?;
        let bytes = fs::read(src).map_err(|err| io_error("read source", &err))?;
        let name = format!("{}.{}", sha256_hex(&bytes), ext);
        let dir = self.dir(profile_id);
        let target = dir.join(&name);
        if target.is_file() {
            return Ok(name);
        }

        fs::create_dir_all(&dir).map_err(|err| io_error("create directory", &err))?;
        // Временный файл в том же каталоге, чтобы `rename` был атомарным.
        let tmp = dir.join(format!(".tmp-{}", Uuid::now_v7()));
        if let Err(err) = fs::write(&tmp, &bytes) {
            let _ = fs::remove_file(&tmp);
            return Err(io_error("write temporary file", &err));
        }
        if let Err(err) = fs::rename(&tmp, &target) {
            let _ = fs::remove_file(&tmp);
            return Err(io_error("rename temporary file", &err));
        }
        Ok(name)
    }

    /// Байты медиа профиля по имени `<sha256>.<ext>`.
    ///
    /// # Errors
    ///
    /// `app.invalid_argument` — не каноничный `profile_id` или недопустимое имя;
    /// `db.not_found` (`entity: "vocab_media"`) — нет файла; `app.internal` — прочая ошибка ФС.
    pub fn read(&self, profile_id: &str, name: &str) -> Result<Vec<u8>, AppError> {
        check_profile_id(profile_id)?;
        if !is_valid_media_name(name) {
            return Err(invalid_argument("invalid media name", "name"));
        }
        match fs::read(self.dir(profile_id).join(name)) {
            Ok(bytes) => Ok(bytes),
            Err(err) if err.kind() == ErrorKind::NotFound => Err(StorageError::NotFound {
                entity: "vocab_media",
                id: name.to_owned(),
            }
            .into()),
            Err(err) => Err(io_error("read file", &err)),
        }
    }

    /// Удаляет обычные файлы формата `<sha256>.<ext>` вне `keep` и временные `.tmp-*`;
    /// прочие имена не трогает. Возвращает число удалённых файлов.
    #[must_use]
    pub fn gc(&self, profile_id: &str, keep: &BTreeSet<String>) -> usize {
        if check_profile_id(profile_id).is_err() {
            return 0;
        }
        let dir = self.dir(profile_id);
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == ErrorKind::NotFound => return 0,
            Err(err) => {
                tracing::warn!(
                    path = %dir.display(),
                    error = %err,
                    "failed to read profile media directory"
                );
                return 0;
            }
        };

        let mut removed = 0_usize;
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(err) => {
                    tracing::warn!(path = %dir.display(), error = %err, "failed to read media entry");
                    continue;
                }
            };
            let is_file = match entry.file_type() {
                Ok(file_type) => file_type.is_file(),
                Err(err) => {
                    tracing::warn!(
                        path = %entry.path().display(),
                        error = %err,
                        "failed to read media entry type"
                    );
                    continue;
                }
            };
            if !is_file {
                continue;
            }

            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let temporary = name.starts_with(".tmp-");
            if !temporary && (!is_valid_media_name(&name) || keep.contains(&name)) {
                continue;
            }
            match fs::remove_file(entry.path()) {
                Ok(()) => removed = removed.saturating_add(1),
                Err(err) => tracing::warn!(
                    path = %entry.path().display(),
                    error = %err,
                    "failed to remove profile media file"
                ),
            }
        }
        removed
    }

    /// Id профилей, у которых есть каталог в `profiles/` (каноничные UUID). При ошибке чтения
    /// корня возвращает пустой список: уборка не должна ронять запуск.
    pub(crate) fn profile_ids(&self) -> Vec<String> {
        let entries = match fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(err) if err.kind() == ErrorKind::NotFound => return Vec::new(),
            Err(err) => {
                tracing::warn!(
                    path = %self.root.display(),
                    error = %err,
                    "failed to read profiles directory"
                );
                return Vec::new();
            }
        };

        entries
            .filter_map(|entry| {
                let entry = entry.ok()?;
                if !entry.file_type().ok()?.is_dir() {
                    return None;
                }
                let name = entry.file_name();
                let profile_id = name.to_str()?;
                is_canonical_profile_id(profile_id).then(|| profile_id.to_owned())
            })
            .collect()
    }
}

/// Каноничный UUID профиля (нижний регистр, с дефисами) — защита пути от `../`.
fn is_canonical_profile_id(profile_id: &str) -> bool {
    Uuid::parse_str(profile_id).is_ok_and(|uuid| uuid.to_string() == profile_id)
}

fn check_profile_id(profile_id: &str) -> Result<(), AppError> {
    if is_canonical_profile_id(profile_id) {
        Ok(())
    } else {
        Err(invalid_argument(
            "profile id must be a canonical UUID",
            "profile_id",
        ))
    }
}

fn invalid_argument(message: &str, field: &str) -> AppError {
    AppError::invalid_argument(message).with_details(serde_json::json!({ "field": field }))
}

/// Расширение `src` в нижнем регистре, только из [`VOCAB_MEDIA_EXTENSIONS`].
fn media_extension(src: &Path) -> Result<String, AppError> {
    src.extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|ext| VOCAB_MEDIA_EXTENSIONS.contains(&ext.as_str()))
        .ok_or_else(|| invalid_argument("unsupported media extension", "extension"))
}

/// SHA-256 в нижнем hex.
fn sha256_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        hex.push(char::from(HEX[usize::from(byte >> 4)]));
        hex.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    hex
}

/// Ошибка ФС в медиа профиля: `app.internal` с `details: {"op": "vocab_media"}` (ADR-32).
fn io_error(action: &str, err: &std::io::Error) -> AppError {
    AppError::new(
        AppErrorCode::Internal,
        format!("vocab media {action}: {err}"),
    )
    .with_details(serde_json::json!({ "op": "vocab_media" }))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    use sha2::{Digest, Sha256};

    use super::*;
    use crate::error::AppErrorCode;

    const PROFILE: &str = "0193a5b4-7c1d-7e2f-8a3b-1234567890ab";
    const OTHER_PROFILE: &str = "00000000-0000-7000-8000-000000000002";

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    /// Временный каталог под `temp_dir`, удаляемый на выходе (в том числе при панике).
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let count = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "mpt-vocab-media-{tag}-{}-{count}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn media(tag: &str) -> (TempDir, ProfileMedia, PathBuf) {
        let dir = TempDir::new(tag);
        let data_dir = dir.path().join("data");
        fs::create_dir_all(&data_dir).expect("create data dir");
        let src_dir = dir.path().join("src");
        fs::create_dir_all(&src_dir).expect("create source dir");
        (dir, ProfileMedia::new(&data_dir), src_dir)
    }

    fn sha_name(bytes: &[u8], ext: &str) -> String {
        let digest = Sha256::digest(bytes);
        format!("{digest:x}.{ext}")
    }

    #[test]
    fn new_derives_root_and_media_dir() {
        let media = ProfileMedia::new(Path::new("/data/dev.rnd-center.mpt"));
        assert_eq!(media.root, Path::new("/data/dev.rnd-center.mpt/profiles"));
        assert_eq!(
            media.dir(PROFILE),
            Path::new("/data/dev.rnd-center.mpt/profiles")
                .join(PROFILE)
                .join("media")
        );
    }

    #[test]
    fn import_returns_sha256_name_and_writes_bytes() {
        let (_dir, media, src_dir) = media("import");
        let src = src_dir.join("word.m4a");
        fs::write(&src, b"hello audio").expect("write source");

        let name = media.import(PROFILE, &src).expect("import media");

        assert_eq!(name, sha_name(b"hello audio", "m4a"));
        assert_eq!(
            fs::read(media.dir(PROFILE).join(&name)).expect("read imported file"),
            b"hello audio"
        );
    }

    #[test]
    fn import_is_idempotent_and_does_not_overwrite_existing_file() {
        let (_dir, media, src_dir) = media("idempotent");
        let src = src_dir.join("word.m4a");
        fs::write(&src, b"hello audio").expect("write source");
        let name = media.import(PROFILE, &src).expect("first import");
        let target = media.dir(PROFILE).join(&name);
        let modified = fs::metadata(&target)
            .expect("target metadata")
            .modified()
            .expect("target mtime");
        std::thread::sleep(Duration::from_millis(20));

        let again = media.import(PROFILE, &src).expect("second import");

        assert_eq!(again, name);
        assert_eq!(
            fs::metadata(&target)
                .expect("target metadata")
                .modified()
                .expect("target mtime"),
            modified,
            "second import must not rewrite the file"
        );
        // Если бы импорт перезаписывал файл, сентинел исчез бы.
        fs::write(&target, b"sentinel").expect("overwrite target");
        let third = media.import(PROFILE, &src).expect("third import");
        assert_eq!(third, name);
        assert_eq!(fs::read(&target).expect("read target"), b"sentinel");
        assert_eq!(
            fs::read_dir(media.dir(PROFILE))
                .expect("read media dir")
                .count(),
            1,
            "no temporary files left behind"
        );
    }

    #[test]
    fn different_source_files_with_same_content_get_one_name() {
        let (_dir, media, src_dir) = media("same-content");
        let first = src_dir.join("one.m4a");
        let second = src_dir.join("two.m4a");
        fs::write(&first, b"same bytes").expect("write first");
        fs::write(&second, b"same bytes").expect("write second");

        let name = media.import(PROFILE, &first).expect("import first");
        let again = media.import(PROFILE, &second).expect("import second");

        assert_eq!(again, name);
        assert_eq!(
            fs::read_dir(media.dir(PROFILE))
                .expect("read media dir")
                .count(),
            1
        );
    }

    #[test]
    fn import_accepts_known_extension_in_uppercase_as_lowercase() {
        let (_dir, media, src_dir) = media("uppercase-known");
        let src = src_dir.join("word.M4A");
        fs::write(&src, b"audio").expect("write source");

        let name = media.import(PROFILE, &src).expect("import media");

        assert!(name.ends_with(".m4a"), "{name}");
    }

    #[test]
    fn import_rejects_unknown_or_missing_extension() {
        let (_dir, media, src_dir) = media("bad-extension");
        for file in ["word.MP3", "word", "word.m4a.extra"] {
            let src = src_dir.join(file);
            fs::write(&src, b"audio").expect("write source");
            let err = media
                .import(PROFILE, &src)
                .expect_err("extension must fail");
            assert_eq!(err.code, AppErrorCode::InvalidArgument, "{file}");
        }
    }

    #[test]
    fn import_rejects_non_canonical_profile_id() {
        let (_dir, media, src_dir) = media("bad-profile");
        let src = src_dir.join("word.m4a");
        fs::write(&src, b"audio").expect("write source");

        for profile in ["../escape", "GLOBAL", &PROFILE.to_uppercase()] {
            let result = media.import(profile, &src);
            assert!(
                result.is_err(),
                "profile {profile:?} was accepted as {result:?}"
            );
            assert_eq!(result.unwrap_err().code, AppErrorCode::InvalidArgument);
        }
    }

    #[test]
    fn read_returns_bytes_and_rejects_bad_names_or_profile() {
        let (_dir, media, src_dir) = media("read");
        let src = src_dir.join("word.m4a");
        fs::write(&src, b"audio bytes").expect("write source");
        let name = media.import(PROFILE, &src).expect("import media");

        assert_eq!(
            media.read(PROFILE, &name).expect("read media"),
            b"audio bytes"
        );
        for bad in ["../x", "x.m4a", &format!("{}.mp3", "a".repeat(64))] {
            assert_eq!(
                media
                    .read(PROFILE, bad)
                    .expect_err("bad name must fail")
                    .code,
                AppErrorCode::InvalidArgument,
                "{bad}"
            );
        }
        assert_eq!(
            media
                .read("../escape", &name)
                .expect_err("bad profile must fail")
                .code,
            AppErrorCode::InvalidArgument
        );
    }

    #[test]
    fn read_missing_file_maps_to_not_found() {
        let (_dir, media, _src_dir) = media("read-missing");
        let missing = format!("{}.m4a", "a".repeat(64));

        let err = media
            .read(PROFILE, &missing)
            .expect_err("missing media must fail");

        assert_eq!(err.code, AppErrorCode::DbNotFound);
        assert_eq!(
            err.details,
            Some(serde_json::json!({ "entity": "vocab_media", "id": missing }))
        );
    }

    #[test]
    fn gc_removes_unreferenced_media_and_temporary_files_only() {
        let (_dir, media, _src_dir) = media("gc");
        let dir = media.dir(PROFILE);
        fs::create_dir_all(&dir).expect("create media dir");
        let kept = format!("{}.m4a", "a".repeat(64));
        let removed_media = format!("{}.png", "b".repeat(64));
        let temporary = ".tmp-1";
        let notes = "notes.txt";
        let nested = dir.join("nested");
        for file in [&kept, &removed_media, notes] {
            fs::write(dir.join(file), b"x").expect("write file");
        }
        fs::write(dir.join(temporary), b"x").expect("write temp file");
        fs::create_dir_all(&nested).expect("create nested dir");

        let removed = media.gc(PROFILE, &BTreeSet::from([kept.clone()]));

        assert_eq!(removed, 2);
        assert!(dir.join(&kept).is_file());
        assert!(dir.join(notes).is_file());
        assert!(nested.is_dir());
        assert!(!dir.join(removed_media).exists());
        assert!(!dir.join(temporary).exists());
    }

    #[test]
    fn gc_missing_dir_or_bad_profile_returns_zero() {
        let (_dir, media, _src_dir) = media("gc-missing");

        assert_eq!(media.gc(PROFILE, &BTreeSet::new()), 0);
        assert_eq!(media.gc("../escape", &BTreeSet::new()), 0);
        assert_eq!(media.gc(OTHER_PROFILE, &BTreeSet::new()), 0);
    }

    #[test]
    fn profile_ids_lists_only_canonical_directories() {
        let (_dir, media, _src_dir) = media("profile-ids");
        fs::create_dir_all(media.dir(PROFILE)).expect("create profile media dir");
        fs::create_dir_all(media.root.join("not-a-uuid")).expect("create foreign dir");
        fs::write(media.root.join(PROFILE).join("file"), b"x").expect("write file");

        assert_eq!(media.profile_ids(), vec![PROFILE.to_owned()]);
    }
}
