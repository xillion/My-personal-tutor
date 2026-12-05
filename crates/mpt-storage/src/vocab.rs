//! Репозиторий словаря ученика (таблицы `vocab_entries`, `vocab_sources`; ADR-32,
//! `docs/03_DATA_MODEL.md`, «Контракт словаря ученика»). Файлы медиа здесь не трогаются:
//! вызывающий копирует их в `media/` профиля до записи в БД и чистит по
//! [`Vocab::referenced_media`].

use std::collections::BTreeSet;

use mpt_core::clock::Clock;
use mpt_core::model::{LexiconEntry, VocabAdded, VocabEntry};
use rusqlite::Connection;

use crate::error::StorageError;

/// Добавление элемента курса в словарь профиля.
#[derive(Debug, Clone, Copy)]
pub struct CourseEntryAdd<'a> {
    /// Профиль (активный или архивный; нет строки — `NotFound { entity: "profile" }`).
    pub profile_id: &'a str,
    /// Id курса.
    pub course_id: &'a str,
    /// Урок, из которого добавлено.
    pub lesson_id: Option<&'a str>,
    /// Элемент словаря курса как в пакете (`aliases`/`audio`/`image` репозиторий отбрасывает).
    pub entry: &'a LexiconEntry,
    /// `entry.display_headword(content_lang, ui_lang)` по манифесту курса.
    pub headword: &'a str,
    /// Медиа, уже скопированные в `media/` профиля (`is_valid_media_name`).
    pub media: EntryMedia<'a>,
}

/// Имена медиа записи в `media/` профиля.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EntryMedia<'a> {
    /// Аудио `<sha256>.<ext>`.
    pub audio: Option<&'a str>,
    /// Картинка `<sha256>.<ext>`.
    pub image: Option<&'a str>,
}

/// Правка записи учеником: новые данные целиком (тот же `kind`).
#[derive(Debug, Clone, Copy)]
pub struct VocabEdit<'a> {
    /// Новые данные; `aliases`/`audio`/`image` отбрасываются.
    pub data: &'a LexiconEntry,
    /// Новый заголовок (для своих слов — `data.display_headword(ui_lang, ui_lang)`).
    pub headword: &'a str,
}

/// Новая версия элемента при обновлении курса.
#[derive(Debug, Clone, Copy)]
pub struct CourseEntrySync<'a> {
    /// Элемент новой версии курса (его `aliases` переименовывают источники).
    pub entry: &'a LexiconEntry,
    /// Заголовок по манифесту новой версии.
    pub headword: &'a str,
    /// Медиа новой версии, уже скопированные в `media/` каждого профиля из
    /// [`Vocab::course_sync_targets`].
    pub media: EntryMedia<'a>,
}

/// Итог [`Vocab::sync_from_course`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VocabSyncReport {
    /// Записи, чьи данные обновлены (`user_edited = 0`, данные изменились).
    pub updated: u32,
    /// Записи, оставленные как есть, потому что ученик их правил.
    pub kept_edited: u32,
    /// Источники, переименованные по `aliases`.
    pub renamed_sources: u32,
}

/// Запись, которую затронет синхронизация курса: кому копировать медиа.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CourseSyncTarget {
    /// Профиль.
    pub profile_id: String,
    /// Id элемента в курсе (после переименования по `aliases`, если оно будет).
    pub entry_id: String,
}

/// Операции над словарём ученика. Получается через `Db::vocab()`.
#[derive(Debug, Clone, Copy)]
pub struct Vocab<'c> {
    conn: &'c Connection,
}

#[allow(clippy::todo, clippy::unused_self, clippy::needless_pass_by_value)] // реализация — T-400.2, T-400.4
impl<'c> Vocab<'c> {
    pub(crate) const fn new(conn: &'c Connection) -> Self {
        Self { conn }
    }

    /// Добавляет элемент курса (ADR-32 п. 2–3) одной транзакцией.
    ///
    /// # Errors
    ///
    /// `NotFound { entity: "profile" }`; `InvalidVocabEntry` — плохое имя медиа; `Sqlite`.
    pub fn add_from_course(
        &self,
        add: &CourseEntryAdd<'_>,
        clock: &dyn Clock,
    ) -> Result<VocabAdded, StorageError> {
        let _ = (self.conn, add, clock);
        todo!()
    }

    /// Записи профиля по `added_at`, затем `id`, с источниками.
    ///
    /// # Errors
    ///
    /// `Sqlite`; `Corrupt` — `data_json` не разбирается или неизвестный `kind`.
    pub fn list(&self, profile_id: &str) -> Result<Vec<VocabEntry>, StorageError> {
        let _ = profile_id;
        todo!()
    }

    /// Запись профиля по id.
    ///
    /// # Errors
    ///
    /// `NotFound { entity: "vocab_entry" }` — нет записи или она другого профиля; `Sqlite`,
    /// `Corrupt`.
    pub fn get(&self, profile_id: &str, vocab_id: i64) -> Result<VocabEntry, StorageError> {
        let _ = (profile_id, vocab_id);
        todo!()
    }

    /// Правка учеником: заменяет данные, ставит `user_edited = 1`, пересчитывает
    /// `headword`/`headword_key`/`lang`. Карточки и источники не меняются.
    ///
    /// # Errors
    ///
    /// `NotFound { entity: "vocab_entry" }`; `InvalidVocabEntry` — другой `kind` или пустой
    /// заголовок; `Sqlite`, `Corrupt`.
    pub fn edit(
        &self,
        profile_id: &str,
        vocab_id: i64,
        edit: &VocabEdit<'_>,
        clock: &dyn Clock,
    ) -> Result<VocabEntry, StorageError> {
        let _ = (profile_id, vocab_id, edit, clock);
        todo!()
    }

    /// Удаляет запись с источниками, карточками и их `review_log` (каскад). Файлы медиа
    /// вызывающий чистит по [`Self::referenced_media`].
    ///
    /// # Errors
    ///
    /// `NotFound { entity: "vocab_entry" }`; `Sqlite`.
    pub fn remove(&self, profile_id: &str, vocab_id: i64) -> Result<(), StorageError> {
        let _ = (profile_id, vocab_id);
        todo!()
    }

    /// Имена медиа, на которые ссылаются записи профиля (для очистки `media/`).
    ///
    /// # Errors
    ///
    /// `Sqlite`.
    pub fn referenced_media(&self, profile_id: &str) -> Result<BTreeSet<String>, StorageError> {
        let _ = profile_id;
        todo!()
    }

    /// Записи всех профилей, которые [`Self::sync_from_course`] обновит данными из `entries`:
    /// источник данных — этот курс, `user_edited = 0`; с учётом `aliases`.
    ///
    /// # Errors
    ///
    /// `Sqlite`.
    pub fn course_sync_targets(
        &self,
        course_id: &str,
        entries: &[CourseEntrySync<'_>],
    ) -> Result<Vec<CourseSyncTarget>, StorageError> {
        let _ = (course_id, entries);
        todo!()
    }

    /// Обновление курса (ADR-32 п. 4) одной транзакцией для всех профилей: переименование
    /// источников по `aliases`, затем данные записей без правок ученика. Элементы, которых нет
    /// в `entries`, не трогаются.
    ///
    /// # Errors
    ///
    /// `InvalidVocabEntry` — плохое имя медиа; `Sqlite`.
    pub fn sync_from_course(
        &self,
        course_id: &str,
        entries: &[CourseEntrySync<'_>],
        clock: &dyn Clock,
    ) -> Result<VocabSyncReport, StorageError> {
        let _ = (course_id, entries, clock);
        todo!()
    }
}
