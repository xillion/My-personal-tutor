//! Логика стенда «Проверка платформы» (`/author/platform`, ADR-30): тестовое медиа.
//!
//! Стенд есть во всех сборках и открывается ролью автора, поэтому модуль не спрятан за
//! cargo-feature. Здесь — запись медиа в каталог; IPC-обёртки — в
//! [`crate::commands::platform`].

use std::path::{Path, PathBuf};

/// Подкаталог `courses/` для медиа стенда: внутри asset scope `$APPDATA/courses/**` (§4a).
pub const SPIKE_MEDIA_DIR: &str = "_spike";

/// Встроенный тестовый файл.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmbeddedMedia {
    /// Имя файла в [`SPIKE_MEDIA_DIR`].
    pub name: &'static str,
    /// MIME-тип для `<audio>`/`Blob`.
    pub mime: &'static str,
    /// Содержимое.
    pub bytes: &'static [u8],
}

/// Тестовое аудио: запись Piper в AAC-LC (`.m4a`, формат пакета, ADR-12).
pub const PLATFORM_MEDIA: [EmbeddedMedia; 1] = [EmbeddedMedia {
    name: "speech.m4a",
    mime: "audio/mp4",
    bytes: include_bytes!("../spikes/speech.m4a"),
}];

/// Находит встроенный тестовый файл по точному имени (`speech.m4a`).
///
/// Имя сравнивается побайтно со списком `media`: пути, другой регистр и пробелы не
/// принимаются, поэтому произвольный файл через эту функцию не прочитать.
#[must_use]
pub fn find_media<'a>(media: &'a [EmbeddedMedia], name: &str) -> Option<&'a EmbeddedMedia> {
    media.iter().find(|m| m.name == name)
}

/// Файл, записанный [`write_media`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenMedia {
    /// Имя файла.
    pub name: &'static str,
    /// MIME-тип.
    pub mime: &'static str,
    /// Абсолютный путь (если `courses_dir` абсолютный).
    pub path: PathBuf,
    /// Размер в байтах.
    pub size: usize,
}

/// Записывает `media` в `courses_dir/_spike/`, создавая каталоги; существующие файлы
/// перезаписываются. Возвращает каталог и записанные файлы в порядке `media`.
///
/// Пишется во временный файл рядом и переименовывается, чтобы `<audio>`, уже открывший старый
/// файл, не прочитал наполовину записанный.
///
/// # Errors
///
/// Ошибка ФС при создании каталога, записи или переименовании.
pub fn write_media(
    courses_dir: &Path,
    media: &[EmbeddedMedia],
) -> std::io::Result<(PathBuf, Vec<WrittenMedia>)> {
    let dir = courses_dir.join(SPIKE_MEDIA_DIR);
    std::fs::create_dir_all(&dir)?;
    let mut written = Vec::with_capacity(media.len());
    for item in media {
        let path = dir.join(item.name);
        let tmp = dir.join(format!(".{}.tmp", item.name));
        std::fs::write(&tmp, item.bytes)?;
        std::fs::rename(&tmp, &path)?;
        written.push(WrittenMedia {
            name: item.name,
            mime: item.mime,
            path,
            size: item.bytes.len(),
        });
    }
    Ok((dir, written))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_media_accepts_only_exact_embedded_names() {
        assert_eq!(
            find_media(&PLATFORM_MEDIA, "speech.m4a").map(|m| m.mime),
            Some("audio/mp4")
        );
        for bad in [
            "",
            "speech",
            "Speech.m4a",
            " speech.m4a",
            "speech.m4a ",
            "./speech.m4a",
            "_spike/speech.m4a",
            "speech.ogg",
            "../spikes/speech.m4a",
            "/etc/passwd",
            ".speech.m4a.tmp",
        ] {
            assert!(find_media(&PLATFORM_MEDIA, bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn write_media_copies_files_into_spike_dir_and_overwrites() {
        let root = std::env::temp_dir().join(format!("mpt-spike-media-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let courses = root.join("courses");
        let media = [EmbeddedMedia {
            name: "a.bin",
            mime: "application/octet-stream",
            bytes: b"abc",
        }];

        let (dir, written) = write_media(&courses, &media).unwrap();
        assert_eq!(dir, courses.join(SPIKE_MEDIA_DIR));
        assert_eq!(written.len(), 1);
        assert_eq!(written[0].path, dir.join("a.bin"));
        assert_eq!(written[0].size, 3);
        assert_eq!(std::fs::read(dir.join("a.bin")).unwrap(), b"abc");

        std::fs::write(dir.join("a.bin"), b"stale-and-longer").unwrap();
        write_media(&courses, &media).unwrap();
        assert_eq!(std::fs::read(dir.join("a.bin")).unwrap(), b"abc");
        let names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["a.bin"], "no temp files left behind");

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn embedded_media_is_real_aac() {
        let [m4a] = PLATFORM_MEDIA;
        // MP4: размер бокса (4 байта) + `ftyp`.
        assert_eq!(m4a.bytes.get(4..8), Some(&b"ftyp"[..]));
        assert!(m4a.bytes.len() > 100_000, "{}", m4a.bytes.len());
    }
}
