//! Репозиторий словаря ученика (таблицы `vocab_entries`, `vocab_sources`; ADR-32,
//! `docs/03_DATA_MODEL.md`, «Контракт словаря ученика»). Файлы медиа здесь не трогаются:
//! вызывающий копирует их в `media/` профиля до записи в БД и чистит по
//! [`Vocab::referenced_media`].

use std::collections::BTreeSet;

use mpt_core::clock::Clock;
use mpt_core::model::{
    EntryKind, LexiconEntry, VocabAddOutcome, VocabAdded, VocabEntry, VocabOrigin, VocabSource,
    headword_key, is_valid_media_name,
};
use rusqlite::{Connection, OptionalExtension, Row, Statement, params};

use crate::error::StorageError;

/// Колонки, из которых собирается [`VocabEntry`].
const ENTRY_COLUMNS: &str = "id, profile_id, kind, lang, headword, data_json, audio, image, \
                             user_edited, origin_course_id, origin_entry_id, added_at, updated_at";

/// Источники записи по `added_at`, затем `course_id`, `entry_id`.
const SOURCE_QUERY: &str = "SELECT course_id, entry_id, lesson_id, added_at FROM vocab_sources \
                            WHERE profile_id = ?1 AND vocab_id = ?2 \
                            ORDER BY added_at, course_id, entry_id";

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
        let tx = self.conn.unchecked_transaction()?;

        let profile_exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM profiles WHERE id = ?1)",
            [add.profile_id],
            |row| row.get(0),
        )?;
        if !profile_exists {
            return Err(StorageError::NotFound {
                entity: "profile",
                id: add.profile_id.to_owned(),
            });
        }
        validate_media(add.media)?;

        // 1. Этот элемент курса уже был источником записи профиля.
        let already_present: Option<i64> = tx
            .query_row(
                "SELECT vocab_id FROM vocab_sources \
                 WHERE profile_id = ?1 AND course_id = ?2 AND entry_id = ?3",
                params![add.profile_id, add.course_id, add.entry.id()],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(vocab_id) = already_present {
            tx.commit()?;
            return Ok(VocabAdded {
                vocab_id,
                outcome: VocabAddOutcome::AlreadyPresent,
            });
        }

        // 2. Кандидаты на слияние: тот же вид/язык/ключ и ещё не источник этого курса.
        let kind = add.entry.kind();
        let key = headword_key(add.headword);
        let new_pos = match add.entry {
            LexiconEntry::Word(word) => word.pos.as_deref(),
            _ => None,
        };
        let candidate_ids = {
            let mut stmt = tx.prepare(
                "SELECT ve.id, ve.data_json FROM vocab_entries AS ve \
                 WHERE ve.profile_id = ?1 AND ve.kind = ?2 AND ve.lang IS ?3 \
                   AND ve.headword_key = ?4 \
                   AND NOT EXISTS (SELECT 1 FROM vocab_sources AS s \
                                   WHERE s.profile_id = ?1 AND s.vocab_id = ve.id \
                                     AND s.course_id = ?5) \
                 ORDER BY ve.added_at, ve.id",
            )?;
            let mut rows = stmt.query(params![
                add.profile_id,
                kind_str(kind),
                add.entry.lang(),
                key,
                add.course_id
            ])?;
            let mut ids = Vec::new();
            while let Some(row) = rows.next()? {
                let vocab_id: i64 = row.get(0)?;
                // Омонимы-слова с разной частью речи не сливаются (ADR-32 п. 3).
                if kind == EntryKind::Word {
                    let data_json: String = row.get(1)?;
                    let data = parse_entry(&data_json)?;
                    if let (LexiconEntry::Word(word), Some(new_pos)) = (&data, new_pos)
                        && word.pos.as_deref().is_some_and(|pos| pos != new_pos)
                    {
                        continue;
                    }
                }
                ids.push(vocab_id);
            }
            ids
        };

        let now = clock.now_ms();
        let (vocab_id, outcome) = if let [vocab_id] = candidate_ids.as_slice() {
            // 3. Ровно один кандидат — только новый источник, данные не меняются.
            tx.execute(
                "INSERT INTO vocab_sources \
                 (profile_id, course_id, entry_id, vocab_id, lesson_id, added_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    add.profile_id,
                    add.course_id,
                    add.entry.id(),
                    vocab_id,
                    add.lesson_id,
                    now
                ],
            )?;
            (*vocab_id, VocabAddOutcome::Merged)
        } else {
            // 4. Своя запись: снимок элемента без `aliases`/`audio`/`image` и источник.
            let snapshot = snapshot_entry(add.entry);
            let data_json =
                serde_json::to_string(&snapshot).map_err(|err| StorageError::Corrupt {
                    table: "vocab_entries",
                    detail: format!("serialize: {err}"),
                })?;
            tx.execute(
                "INSERT INTO vocab_entries (profile_id, kind, lang, headword, headword_key, \
                 data_json, audio, image, user_edited, origin_course_id, origin_entry_id, \
                 added_at, updated_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, ?9, ?10, ?11, ?11)",
                params![
                    add.profile_id,
                    kind_str(kind),
                    add.entry.lang(),
                    add.headword,
                    key,
                    data_json,
                    add.media.audio,
                    add.media.image,
                    add.course_id,
                    add.entry.id(),
                    now,
                ],
            )?;
            let vocab_id = tx.last_insert_rowid();
            tx.execute(
                "INSERT INTO vocab_sources \
                 (profile_id, course_id, entry_id, vocab_id, lesson_id, added_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    add.profile_id,
                    add.course_id,
                    add.entry.id(),
                    vocab_id,
                    add.lesson_id,
                    now
                ],
            )?;
            (vocab_id, VocabAddOutcome::Created)
        };

        tx.commit()?;
        Ok(VocabAdded { vocab_id, outcome })
    }

    /// Записи профиля по `added_at`, затем `id`, с источниками.
    ///
    /// # Errors
    ///
    /// `Sqlite`; `Corrupt` — `data_json` не разбирается или неизвестный `kind`.
    pub fn list(&self, profile_id: &str) -> Result<Vec<VocabEntry>, StorageError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {ENTRY_COLUMNS} FROM vocab_entries \
             WHERE profile_id = ?1 ORDER BY added_at, id"
        ))?;
        let mut sources = self.conn.prepare(SOURCE_QUERY)?;
        let mut rows = stmt.query([profile_id])?;
        let mut entries = Vec::new();
        while let Some(row) = rows.next()? {
            let mut entry = row_to_entry(row)?;
            entry.sources = read_sources(&mut sources, profile_id, entry.id)?;
            entries.push(entry);
        }
        Ok(entries)
    }

    /// Запись профиля по id.
    ///
    /// # Errors
    ///
    /// `NotFound { entity: "vocab_entry" }` — нет записи или она другого профиля; `Sqlite`,
    /// `Corrupt`.
    pub fn get(&self, profile_id: &str, vocab_id: i64) -> Result<VocabEntry, StorageError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {ENTRY_COLUMNS} FROM vocab_entries WHERE profile_id = ?1 AND id = ?2"
        ))?;
        let mut rows = stmt.query(params![profile_id, vocab_id])?;
        let Some(row) = rows.next()? else {
            return Err(entry_not_found(vocab_id));
        };
        let mut entry = row_to_entry(row)?;
        drop(rows);
        drop(stmt);
        let mut sources = self.conn.prepare(SOURCE_QUERY)?;
        entry.sources = read_sources(&mut sources, profile_id, entry.id)?;
        Ok(entry)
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
        let current = self.get(profile_id, vocab_id)?;
        if edit.data.kind() != current.kind {
            return Err(StorageError::InvalidVocabEntry {
                reason: "kind_mismatch",
            });
        }
        if edit.headword.trim().is_empty() {
            return Err(StorageError::InvalidVocabEntry {
                reason: "empty_headword",
            });
        }

        let snapshot = snapshot_entry(edit.data);
        let data_json = serde_json::to_string(&snapshot).map_err(|err| StorageError::Corrupt {
            table: "vocab_entries",
            detail: format!("serialize: {err}"),
        })?;
        self.conn.execute(
            "UPDATE vocab_entries SET data_json = ?1, headword = ?2, headword_key = ?3, \
             lang = ?4, user_edited = 1, updated_at = ?5 WHERE profile_id = ?6 AND id = ?7",
            params![
                data_json,
                edit.headword,
                headword_key(edit.headword),
                edit.data.lang(),
                clock.now_ms(),
                profile_id,
                vocab_id,
            ],
        )?;

        self.get(profile_id, vocab_id)
    }

    /// Удаляет запись с источниками, карточками и их `review_log` (каскад). Файлы медиа
    /// вызывающий чистит по [`Self::referenced_media`].
    ///
    /// # Errors
    ///
    /// `NotFound { entity: "vocab_entry" }`; `Sqlite`.
    pub fn remove(&self, profile_id: &str, vocab_id: i64) -> Result<(), StorageError> {
        let changed = self.conn.execute(
            "DELETE FROM vocab_entries WHERE profile_id = ?1 AND id = ?2",
            params![profile_id, vocab_id],
        )?;
        if changed == 0 {
            return Err(entry_not_found(vocab_id));
        }
        Ok(())
    }

    /// Имена медиа, на которые ссылаются записи профиля (для очистки `media/`).
    ///
    /// # Errors
    ///
    /// `Sqlite`.
    pub fn referenced_media(&self, profile_id: &str) -> Result<BTreeSet<String>, StorageError> {
        let mut stmt = self
            .conn
            .prepare("SELECT audio, image FROM vocab_entries WHERE profile_id = ?1")?;
        let mut rows = stmt.query([profile_id])?;
        let mut media = BTreeSet::new();
        while let Some(row) = rows.next()? {
            for index in 0..2 {
                let name: Option<String> = row.get(index)?;
                if let Some(name) = name
                    && !name.is_empty()
                {
                    media.insert(name);
                }
            }
        }
        Ok(media)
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
        if entries.is_empty() {
            return Ok(Vec::new());
        }

        let mut stmt = self.conn.prepare(
            "SELECT profile_id, origin_entry_id FROM vocab_entries \
             WHERE origin_course_id = ?1 AND user_edited = 0",
        )?;
        let mut rows = stmt.query([course_id])?;
        let mut targets = BTreeSet::new();
        while let Some(row) = rows.next()? {
            let profile_id: String = row.get(0)?;
            let origin_entry_id: String = row.get(1)?;
            for sync in entries {
                let new_id = sync.entry.id();
                if origin_entry_id == new_id
                    || sync
                        .entry
                        .aliases()
                        .iter()
                        .any(|alias| alias == &origin_entry_id)
                {
                    targets.insert((profile_id.clone(), new_id.to_owned()));
                }
            }
        }

        Ok(targets
            .into_iter()
            .map(|(profile_id, entry_id)| CourseSyncTarget {
                profile_id,
                entry_id,
            })
            .collect())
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
        // Имена медиа проверяются до любых изменений (ADR-32 п. 6).
        for sync in entries {
            validate_media(sync.media)?;
        }

        let tx = self.conn.unchecked_transaction()?;
        let now = clock.now_ms();
        let mut report = VocabSyncReport::default();

        // 1. Псевдонимы: источник и `origin` переименовываются в новый id. Если строка с новым
        //    id уже есть, `UPDATE OR IGNORE` оставляет старую, а DELETE убирает конфликт.
        for sync in entries {
            let entry_id = sync.entry.id();
            for alias in sync.entry.aliases() {
                if alias == entry_id {
                    continue;
                }
                let changed = tx.execute(
                    "UPDATE OR IGNORE vocab_sources SET entry_id = ?1 \
                     WHERE course_id = ?2 AND entry_id = ?3",
                    params![entry_id, course_id, alias],
                )?;
                report.renamed_sources = report
                    .renamed_sources
                    .saturating_add(u32::try_from(changed).unwrap_or(u32::MAX));
                tx.execute(
                    "DELETE FROM vocab_sources WHERE course_id = ?1 AND entry_id = ?2",
                    params![course_id, alias],
                )?;
                tx.execute(
                    "UPDATE vocab_entries SET origin_entry_id = ?1 \
                     WHERE origin_course_id = ?2 AND origin_entry_id = ?3",
                    params![entry_id, course_id, alias],
                )?;
            }
        }

        // 2. Данные записей, источник — этот элемент курса.
        for sync in entries {
            let snapshot = snapshot_entry(sync.entry);
            let data_json =
                serde_json::to_string(&snapshot).map_err(|err| StorageError::Corrupt {
                    table: "vocab_entries",
                    detail: format!("serialize: {err}"),
                })?;
            let headword = sync.headword;
            let lang = sync.entry.lang();
            let key = headword_key(headword);

            let current = {
                let mut stmt = tx.prepare(
                    "SELECT id, data_json, headword, lang, headword_key, audio, image, \
                     user_edited FROM vocab_entries \
                     WHERE origin_course_id = ?1 AND origin_entry_id = ?2 ORDER BY id",
                )?;
                let mut rows = stmt.query(params![course_id, sync.entry.id()])?;
                let mut current = Vec::new();
                while let Some(row) = rows.next()? {
                    current.push(SyncRow {
                        id: row.get("id")?,
                        data_json: row.get("data_json")?,
                        headword: row.get("headword")?,
                        lang: row.get("lang")?,
                        headword_key: row.get("headword_key")?,
                        audio: row.get("audio")?,
                        image: row.get("image")?,
                        user_edited: row.get::<_, i64>("user_edited")? != 0,
                    });
                }
                current
            };

            for row in current {
                if row.user_edited {
                    report.kept_edited = report.kept_edited.saturating_add(1);
                    continue;
                }
                if row.data_json == data_json
                    && row.headword == headword
                    && row.lang.as_deref() == lang
                    && row.headword_key == key
                    && row.audio.as_deref() == sync.media.audio
                    && row.image.as_deref() == sync.media.image
                {
                    continue;
                }
                tx.execute(
                    "UPDATE vocab_entries SET data_json = ?1, headword = ?2, lang = ?3, \
                     headword_key = ?4, audio = ?5, image = ?6, updated_at = ?7 WHERE id = ?8",
                    params![
                        data_json,
                        headword,
                        lang,
                        key,
                        sync.media.audio,
                        sync.media.image,
                        now,
                        row.id,
                    ],
                )?;
                report.updated = report.updated.saturating_add(1);
            }
        }

        tx.commit()?;
        Ok(report)
    }
}

