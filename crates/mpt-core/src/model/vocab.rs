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
#[allow(clippy::todo)] // реализация — T-400.2
pub fn headword_key(headword: &str) -> String {
    let _ = headword;
    todo!()
}

/// Имя медиа-файла профиля: 64 строчных hex SHA-256 содержимого, точка, расширение из
/// [`VOCAB_MEDIA_EXTENSIONS`]. Защищает чтение файла по имени из БД от выхода из каталога.
#[must_use]
#[allow(clippy::todo)] // реализация — T-400.2
pub fn is_valid_media_name(name: &str) -> bool {
    let _ = name;
    todo!()
}
