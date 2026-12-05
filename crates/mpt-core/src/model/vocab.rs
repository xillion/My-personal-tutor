//! Словарь ученика (ADR-32): записи принадлежат профилю, а не курсу. Таблицы `vocab_entries`,
//! `vocab_sources` (`docs/03_DATA_MODEL.md`, миграция 002).
//!
//! Данные записи — собственная копия элемента словаря курса ([`LexiconEntry`]) без `aliases`,
//! `audio`, `image`: медиа лежат в каталоге профиля под именем [`is_valid_media_name`].

use serde::{Deserialize, Serialize};

use super::common::EntryKind;
use super::lexicon::LexiconEntry;

/// Расширения медиа записи — те же, что в `media/` пакета (ADR-31 п. 5).
pub const VOCAB_MEDIA_EXTENSIONS: [&str; 4] = ["m4a", "webp", "png", "svg"];

/// Запись словаря ученика.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VocabEntry {
    /// Id записи (`vocab_entries.id`), уникален в БД.
    pub id: i64,
    /// Профиль-владелец.
    pub profile_id: String,
    /// Тип элемента; совпадает с `data.kind()`.
    pub kind: EntryKind,
    /// Язык слова/фразы (BCP-47); у прочих видов `None`.
    pub lang: Option<String>,
    /// Заголовок для показа и поиска (правило `content_items.headword`).
    pub headword: String,
    /// Данные записи: копия элемента курса или правка ученика.
    pub data: LexiconEntry,
    /// Аудио: имя файла в `media/` профиля (`<sha256>.<ext>`); `None` — озвучка TTS.
    pub audio: Option<String>,
    /// Картинка: имя файла в `media/` профиля.
    pub image: Option<String>,
    /// Ученик правил запись: обновление курса больше не меняет `data` (ADR-32, правило 1).
    pub user_edited: bool,
    /// Источник, из которого синхронизируются данные; `None` — своё слово ученика.
    pub origin: Option<VocabOrigin>,
    /// Все источники записи по `added_at_ms`, затем `course_id`, `entry_id`.
    pub sources: Vec<VocabSource>,
    /// Когда запись появилась, unix ms.
    pub added_at_ms: i64,
    /// Последнее изменение `data`/медиа, unix ms.
    pub updated_at_ms: i64,
}

/// Источник данных записи: элемент курса.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VocabOrigin {
    /// Id курса.
    pub course_id: String,
    /// Id элемента в курсе.
    pub entry_id: String,
}

/// Происхождение записи: откуда ученик её добавил (`vocab_sources`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VocabSource {
    /// Id курса (курс может быть уже удалён).
    pub course_id: String,
    /// Id элемента в курсе.
    pub entry_id: String,
    /// Урок, из которого добавлено; `None` — не из урока.
    pub lesson_id: Option<String>,
    /// Когда добавлено из этого источника, unix ms.
    pub added_at_ms: i64,
}

/// Чем закончилось добавление элемента курса в словарь.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VocabAddOutcome {
    /// Создана новая запись.
    Created,
    /// Найдена запись того же слова из другого курса — добавлен источник (ADR-32, правило 2).
    Merged,
    /// Этот элемент курса уже есть в словаре профиля — ничего не изменилось.
    AlreadyPresent,
}

/// Итог добавления: id записи и исход.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VocabAdded {
    /// Id записи (`vocab_entries.id`).
    pub vocab_id: i64,
    /// Исход.
    pub outcome: VocabAddOutcome,
}

/// Ключ дедупликации заголовка (ADR-32 п. 3): `str::trim`, каждая серия Unicode `White_Space`
/// внутри — один пробел U+0020, затем `str::to_lowercase`. Без NFC.
#[must_use]
pub fn headword_key(headword: &str) -> String {
    let mut key = String::with_capacity(headword.len());
    for word in headword.split_whitespace() {
        if !key.is_empty() {
            key.push(' ');
        }
        key.push_str(word);
    }
    key.to_lowercase()
}

/// Имя медиа-файла профиля: 64 строчных hex SHA-256 содержимого, точка, расширение из
/// [`VOCAB_MEDIA_EXTENSIONS`]. Защищает чтение файла по имени из БД от выхода из каталога.
#[must_use]
pub fn is_valid_media_name(name: &str) -> bool {
    let Some((stem, ext)) = name.split_once('.') else {
        return false;
    };
    stem.len() == 64
        && stem
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
        && VOCAB_MEDIA_EXTENSIONS.contains(&ext)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn headword_key_trims_collapses_whitespace_and_lowercases() {
        assert_eq!(headword_key("  Ice\t  Cream "), "ice cream");
        assert_eq!(headword_key("ÄPFEL"), "äpfel");
        assert_eq!(headword_key("a\u{00a0}\u{2003}b"), "a b");
        assert_eq!(headword_key("   "), "");
        assert_eq!(headword_key(""), "");
    }

    #[test]
    fn headword_key_is_not_nfc_normalized() {
        assert_eq!(headword_key("e\u{0301}"), "e\u{0301}");
        assert_ne!(headword_key("e\u{0301}"), headword_key("é"));
    }

    #[test]
    fn valid_media_name_is_64_lowercase_hex_and_known_extension() {
        let stem = "a".repeat(64);
        for ext in VOCAB_MEDIA_EXTENSIONS {
            assert!(is_valid_media_name(&format!("{stem}.{ext}")));
        }
    }

    #[test]
    fn rejects_media_names_outside_the_format() {
        let stem = "a".repeat(64);
        assert!(!is_valid_media_name(&format!(
            "{}.m4a",
            stem.to_uppercase()
        )));
        assert!(!is_valid_media_name("../x.m4a"));
        assert!(!is_valid_media_name(&format!("{stem}.mp3")));
        assert!(!is_valid_media_name(&format!("{}.png", "a".repeat(63))));
        assert!(!is_valid_media_name(&format!("{}.png", "g".repeat(64))));
        assert!(!is_valid_media_name(&format!("{stem}.png.extra")));
        assert!(!is_valid_media_name(&format!("{stem}.m4a/../x")));
        assert!(!is_valid_media_name(""));
    }
}