/// Строка `vocab_entries`, которую может обновить [`Vocab::sync_from_course`].
struct SyncRow {
    id: i64,
    data_json: String,
    headword: String,
    lang: Option<String>,
    headword_key: String,
    audio: Option<String>,
    image: Option<String>,
    user_edited: bool,
}

/// Проверяет имена медиа из [`CourseEntryAdd::media`] (ADR-32 п. 6).
fn validate_media(media: EntryMedia<'_>) -> Result<(), StorageError> {
    for name in [media.audio, media.image].into_iter().flatten() {
        if !is_valid_media_name(name) {
            return Err(StorageError::InvalidVocabEntry {
                reason: "media_name",
            });
        }
    }
    Ok(())
}

/// Снимок элемента для `vocab_entries.data_json`: без `aliases`, `audio`, `image`.
fn snapshot_entry(entry: &LexiconEntry) -> LexiconEntry {
    let mut entry = entry.clone();
    match &mut entry {
        LexiconEntry::Word(word) => {
            word.aliases.clear();
            word.audio = None;
            word.image = None;
        }
        LexiconEntry::Phrase(phrase) => {
            phrase.aliases.clear();
            phrase.audio = None;
            phrase.image = None;
        }
        LexiconEntry::Term(term) => {
            term.aliases.clear();
            term.image = None;
        }
        LexiconEntry::Formula(formula) => formula.aliases.clear(),
        LexiconEntry::Constant(constant) => constant.aliases.clear(),
        LexiconEntry::Law(law) => law.aliases.clear(),
        LexiconEntry::Definition(definition) => definition.aliases.clear(),
    }
    entry
}

/// Строка `vocab_entries` в [`VocabEntry`]; `sources` заполняет вызывающий.
fn row_to_entry(row: &Row<'_>) -> Result<VocabEntry, StorageError> {
    let raw_kind: String = row.get("kind")?;
    let kind = parse_kind(&raw_kind).ok_or_else(|| StorageError::Corrupt {
        table: "vocab_entries",
        detail: format!("unknown kind {raw_kind:?}"),
    })?;
    let data_json: String = row.get("data_json")?;
    let data = parse_entry(&data_json)?;
    if data.kind() != kind {
        return Err(StorageError::Corrupt {
            table: "vocab_entries",
            detail: format!("kind {raw_kind:?} does not match data_json"),
        });
    }
    let origin_course_id: Option<String> = row.get("origin_course_id")?;
    let origin_entry_id: Option<String> = row.get("origin_entry_id")?;
    let origin = match (origin_course_id, origin_entry_id) {
        (Some(course_id), Some(entry_id)) => Some(VocabOrigin {
            course_id,
            entry_id,
        }),
        (None, None) => None,
        _ => {
            return Err(StorageError::Corrupt {
                table: "vocab_entries",
                detail: "origin_course_id and origin_entry_id disagree".to_owned(),
            });
        }
    };

    Ok(VocabEntry {
        id: row.get("id")?,
        profile_id: row.get("profile_id")?,
        kind,
        lang: row.get("lang")?,
        headword: row.get("headword")?,
        data,
        audio: row.get("audio")?,
        image: row.get("image")?,
        user_edited: row.get::<_, i64>("user_edited")? != 0,
        origin,
        sources: Vec::new(),
        added_at_ms: row.get("added_at")?,
        updated_at_ms: row.get("updated_at")?,
    })
}

/// Разбирает `vocab_entries.data_json`; битый JSON — `Corrupt`.
fn parse_entry(data_json: &str) -> Result<LexiconEntry, StorageError> {
    serde_json::from_str(data_json).map_err(|err| StorageError::Corrupt {
        table: "vocab_entries",
        detail: format!("data_json: {err}"),
    })
}

/// Источники одной записи профиля.
fn read_sources(
    stmt: &mut Statement<'_>,
    profile_id: &str,
    vocab_id: i64,
) -> Result<Vec<VocabSource>, StorageError> {
    let rows = stmt.query_map(params![profile_id, vocab_id], |row| {
        Ok(VocabSource {
            course_id: row.get(0)?,
            entry_id: row.get(1)?,
            lesson_id: row.get(2)?,
            added_at_ms: row.get(3)?,
        })
    })?;
    let mut sources = Vec::new();
    for row in rows {
        sources.push(row?);
    }
    Ok(sources)
}

fn entry_not_found(vocab_id: i64) -> StorageError {
    StorageError::NotFound {
        entity: "vocab_entry",
        id: vocab_id.to_string(),
    }
}

/// Значение `vocab_entries.kind`.
const fn kind_str(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Word => "word",
        EntryKind::Phrase => "phrase",
        EntryKind::Term => "term",
        EntryKind::Formula => "formula",
        EntryKind::Constant => "constant",
        EntryKind::Law => "law",
        EntryKind::Definition => "definition",
    }
}

/// Обратное к [`kind_str`]; неизвестное значение — `None`.
fn parse_kind(raw: &str) -> Option<EntryKind> {
    match raw {
        "word" => Some(EntryKind::Word),
        "phrase" => Some(EntryKind::Phrase),
        "term" => Some(EntryKind::Term),
        "formula" => Some(EntryKind::Formula),
        "constant" => Some(EntryKind::Constant),
        "law" => Some(EntryKind::Law),
        "definition" => Some(EntryKind::Definition),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use std::collections::BTreeMap;

    use mpt_core::clock::FixedClock;
    use mpt_core::model::profile::{NewProfile, UiLevel};
    use mpt_core::model::{LocalizedList, LocalizedText, TermEntry, WordEntry};
    use rusqlite::params;

    use super::*;
    use crate::Db;

    fn lt(value: &str) -> LocalizedText {
        BTreeMap::from([("ru".to_owned(), value.to_owned())])
    }

    fn word(id: &str, headword: &str, lang: &str, pos: Option<&str>) -> LexiconEntry {
        LexiconEntry::Word(WordEntry {
            id: id.to_owned(),
            lang: lang.to_owned(),
            headword: headword.to_owned(),
            pos: pos.map(str::to_owned),
            ipa: None,
            translations: LocalizedList::from([("ru".to_owned(), vec!["перевод".to_owned()])]),
            rules: Vec::new(),
            audio: Some("media/package-audio.m4a".to_owned()),
            image: Some("media/package-image.png".to_owned()),
            examples: Vec::new(),
            aliases: vec!["old-id".to_owned()],
            cards: None,
        })
    }

    fn term(id: &str, headword: &str) -> LexiconEntry {
        LexiconEntry::Term(TermEntry {
            id: id.to_owned(),
            headword: lt(headword),
            symbol: None,
            unit: None,
            definition: lt("определение"),
            image: Some("media/package-image.png".to_owned()),
            aliases: vec!["old-term".to_owned()],
            cards: None,
        })
    }

    fn create_profile(db: &Db, clock: &FixedClock, name: &str) -> String {
        db.profiles()
            .create(
                &NewProfile {
                    display_name: name.to_owned(),
                    avatar: "fox".to_owned(),
                    ui_level: UiLevel::Middle,
                },
                clock,
            )
            .expect("create profile")
            .id
    }

    fn hex(byte: char) -> String {
        byte.to_string().repeat(64)
    }

    fn media_name(byte: char, ext: &str) -> String {
        format!("{}.{ext}", hex(byte))
    }

    fn add(
        db: &Db,
        clock: &FixedClock,
        profile_id: &str,
        course_id: &str,
        entry: &LexiconEntry,
        headword: &str,
        media: EntryMedia<'_>,
    ) -> Result<VocabAdded, StorageError> {
        db.vocab().add_from_course(
            &CourseEntryAdd {
                profile_id,
                course_id,
                lesson_id: Some("lesson-1"),
                entry,
                headword,
                media,
            },
            clock,
        )
    }

    fn add_ok(
        db: &Db,
        clock: &FixedClock,
        profile_id: &str,
        course_id: &str,
        entry: &LexiconEntry,
        headword: &str,
    ) -> VocabAdded {
        add(
            db,
            clock,
            profile_id,
            course_id,
            entry,
            headword,
            EntryMedia::default(),
        )
        .expect("add vocabulary entry")
    }

    fn add_card(db: &Db, profile_id: &str, vocab_id: i64) -> i64 {
        db.raw_conn()
            .execute(
                "INSERT INTO cards (profile_id, vocab_id, template, due) \
                 VALUES (?1, ?2, 'recognize', 1000)",
                params![profile_id, vocab_id],
            )
            .expect("insert card");
        db.raw_conn().last_insert_rowid()
    }

    fn count(db: &Db, sql: &str) -> i64 {
        db.raw_conn()
            .query_row(sql, [], |row| row.get(0))
            .expect("count rows")
    }

    #[test]
    fn add_from_course_creates_snapshot_and_source() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        let audio = media_name('a', "m4a");
        let image = media_name('b', "png");

        let added = add(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("knight", "Knight", "en", None),
            "Knight",
            EntryMedia {
                audio: Some(&audio),
                image: Some(&image),
            },
        )
        .expect("add entry");

        assert_eq!(added.outcome, VocabAddOutcome::Created);
        let stored = db.vocab().get(&profile, added.vocab_id).expect("get");
        assert_eq!(stored.kind, EntryKind::Word);
        assert_eq!(stored.lang.as_deref(), Some("en"));
        assert_eq!(stored.headword, "Knight");
        assert_eq!(stored.audio.as_deref(), Some(audio.as_str()));
        assert_eq!(stored.image.as_deref(), Some(image.as_str()));
        assert!(!stored.user_edited);
        assert_eq!(stored.added_at_ms, 1_000);
        assert_eq!(stored.updated_at_ms, 1_000);
        assert_eq!(
            stored.origin,
            Some(VocabOrigin {
                course_id: "dev.test.a".to_owned(),
                entry_id: "knight".to_owned(),
            })
        );
        assert_eq!(
            stored.sources,
            vec![VocabSource {
                course_id: "dev.test.a".to_owned(),
                entry_id: "knight".to_owned(),
                lesson_id: Some("lesson-1".to_owned()),
                added_at_ms: 1_000,
            }]
        );

        let LexiconEntry::Word(data) = &stored.data else {
            panic!("word expected");
        };
        assert_eq!(data.headword, "Knight");
        assert!(data.aliases.is_empty());
        assert!(data.audio.is_none());
        assert!(data.image.is_none());
        let key: String = db
            .raw_conn()
            .query_row(
                "SELECT headword_key FROM vocab_entries WHERE id = ?1",
                [added.vocab_id],
                |row| row.get(0),
            )
            .expect("headword_key");
        assert_eq!(key, "knight");
    }

    #[test]
    fn add_from_course_returns_already_present_without_changes() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        let entry = word("knight", "Knight", "en", None);
        let first = add_ok(&db, &clock, &profile, "dev.test.a", &entry, "Knight");

        clock.set(2_000);
        let audio = media_name('c', "m4a");
        let again = add(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &entry,
            "Другое",
            EntryMedia {
                audio: Some(&audio),
                image: None,
            },
        )
        .expect("add again");

        assert_eq!(again.vocab_id, first.vocab_id);
        assert_eq!(again.outcome, VocabAddOutcome::AlreadyPresent);
        let stored = db.vocab().get(&profile, first.vocab_id).expect("get");
        assert_eq!(stored.headword, "Knight");
        assert!(stored.audio.is_none());
        assert_eq!(stored.sources.len(), 1);
        assert_eq!(stored.sources[0].added_at_ms, 1_000);
        assert_eq!(stored.updated_at_ms, 1_000);
        assert_eq!(db.vocab().list(&profile).expect("list").len(), 1);
    }

    #[test]
    fn add_from_course_merges_entry_from_another_course() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        let entry_a = word("knight", "Knight", "en", None);
        let first = add_ok(&db, &clock, &profile, "dev.test.a", &entry_a, "Knight");

        clock.set(2_000);
        let entry_b = word("knight-2", "knight", "en", None);
        let second = add_ok(&db, &clock, &profile, "dev.test.b", &entry_b, "knight");

        assert_eq!(second.vocab_id, first.vocab_id);
        assert_eq!(second.outcome, VocabAddOutcome::Merged);
        let stored = db.vocab().get(&profile, first.vocab_id).expect("get");
        assert_eq!(stored.headword, "Knight");
        assert_eq!(
            stored.origin,
            Some(VocabOrigin {
                course_id: "dev.test.a".to_owned(),
                entry_id: "knight".to_owned(),
            })
        );
        assert_eq!(stored.sources.len(), 2);
        assert_eq!(stored.sources[0].course_id, "dev.test.a");
        assert_eq!(stored.sources[0].added_at_ms, 1_000);
        assert_eq!(stored.sources[1].course_id, "dev.test.b");
        assert_eq!(stored.sources[1].added_at_ms, 2_000);
        assert_eq!(db.vocab().list(&profile).expect("list").len(), 1);
    }

    #[test]
    fn add_from_course_keeps_homonyms_of_one_course_separate() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");

        let first = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("lead-verb", "lead", "en", None),
            "lead",
        );
        let second = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("lead-metal", "lead", "en", None),
            " Lead ",
        );

        assert_eq!(first.outcome, VocabAddOutcome::Created);
        assert_eq!(second.outcome, VocabAddOutcome::Created);
        assert_ne!(first.vocab_id, second.vocab_id);
        assert_eq!(db.vocab().list(&profile).expect("list").len(), 2);
    }

    #[test]
    fn add_from_course_does_not_merge_different_parts_of_speech() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");

        let verb = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("lead-verb", "lead", "en", Some("verb")),
            "lead",
        );
        let noun = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.b",
            &word("lead-noun", "lead", "en", Some("noun")),
            "lead",
        );
        assert_eq!(verb.outcome, VocabAddOutcome::Created);
        assert_eq!(noun.outcome, VocabAddOutcome::Created);
        assert_ne!(verb.vocab_id, noun.vocab_id);

        // Совпадающая часть речи — ровно один кандидат, слияние.
        let same_pos = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.c",
            &word("lead-noun-2", "lead", "en", Some("noun")),
            "lead",
        );
        assert_eq!(same_pos.outcome, VocabAddOutcome::Merged);
        assert_eq!(same_pos.vocab_id, noun.vocab_id);
        let stored = db.vocab().get(&profile, noun.vocab_id).expect("get");
        assert_eq!(stored.sources.len(), 2);
        assert_eq!(db.vocab().list(&profile).expect("list").len(), 2);
    }

    #[test]
    fn add_from_course_creates_new_entry_when_two_candidates_match() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");

        let first = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("bank-1", "bank", "en", None),
            "bank",
        );
        let second = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("bank-2", "bank", "en", None),
            "bank",
        );
        let third = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.b",
            &word("bank-3", "bank", "en", None),
            "bank",
        );

        assert_eq!(first.outcome, VocabAddOutcome::Created);
        assert_eq!(second.outcome, VocabAddOutcome::Created);
        assert_eq!(third.outcome, VocabAddOutcome::Created);
        assert_eq!(db.vocab().list(&profile).expect("list").len(), 3);
    }

    #[test]
    fn add_from_course_compares_null_lang_of_terms() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");

        let first = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &term("fraction", "Дробь"),
            "Дробь",
        );
        let second = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.b",
            &term("frac", "дробь"),
            "дробь",
        );

        assert_eq!(first.outcome, VocabAddOutcome::Created);
        assert_eq!(second.outcome, VocabAddOutcome::Merged);
        assert_eq!(second.vocab_id, first.vocab_id);
        let stored = db.vocab().get(&profile, first.vocab_id).expect("get");
        assert_eq!(stored.lang, None);
        assert_eq!(stored.sources.len(), 2);
        assert_eq!(db.vocab().list(&profile).expect("list").len(), 1);
    }

    #[test]
    fn add_from_course_validates_profile_and_media_names() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        let entry = word("knight", "Knight", "en", None);

        let missing = add(
            &db,
            &clock,
            "missing-profile",
            "dev.test.a",
            &entry,
            "Knight",
            EntryMedia::default(),
        )
        .expect_err("profile must exist");
        assert!(matches!(
            missing,
            StorageError::NotFound {
                entity: "profile",
                ref id,
            } if id == "missing-profile"
        ));

        let bad_audio = add(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &entry,
            "Knight",
            EntryMedia {
                audio: Some("../x.m4a"),
                image: None,
            },
        )
        .expect_err("bad audio name");
        assert!(matches!(
            bad_audio,
            StorageError::InvalidVocabEntry {
                reason: "media_name"
            }
        ));

        let uppercase = format!("{}.png", hex('a').to_uppercase());
        let bad_image = add(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &entry,
            "Knight",
            EntryMedia {
                audio: None,
                image: Some(&uppercase),
            },
        )
        .expect_err("bad image name");
        assert!(matches!(
            bad_image,
            StorageError::InvalidVocabEntry {
                reason: "media_name"
            }
        ));

        assert!(db.vocab().list(&profile).expect("list").is_empty());
    }

    #[test]
    fn add_from_course_accepts_archived_profile() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        db.profiles().archive(&profile, &clock).expect("archive");

        let added = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("knight", "Knight", "en", None),
            "Knight",
        );
        assert_eq!(added.outcome, VocabAddOutcome::Created);
        assert_eq!(db.vocab().list(&profile).expect("list").len(), 1);
    }

    #[test]
    fn profile_isolation_is_enforced_in_all_methods() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let first_profile = create_profile(&db, &clock, "Аня");
        clock.advance(1);
        let second_profile = create_profile(&db, &clock, "Боря");
        let audio = media_name('a', "m4a");
        let entry = word("knight", "Knight", "en", None);

        let added = add(
            &db,
            &clock,
            &first_profile,
            "dev.test.a",
            &entry,
            "Knight",
            EntryMedia {
                audio: Some(&audio),
                image: None,
            },
        )
        .expect("add for first profile");

        assert_eq!(db.vocab().list(&second_profile).expect("list"), Vec::new());
        assert!(matches!(
            db.vocab().get(&second_profile, added.vocab_id),
            Err(StorageError::NotFound {
                entity: "vocab_entry",
                ..
            })
        ));
        assert!(matches!(
            db.vocab().edit(
                &second_profile,
                added.vocab_id,
                &VocabEdit {
                    data: &entry,
                    headword: "Knight",
                },
                &clock,
            ),
            Err(StorageError::NotFound {
                entity: "vocab_entry",
                ..
            })
        ));
        assert!(matches!(
            db.vocab().remove(&second_profile, added.vocab_id),
            Err(StorageError::NotFound {
                entity: "vocab_entry",
                ..
            })
        ));
        assert!(
            db.vocab()
                .referenced_media(&second_profile)
                .expect("media")
                .is_empty()
        );

        let own = add(
            &db,
            &clock,
            &second_profile,
            "dev.test.a",
            &entry,
            "Knight",
            EntryMedia::default(),
        )
        .expect("add for second profile");
        assert_eq!(own.outcome, VocabAddOutcome::Created);
        assert_ne!(own.vocab_id, added.vocab_id);
        assert_eq!(db.vocab().list(&first_profile).expect("list").len(), 1);
        assert_eq!(db.vocab().list(&second_profile).expect("list").len(), 1);
    }

    #[test]
    fn edit_updates_snapshot_and_marks_user_edited() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        let audio = media_name('a', "m4a");
        let added = add(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("knight", "Knight", "en", None),
            "Knight",
            EntryMedia {
                audio: Some(&audio),
                image: None,
            },
        )
        .expect("add");

        clock.set(2_000);
        let edited_data = word("knight", "Knight", "de", None);
        let edited = db
            .vocab()
            .edit(
                &profile,
                added.vocab_id,
                &VocabEdit {
                    data: &edited_data,
                    headword: "Knight!",
                },
                &clock,
            )
            .expect("edit");

        assert_eq!(edited.headword, "Knight!");
        assert_eq!(edited.lang.as_deref(), Some("de"));
        assert!(edited.user_edited);
        assert_eq!(edited.added_at_ms, 1_000);
        assert_eq!(edited.updated_at_ms, 2_000);
        assert_eq!(edited.audio.as_deref(), Some(audio.as_str()));
        assert_eq!(edited.origin, added_origin("dev.test.a"));
        assert_eq!(edited.sources.len(), 1);
        let LexiconEntry::Word(data) = &edited.data else {
            panic!("word expected");
        };
        assert_eq!(data.lang, "de");
        assert!(data.aliases.is_empty());
        assert!(data.audio.is_none());
        assert!(data.image.is_none());
        let key: String = db
            .raw_conn()
            .query_row(
                "SELECT headword_key FROM vocab_entries WHERE id = ?1",
                [added.vocab_id],
                |row| row.get(0),
            )
            .expect("headword_key");
        assert_eq!(key, "knight!");
    }

    #[test]
    fn edit_rejects_kind_mismatch_and_empty_headword() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        let entry = word("knight", "Knight", "en", None);
        let added = add_ok(&db, &clock, &profile, "dev.test.a", &entry, "Knight");

        clock.set(2_000);
        let mismatch = db
            .vocab()
            .edit(
                &profile,
                added.vocab_id,
                &VocabEdit {
                    data: &term("knight", "Knight"),
                    headword: "Knight",
                },
                &clock,
            )
            .expect_err("kind mismatch");
        assert!(matches!(
            mismatch,
            StorageError::InvalidVocabEntry {
                reason: "kind_mismatch"
            }
        ));

        let empty = db
            .vocab()
            .edit(
                &profile,
                added.vocab_id,
                &VocabEdit {
                    data: &entry,
                    headword: " \t ",
                },
                &clock,
            )
            .expect_err("empty headword");
        assert!(matches!(
            empty,
            StorageError::InvalidVocabEntry {
                reason: "empty_headword"
            }
        ));

        let stored = db.vocab().get(&profile, added.vocab_id).expect("get");
        assert!(!stored.user_edited);
        assert_eq!(stored.headword, "Knight");
        assert_eq!(stored.updated_at_ms, 1_000);
    }

    #[test]
    fn remove_cascades_sources_cards_and_review_log() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        let audio = media_name('a', "m4a");
        let added = add(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("knight", "Knight", "en", None),
            "Knight",
            EntryMedia {
                audio: Some(&audio),
                image: None,
            },
        )
        .expect("add");
        let card_id = add_card(&db, &profile, added.vocab_id);
        db.raw_conn()
            .execute(
                "INSERT INTO review_log (card_id, ts, rating, elapsed_days, outcome_json) \
                 VALUES (?1, 2_000, 3, 0.5, '{}')",
                [card_id],
            )
            .expect("insert review");

        db.vocab()
            .remove(&profile, added.vocab_id)
            .expect("remove entry");

        assert_eq!(count(&db, "SELECT COUNT(*) FROM vocab_entries"), 0);
        assert_eq!(count(&db, "SELECT COUNT(*) FROM vocab_sources"), 0);
        assert_eq!(count(&db, "SELECT COUNT(*) FROM cards"), 0);
        assert_eq!(count(&db, "SELECT COUNT(*) FROM review_log"), 0);
        assert!(
            db.vocab()
                .referenced_media(&profile)
                .expect("media")
                .is_empty()
        );
        assert!(matches!(
            db.vocab().get(&profile, added.vocab_id),
            Err(StorageError::NotFound {
                entity: "vocab_entry",
                ..
            })
        ));
        assert!(matches!(
            db.vocab().remove(&profile, added.vocab_id),
            Err(StorageError::NotFound {
                entity: "vocab_entry",
                ..
            })
        ));
    }

    #[test]
    fn referenced_media_returns_only_non_empty_names_of_profile() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        clock.advance(1);
        let other = create_profile(&db, &clock, "Боря");
        let audio = media_name('a', "m4a");
        let image = media_name('b', "png");

        let first = add(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("knight", "Knight", "en", None),
            "Knight",
            EntryMedia {
                audio: Some(&audio),
                image: Some(&image),
            },
        )
        .expect("first");
        add(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("castle", "Castle", "en", None),
            "Castle",
            EntryMedia {
                audio: Some(&audio),
                image: None,
            },
        )
        .expect("second");

        let referenced = db.vocab().referenced_media(&profile).expect("media");
        assert_eq!(referenced, BTreeSet::from([audio.clone(), image.clone()]));

        db.raw_conn()
            .execute(
                "UPDATE vocab_entries SET image = '' WHERE id = ?1",
                [first.vocab_id],
            )
            .expect("clear image");
        let referenced = db.vocab().referenced_media(&profile).expect("media");
        assert_eq!(referenced, BTreeSet::from([audio]));

        assert!(
            db.vocab()
                .referenced_media(&other)
                .expect("other media")
                .is_empty()
        );
    }

    #[test]
    fn list_orders_entries_by_added_at_then_id() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");

        let first = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("a", "a", "en", None),
            "a",
        );
        clock.set(2_000);
        let second = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("b", "b", "en", None),
            "b",
        );
        clock.set(3_000);
        let third = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("c", "c", "en", None),
            "c",
        );

        db.raw_conn()
            .execute(
                "UPDATE vocab_entries SET added_at = 4_000 WHERE id = ?1",
                [first.vocab_id],
            )
            .expect("move added_at");

        let ids: Vec<i64> = db
            .vocab()
            .list(&profile)
            .expect("list")
            .into_iter()
            .map(|entry| entry.id)
            .collect();
        assert_eq!(ids, vec![second.vocab_id, third.vocab_id, first.vocab_id]);
    }

    #[test]
    fn kind_mismatch_with_data_json_reports_corrupt() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        let added = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("knight", "Knight", "en", None),
            "Knight",
        );
        db.raw_conn()
            .execute(
                "UPDATE vocab_entries SET kind = 'phrase' WHERE id = ?1",
                [added.vocab_id],
            )
            .expect("corrupt kind");

        assert!(matches!(
            db.vocab().list(&profile),
            Err(StorageError::Corrupt {
                table: "vocab_entries",
                ..
            })
        ));
        assert!(matches!(
            db.vocab().get(&profile, added.vocab_id),
            Err(StorageError::Corrupt {
                table: "vocab_entries",
                ..
            })
        ));
    }

    #[test]
    fn corrupt_data_json_reports_corrupt() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        let added = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("knight", "Knight", "en", None),
            "Knight",
        );
        db.raw_conn()
            .execute(
                "UPDATE vocab_entries SET data_json = 'not json' WHERE id = ?1",
                [added.vocab_id],
            )
            .expect("corrupt data");

        assert!(matches!(
            db.vocab().list(&profile),
            Err(StorageError::Corrupt {
                table: "vocab_entries",
                ..
            })
        ));
        assert!(matches!(
            db.vocab().get(&profile, added.vocab_id),
            Err(StorageError::Corrupt {
                table: "vocab_entries",
                ..
            })
        ));
    }

    fn translated(mut entry: LexiconEntry, ru: &[&str]) -> LexiconEntry {
        if let LexiconEntry::Word(word) = &mut entry {
            word.translations = LocalizedList::from([(
                "ru".to_owned(),
                ru.iter().map(|value| (*value).to_owned()).collect(),
            )]);
        }
        entry
    }

    fn aliased(mut entry: LexiconEntry, aliases: &[&str]) -> LexiconEntry {
        let aliases: Vec<String> = aliases.iter().map(|alias| (*alias).to_owned()).collect();
        match &mut entry {
            LexiconEntry::Word(word) => word.aliases = aliases,
            LexiconEntry::Phrase(phrase) => phrase.aliases = aliases,
            LexiconEntry::Term(term) => term.aliases = aliases,
            LexiconEntry::Formula(formula) => formula.aliases = aliases,
            LexiconEntry::Constant(constant) => constant.aliases = aliases,
            LexiconEntry::Law(law) => law.aliases = aliases,
            LexiconEntry::Definition(definition) => definition.aliases = aliases,
        }
        entry
    }

    fn sync<'a>(
        entry: &'a LexiconEntry,
        headword: &'a str,
        media: EntryMedia<'a>,
    ) -> CourseEntrySync<'a> {
        CourseEntrySync {
            entry,
            headword,
            media,
        }
    }

    #[test]
    fn sync_updates_unedited_entry_data_headword_and_media() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        let old_audio = media_name('a', "m4a");
        let old_image = media_name('b', "png");
        let added = add(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("knight", "Knight", "en", None),
            "Knight",
            EntryMedia {
                audio: Some(&old_audio),
                image: Some(&old_image),
            },
        )
        .expect("add");
        assert_eq!(added.outcome, VocabAddOutcome::Created);

        clock.set(2_000);
        let new_audio = media_name('c', "m4a");
        let new_image = media_name('d', "png");
        let updated_entry =
            translated(word("knight", "Knight!", "en", None), &["рыцарь", "конник"]);
        let report = db
            .vocab()
            .sync_from_course(
                "dev.test.a",
                &[sync(
                    &updated_entry,
                    "Knight!",
                    EntryMedia {
                        audio: Some(&new_audio),
                        image: Some(&new_image),
                    },
                )],
                &clock,
            )
            .expect("sync");

        assert_eq!(
            report,
            VocabSyncReport {
                updated: 1,
                kept_edited: 0,
                renamed_sources: 0,
            }
        );
        let stored = db.vocab().get(&profile, added.vocab_id).expect("get");
        assert_eq!(stored.headword, "Knight!");
        assert_eq!(stored.updated_at_ms, 2_000);
        assert_eq!(stored.added_at_ms, 1_000);
        assert_eq!(stored.audio.as_deref(), Some(new_audio.as_str()));
        assert_eq!(stored.image.as_deref(), Some(new_image.as_str()));
        assert!(!stored.user_edited);
        assert_eq!(stored.origin, added_origin("dev.test.a"));
        assert_eq!(stored.sources.len(), 1);
        let LexiconEntry::Word(data) = &stored.data else {
            panic!("word expected");
        };
        assert_eq!(data.headword, "Knight!");
        assert_eq!(
            data.translations.get("ru").expect("ru translations"),
            &vec!["рыцарь".to_owned(), "конник".to_owned()]
        );
        let key: String = db
            .raw_conn()
            .query_row(
                "SELECT headword_key FROM vocab_entries WHERE id = ?1",
                [added.vocab_id],
                |row| row.get(0),
            )
            .expect("headword_key");
        assert_eq!(key, "knight!");
    }

    #[test]
    fn sync_keeps_entry_edited_by_student() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        let old_audio = media_name('a', "m4a");
        let added = add(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("knight", "Knight", "en", None),
            "Knight",
            EntryMedia {
                audio: Some(&old_audio),
                image: None,
            },
        )
        .expect("add");

        clock.set(2_000);
        let edited = translated(word("knight", "Knight", "en", None), &["мой рыцарь"]);
        db.vocab()
            .edit(
                &profile,
                added.vocab_id,
                &VocabEdit {
                    data: &edited,
                    headword: "Мой рыцарь",
                },
                &clock,
            )
            .expect("edit");

        clock.set(3_000);
        let new_audio = media_name('c', "m4a");
        let updated_entry = translated(word("knight", "Knight", "en", None), &["конник"]);
        let report = db
            .vocab()
            .sync_from_course(
                "dev.test.a",
                &[sync(
                    &updated_entry,
                    "Knight",
                    EntryMedia {
                        audio: Some(&new_audio),
                        image: None,
                    },
                )],
                &clock,
            )
            .expect("sync");

        assert_eq!(
            report,
            VocabSyncReport {
                updated: 0,
                kept_edited: 1,
                renamed_sources: 0,
            }
        );
        let stored = db.vocab().get(&profile, added.vocab_id).expect("get");
        assert_eq!(stored.headword, "Мой рыцарь");
        assert_eq!(stored.updated_at_ms, 2_000, "student edit timestamp kept");
        assert_eq!(stored.audio.as_deref(), Some(old_audio.as_str()));
        assert!(stored.user_edited);
        assert!(
            db.vocab()
                .course_sync_targets(
                    "dev.test.a",
                    &[sync(&updated_entry, "Knight", EntryMedia::default())]
                )
                .expect("targets")
                .is_empty(),
            "edited records are not sync targets"
        );
        let LexiconEntry::Word(data) = &stored.data else {
            panic!("word expected");
        };
        assert_eq!(
            data.translations.get("ru").expect("ru translations"),
            &vec!["мой рыцарь".to_owned()]
        );
    }

    #[test]
    fn repeated_sync_with_same_data_does_not_touch_updated_at() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        let added = add(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("knight", "Knight", "en", None),
            "Knight",
            EntryMedia::default(),
        )
        .expect("add");

        clock.set(2_000);
        let new_audio = media_name('c', "m4a");
        let updated_entry = translated(word("knight", "Knight", "en", None), &["конник"]);
        let first = db
            .vocab()
            .sync_from_course(
                "dev.test.a",
                &[sync(
                    &updated_entry,
                    "Knight",
                    EntryMedia {
                        audio: Some(&new_audio),
                        image: None,
                    },
                )],
                &clock,
            )
            .expect("first sync");
        assert_eq!(first.updated, 1);

        clock.set(3_000);
        let second = db
            .vocab()
            .sync_from_course(
                "dev.test.a",
                &[sync(
                    &updated_entry,
                    "Knight",
                    EntryMedia {
                        audio: Some(&new_audio),
                        image: None,
                    },
                )],
                &clock,
            )
            .expect("second sync");

        assert_eq!(
            second,
            VocabSyncReport {
                updated: 0,
                kept_edited: 0,
                renamed_sources: 0,
            }
        );
        let stored = db.vocab().get(&profile, added.vocab_id).expect("get");
        assert_eq!(stored.updated_at_ms, 2_000);
        assert_eq!(stored.audio.as_deref(), Some(new_audio.as_str()));
    }

    #[test]
    fn sync_alias_renames_source_and_origin() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        let old_audio = media_name('a', "m4a");
        let added = add(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("knight", "Knight", "en", None),
            "Knight",
            EntryMedia {
                audio: Some(&old_audio),
                image: None,
            },
        )
        .expect("add");

        clock.set(2_000);
        let new_audio = media_name('c', "m4a");
        let renamed = aliased(
            translated(word("knight-noun", "Knight", "en", None), &["конник"]),
            &["knight"],
        );
        let report = db
            .vocab()
            .sync_from_course(
                "dev.test.a",
                &[sync(
                    &renamed,
                    "Knight",
                    EntryMedia {
                        audio: Some(&new_audio),
                        image: None,
                    },
                )],
                &clock,
            )
            .expect("sync");

        assert_eq!(
            report,
            VocabSyncReport {
                updated: 1,
                kept_edited: 0,
                renamed_sources: 1,
            }
        );
        let stored = db.vocab().get(&profile, added.vocab_id).expect("get");
        assert_eq!(
            stored.origin,
            Some(VocabOrigin {
                course_id: "dev.test.a".to_owned(),
                entry_id: "knight-noun".to_owned(),
            })
        );
        assert_eq!(stored.sources.len(), 1);
        assert_eq!(stored.sources[0].entry_id, "knight-noun");
        assert_eq!(stored.sources[0].lesson_id.as_deref(), Some("lesson-1"));
        assert_eq!(stored.sources[0].added_at_ms, 1_000);
        assert_eq!(stored.audio.as_deref(), Some(new_audio.as_str()));
        assert_eq!(
            db.vocab()
                .course_sync_targets(
                    "dev.test.a",
                    &[sync(&renamed, "Knight", EntryMedia::default())]
                )
                .expect("targets"),
            vec![CourseSyncTarget {
                profile_id: profile.clone(),
                entry_id: "knight-noun".to_owned(),
            }]
        );
    }

    #[test]
    fn sync_alias_conflict_deletes_old_source_and_keeps_new() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        let old = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("knight", "Knight", "en", None),
            "Knight",
        );
        clock.set(2_000);
        let new_entry = aliased(word("knight-noun", "Knight", "en", None), &["knight"]);
        let new = add_ok(&db, &clock, &profile, "dev.test.a", &new_entry, "Knight");

        clock.set(3_000);
        let report = db
            .vocab()
            .sync_from_course(
                "dev.test.a",
                &[sync(&new_entry, "Knight", EntryMedia::default())],
                &clock,
            )
            .expect("sync");

        assert_eq!(report.renamed_sources, 0, "conflicting old row is deleted");
        let count: i64 = db
            .raw_conn()
            .query_row(
                "SELECT COUNT(*) FROM vocab_sources \
                 WHERE course_id = 'dev.test.a' AND entry_id = 'knight'",
                [],
                |row| row.get(0),
            )
            .expect("count old sources");
        assert_eq!(count, 0);
        let old_stored = db.vocab().get(&profile, old.vocab_id).expect("old entry");
        assert!(old_stored.sources.is_empty());
        assert_eq!(
            old_stored.origin,
            Some(VocabOrigin {
                course_id: "dev.test.a".to_owned(),
                entry_id: "knight-noun".to_owned(),
            })
        );
        let new_stored = db.vocab().get(&profile, new.vocab_id).expect("new entry");
        assert_eq!(new_stored.sources.len(), 1);
        assert_eq!(new_stored.sources[0].entry_id, "knight-noun");
    }

    #[test]
    fn sync_leaves_missing_entries_and_other_courses_untouched() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        let audio = media_name('a', "m4a");
        let knight = add(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("knight", "Knight", "en", None),
            "Knight",
            EntryMedia {
                audio: Some(&audio),
                image: None,
            },
        )
        .expect("add knight");
        clock.set(1_500);
        let castle = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("castle", "Castle", "en", None),
            "Castle",
        );
        clock.set(1_600);
        let other = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.b",
            &word("knight", "Knight B", "en", None),
            "Knight B",
        );

        clock.set(2_000);
        let castle_v2 = translated(word("castle", "Castle", "en", None), &["замок"]);
        let report = db
            .vocab()
            .sync_from_course(
                "dev.test.a",
                &[sync(&castle_v2, "Castle", EntryMedia::default())],
                &clock,
            )
            .expect("sync");

        assert_eq!(report.updated, 1);
        let knight_stored = db.vocab().get(&profile, knight.vocab_id).expect("knight");
        assert_eq!(knight_stored.updated_at_ms, 1_000);
        assert_eq!(knight_stored.audio.as_deref(), Some(audio.as_str()));
        let other_stored = db.vocab().get(&profile, other.vocab_id).expect("other");
        assert_eq!(other_stored.updated_at_ms, 1_600);
        assert_eq!(
            other_stored.origin,
            Some(VocabOrigin {
                course_id: "dev.test.b".to_owned(),
                entry_id: "knight".to_owned(),
            })
        );
        let castle_stored = db.vocab().get(&profile, castle.vocab_id).expect("castle");
        assert_eq!(castle_stored.updated_at_ms, 2_000);
    }

    #[test]
    fn sync_does_not_change_record_merged_from_another_course() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        let first = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("knight", "Knight", "en", None),
            "Knight",
        );
        clock.set(2_000);
        let merged = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.b",
            &word("knight", "Knight", "en", None),
            "Knight",
        );
        assert_eq!(merged.outcome, VocabAddOutcome::Merged);
        assert_eq!(merged.vocab_id, first.vocab_id);

        clock.set(3_000);
        let course_b_entry = translated(word("knight", "Knight", "en", None), &["рыцарь B"]);
        let report = db
            .vocab()
            .sync_from_course(
                "dev.test.b",
                &[sync(&course_b_entry, "Knight", EntryMedia::default())],
                &clock,
            )
            .expect("sync");

        assert_eq!(
            report,
            VocabSyncReport {
                updated: 0,
                kept_edited: 0,
                renamed_sources: 0,
            }
        );
        let stored = db.vocab().get(&profile, first.vocab_id).expect("get");
        assert_eq!(stored.updated_at_ms, 1_000);
        assert_eq!(stored.origin, added_origin("dev.test.a"));
        let LexiconEntry::Word(data) = &stored.data else {
            panic!("word expected");
        };
        assert_eq!(
            data.translations.get("ru").expect("ru translations"),
            &vec!["перевод".to_owned()]
        );
        assert_eq!(stored.sources.len(), 2);
    }

    #[test]
    fn sync_rejects_invalid_media_before_changing_entries() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let profile = create_profile(&db, &clock, "Аня");
        let knight = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("knight", "Knight", "en", None),
            "Knight",
        );
        clock.set(1_500);
        let cat = add_ok(
            &db,
            &clock,
            &profile,
            "dev.test.a",
            &word("cat", "Cat", "en", None),
            "Cat",
        );

        clock.set(2_000);
        let cat_v2 = translated(word("cat", "Cat", "en", None), &["котик"]);
        let knight_v2 = translated(word("knight", "Knight", "en", None), &["конник"]);
        let err = db
            .vocab()
            .sync_from_course(
                "dev.test.a",
                &[
                    sync(&cat_v2, "Cat", EntryMedia::default()),
                    sync(
                        &knight_v2,
                        "Knight",
                        EntryMedia {
                            audio: Some("bad.m4a"),
                            image: None,
                        },
                    ),
                ],
                &clock,
            )
            .expect_err("invalid media must fail");

        assert!(matches!(
            err,
            StorageError::InvalidVocabEntry {
                reason: "media_name"
            }
        ));
        for (vocab_id, expected_headword, expected_updated_at) in [
            (cat.vocab_id, "Cat", 1_500),
            (knight.vocab_id, "Knight", 1_000),
        ] {
            let stored = db.vocab().get(&profile, vocab_id).expect("get");
            assert_eq!(stored.headword, expected_headword);
            assert_eq!(stored.updated_at_ms, expected_updated_at);
        }
    }

    #[test]
    fn course_sync_targets_are_unedited_sorted_and_deduplicated() {
        let db = Db::open_in_memory().expect("open db");
        let clock = FixedClock::new(1_000);
        let first = create_profile(&db, &clock, "Аня");
        clock.advance(1);
        let second = create_profile(&db, &clock, "Боря");
        for profile in [&first, &second] {
            add_ok(
                &db,
                &clock,
                profile,
                "dev.test.a",
                &word("knight", "Knight", "en", None),
                "Knight",
            );
        }
        let edited = add_ok(
            &db,
            &clock,
            &first,
            "dev.test.a",
            &word("castle", "Castle", "en", None),
            "Castle",
        );
        db.vocab()
            .edit(
                &first,
                edited.vocab_id,
                &VocabEdit {
                    data: &word("castle", "Castle", "en", None),
                    headword: "Castle",
                },
                &clock,
            )
            .expect("edit");
        add_ok(
            &db,
            &clock,
            &first,
            "dev.test.b",
            &word("knight", "Knight B", "en", None),
            "Knight B",
        );

        let renamed = aliased(word("knight-noun", "Knight", "en", None), &["knight"]);
        let targets = db
            .vocab()
            .course_sync_targets(
                "dev.test.a",
                &[
                    sync(&renamed, "Knight", EntryMedia::default()),
                    sync(&renamed, "Knight", EntryMedia::default()),
                ],
            )
            .expect("targets");

        assert_eq!(
            targets,
            vec![
                CourseSyncTarget {
                    profile_id: first.clone(),
                    entry_id: "knight-noun".to_owned(),
                },
                CourseSyncTarget {
                    profile_id: second.clone(),
                    entry_id: "knight-noun".to_owned(),
                },
            ]
        );
    }

    fn added_origin(course_id: &str) -> Option<VocabOrigin> {
        Some(VocabOrigin {
            course_id: course_id.to_owned(),
            entry_id: "knight".to_owned(),
        })
    }
}
