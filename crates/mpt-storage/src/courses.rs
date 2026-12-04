//! Репозиторий курсов (таблицы `courses`, `lessons`, `content_items`, `item_aliases`; прогресс
//! `vocab`/`cards` при обновлении и удалении). Правила — `docs/03_DATA_MODEL.md`, ADR-18,
//! ADR-31 п. 8–9.

use std::collections::BTreeMap;

use mpt_core::clock::Clock;
use mpt_core::model::{
    CompiledLexicon, CourseStatus, EntryKind, InstalledCourse, LessonProgressStatus, LexiconEntry,
    LocalizedText, Manifest,
};
use rusqlite::{Connection, Row, params, params_from_iter};

use crate::error::StorageError;

/// Колонки, из которых собирается [`InstalledCourse`]; манифест — источник истины.
const COURSE_COLUMNS: &str = "manifest_json, install_path, status, installed_at, updated_at";

/// Что записать при установке или обновлении. Данные уже проверены импортёром.
#[derive(Debug, Clone, Copy)]
pub struct CourseInstall<'a> {
    /// Манифест новой версии.
    pub manifest: &'a Manifest,
    /// Словарь новой версии.
    pub lexicon: &'a CompiledLexicon,
    /// Абсолютный путь каталога версии (`ActivatedInstall::path`, строкой).
    pub install_path: &'a str,
}

/// Итог [`Courses::install`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallReport {
    /// Строка курса до транзакции (`None` — курса не было).
    pub previous: Option<InstalledCourse>,
    /// Строка курса после транзакции.
    pub course: InstalledCourse,
    /// Элементы, ставшие `retired` в этой транзакции (были `active`).
    pub retired_items: u32,
    /// Уроки, ставшие `retired` в этой транзакции (были `active`).
    pub retired_lessons: u32,
    /// Псевдонимы, по которым перенесён прогресс (`vocab`/`cards` перепривязаны).
    pub aliased_items: u32,
}

/// Операции над курсами. Получается через `Db::courses()`.
#[derive(Debug, Clone, Copy)]
pub struct Courses<'c> {
    conn: &'c Connection,
}

impl<'c> Courses<'c> {
    pub(crate) const fn new(conn: &'c Connection) -> Self {
        Self { conn }
    }

    /// Установленные курсы (`status = 'installed'`), по `installed_at`, затем `id`.
    ///
    /// # Errors
    ///
    /// `Sqlite`; `Corrupt` — `manifest_json` не разбирается строго или неизвестный `status`.
    pub fn list(&self) -> Result<Vec<InstalledCourse>, StorageError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {COURSE_COLUMNS} FROM courses \
             WHERE status = 'installed' ORDER BY installed_at, id"
        ))?;
        let mut rows = stmt.query([])?;
        let mut courses = Vec::new();
        while let Some(row) = rows.next()? {
            courses.push(row_to_course(row)?);
        }
        Ok(courses)
    }

    /// Курс в любом статусе; нет строки — `Ok(None)`.
    ///
    /// # Errors
    ///
    /// `Sqlite`, `Corrupt`.
    pub fn get(&self, id: &str) -> Result<Option<InstalledCourse>, StorageError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {COURSE_COLUMNS} FROM courses WHERE id = ?1"
        ))?;
        let mut rows = stmt.query([id])?;
        match rows.next()? {
            Some(row) => Ok(Some(row_to_course(row)?)),
            None => Ok(None),
        }
    }

    /// Устанавливает, обновляет или восстанавливает курс одной транзакцией (ADR-31 п. 8).
    /// При любой ошибке БД не меняется.
    ///
    /// # Errors
    ///
    /// `Sqlite`; `Corrupt` при битой существующей строке.
    pub fn install(
        &self,
        install: &CourseInstall<'_>,
        clock: &dyn Clock,
    ) -> Result<InstallReport, StorageError> {
        let tx = self.conn.unchecked_transaction()?;
        let manifest = install.manifest;
        let course_id = manifest.id.as_str();
        let now = clock.now_ms();

        // 1. Строка до установки — внутри транзакции, чтобы отчёт и откат были согласованы.
        let previous = self.get(course_id)?;

        // 2. Строка курса: `installed_at` не трогаем при обновлении.
        {
            let title_json = serialize(serde_json::to_string(&manifest.title), "courses")?;
            let manifest_json = serialize(serde_json::to_string(manifest), "courses")?;
            tx.execute(
                "INSERT INTO courses (id, version, format_version, title_json, subject, \
                 content_lang, content_hash, install_path, manifest_json, status, installed_at, \
                 updated_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'installed', ?10, ?10) \
                 ON CONFLICT(id) DO UPDATE SET \
                 version = excluded.version, \
                 format_version = excluded.format_version, \
                 title_json = excluded.title_json, \
                 subject = excluded.subject, \
                 content_lang = excluded.content_lang, \
                 content_hash = excluded.content_hash, \
                 install_path = excluded.install_path, \
                 manifest_json = excluded.manifest_json, \
                 status = 'installed', \
                 updated_at = excluded.updated_at",
                params![
                    course_id,
                    manifest.version,
                    i64::from(manifest.format_version),
                    title_json,
                    manifest.subject,
                    manifest.content_lang,
                    manifest.content_hash,
                    install.install_path,
                    manifest_json,
                    now,
                ],
            )?;
        }

        // 3. Уроки манифеста — `ord` по порядку; прочие активные уроки курса — `retired`.
        let retired_lessons = {
            let mut upsert = tx.prepare(
                "INSERT INTO lessons (course_id, id, ord, title_json, file, status) \
                 VALUES (?1, ?2, ?3, ?4, ?5, 'active') \
                 ON CONFLICT(course_id, id) DO UPDATE SET \
                 ord = excluded.ord, \
                 title_json = excluded.title_json, \
                 file = excluded.file, \
                 status = 'active'",
            )?;
            for (ord, lesson) in manifest.lessons.iter().enumerate() {
                let title_json = serialize(serde_json::to_string(&lesson.title), "lessons")?;
                upsert.execute(params![
                    course_id,
                    lesson.id,
                    ord as i64,
                    title_json,
                    lesson.file
                ])?;
            }
            drop(upsert);

            let ids: Vec<&str> = manifest
                .lessons
                .iter()
                .map(|lesson| lesson.id.as_str())
                .collect();
            retire_missing(&tx, "lessons", "id", course_id, &ids)?
        };

        // 4. Элементы словаря — upsert по `uid`; прочие активные элементы — `retired`.
        let retired_items = {
            let mut upsert = tx.prepare(
                "INSERT INTO content_items \
                 (uid, course_id, entry_id, kind, lang, headword, data_json, status) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'active') \
                 ON CONFLICT(uid) DO UPDATE SET \
                 course_id = excluded.course_id, \
                 entry_id = excluded.entry_id, \
                 kind = excluded.kind, \
                 lang = excluded.lang, \
                 headword = excluded.headword, \
                 data_json = excluded.data_json, \
                 status = 'active'",
            )?;
            for entry in &install.lexicon.entries {
                let uid = format!("{course_id}/{}", entry.id());
                let data_json = serialize(serde_json::to_string(entry), "content_items")?;
                upsert.execute(params![
                    uid,
                    course_id,
                    entry.id(),
                    kind_str(entry.kind()),
                    entry_lang(entry),
                    entry_headword(entry, manifest),
                    data_json,
                ])?;
            }
            drop(upsert);

            let uids: Vec<String> = install
                .lexicon
                .entries
                .iter()
                .map(|entry| format!("{course_id}/{}", entry.id()))
                .collect();
            let ids: Vec<&str> = uids.iter().map(String::as_str).collect();
            retire_missing(&tx, "content_items", "uid", course_id, &ids)?
        };

        // 5. Псевдонимы: прогресс переезжает на новый uid, старые ссылки перенаправляются.
        let aliased_items = {
            let mut vocab =
                tx.prepare("UPDATE OR IGNORE vocab SET item_uid = ?1 WHERE item_uid = ?2")?;
            let mut cards =
                tx.prepare("UPDATE OR IGNORE cards SET item_uid = ?1 WHERE item_uid = ?2")?;
            let mut alias = tx.prepare(
                "INSERT INTO item_aliases (old_uid, new_uid) VALUES (?1, ?2) \
                 ON CONFLICT(old_uid) DO UPDATE SET new_uid = excluded.new_uid",
            )?;
            let mut redirect =
                tx.prepare("UPDATE item_aliases SET new_uid = ?1 WHERE new_uid = ?2")?;

            let mut aliased_items = 0_u32;
            for entry in &install.lexicon.entries {
                let new_uid = format!("{course_id}/{}", entry.id());
                for old_alias in entry.aliases() {
                    let old_uid = format!("{course_id}/{old_alias}");
                    let moved_vocab = vocab.execute(params![new_uid, old_uid])?;
                    let moved_cards = cards.execute(params![new_uid, old_uid])?;
                    alias.execute(params![old_uid, new_uid])?;
                    redirect.execute(params![new_uid, old_uid])?;
                    if moved_vocab > 0 || moved_cards > 0 {
                        aliased_items = aliased_items.saturating_add(1);
                    }
                }
            }
            aliased_items
        };

        // 6. Карточки: активные элементы доступны, вышедшие из курса скрыты.
        tx.execute(
            "UPDATE cards SET suspended = 0 WHERE item_uid IN \
             (SELECT uid FROM content_items WHERE course_id = ?1 AND status = 'active')",
            [course_id],
        )?;
        tx.execute(
            "UPDATE cards SET suspended = 1 WHERE item_uid IN \
             (SELECT uid FROM content_items WHERE course_id = ?1 AND status = 'retired')",
            [course_id],
        )?;

        // 7. Строка после установки — до commit, из той же транзакции.
        let course = self.get(course_id)?.ok_or_else(|| StorageError::Corrupt {
            table: "courses",
            detail: format!("course {course_id:?} disappeared during install"),
        })?;
        tx.commit()?;

        Ok(InstallReport {
            previous,
            course,
            retired_items,
            retired_lessons,
            aliased_items,
        })
    }

    /// Удаление курса без потери прогресса (ADR-31 п. 9): `status = 'removed'`, элементы и
    /// уроки `retired`, карточки элементов курса `suspended = 1`. Возвращает строку до
    /// удаления (вызывающий удаляет `install_path`).
    ///
    /// # Errors
    ///
    /// `NotFound { entity: "course" }` — нет строки или курс уже `removed`; `Sqlite`.
    pub fn remove(&self, id: &str, clock: &dyn Clock) -> Result<InstalledCourse, StorageError> {
        let tx = self.conn.unchecked_transaction()?;
        let previous = self.get(id)?.ok_or_else(|| course_not_found(id))?;
        if previous.status == CourseStatus::Removed {
            return Err(course_not_found(id));
        }

        tx.execute(
            "UPDATE courses SET status = 'removed', updated_at = ?1 WHERE id = ?2",
            params![clock.now_ms(), id],
        )?;
        tx.execute(
            "UPDATE lessons SET status = 'retired' WHERE course_id = ?1",
            [id],
        )?;
        tx.execute(
            "UPDATE content_items SET status = 'retired' WHERE course_id = ?1",
            [id],
        )?;
        tx.execute(
            "UPDATE cards SET suspended = 1 WHERE item_uid IN \
             (SELECT uid FROM content_items WHERE course_id = ?1)",
            [id],
        )?;

        tx.commit()?;
        Ok(previous)
    }

    /// Статусы уроков курса у профиля: только уроки со строкой в `lesson_progress`
    /// (отсутствующий ключ = `LessonProgressStatus::New`). Профиль не проверяется.
    ///
    /// # Errors
    ///
    /// `Sqlite`; `Corrupt` — неизвестный `status`.
    pub fn lesson_statuses(
        &self,
        profile_id: &str,
        course_id: &str,
    ) -> Result<BTreeMap<String, LessonProgressStatus>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT lesson_id, status FROM lesson_progress \
             WHERE profile_id = ?1 AND course_id = ?2",
        )?;
        let mut rows = stmt.query(params![profile_id, course_id])?;
        let mut statuses = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let lesson_id: String = row.get("lesson_id")?;
            let raw: String = row.get("status")?;
            let status =
                LessonProgressStatus::parse(&raw).ok_or_else(|| StorageError::Corrupt {
                    table: "lesson_progress",
                    detail: format!("unknown status {raw:?}"),
                })?;
            statuses.insert(lesson_id, status);
        }
        Ok(statuses)
    }
}

/// Переводит активные строки `table`, которых нет в `ids`, в `retired`; возвращает их число.
///
/// `table` и `key` — константы кода, не пользовательские данные. Подготовленное выражение
/// одно на весь шаг.
fn retire_missing(
    conn: &Connection,
    table: &'static str,
    key: &'static str,
    course_id: &str,
    ids: &[&str],
) -> Result<u32, StorageError> {
    let mut sql = format!(
        "UPDATE {table} SET status = 'retired' \
         WHERE course_id = ? AND status = 'active'"
    );
    if !ids.is_empty() {
        let placeholders = vec!["?"; ids.len()].join(", ");
        sql.push_str(&format!(" AND {key} NOT IN ({placeholders})"));
    }

    let bindings = std::iter::once(course_id).chain(ids.iter().copied());
    let changed = conn.execute(&sql, params_from_iter(bindings))?;
    Ok(u32::try_from(changed).unwrap_or(u32::MAX))
}

/// Разбор строки `courses` в [`InstalledCourse`] (манифест — источник истины).
fn row_to_course(row: &Row<'_>) -> Result<InstalledCourse, StorageError> {
    let manifest_json: String = row.get("manifest_json")?;
    let manifest =
        serde_json::from_str::<Manifest>(&manifest_json).map_err(|err| StorageError::Corrupt {
            table: "courses",
            detail: format!("manifest_json: {err}"),
        })?;

    let raw_status: String = row.get("status")?;
    let status = CourseStatus::parse(&raw_status).ok_or_else(|| StorageError::Corrupt {
        table: "courses",
        detail: format!("unknown status {raw_status:?}"),
    })?;

    Ok(InstalledCourse {
        manifest,
        install_path: row.get("install_path")?,
        status,
        installed_at_ms: row.get("installed_at")?,
        updated_at_ms: row.get("updated_at")?,
    })
}

/// Значение `content_items.kind`.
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

/// `content_items.lang`: только у слов и фраз; у прочих видов язык не задаётся.
const fn entry_lang(entry: &LexiconEntry) -> Option<&str> {
    match entry {
        LexiconEntry::Word(word) => Some(word.lang.as_str()),
        LexiconEntry::Phrase(phrase) => Some(phrase.lang.as_str()),
        _ => None,
    }
}

/// `content_items.headword`: у слов/фраз — словарная форма, у прочих — название для поиска.
fn entry_headword(entry: &LexiconEntry, manifest: &Manifest) -> String {
    let localized = match entry {
        LexiconEntry::Word(word) => return word.headword.clone(),
        LexiconEntry::Phrase(phrase) => return phrase.headword.clone(),
        LexiconEntry::Term(item) => &item.headword,
        LexiconEntry::Formula(item) => &item.headword,
        LexiconEntry::Constant(item) => &item.headword,
        LexiconEntry::Law(item) => &item.headword,
        LexiconEntry::Definition(item) => &item.headword,
    };
    localized_value(
        localized,
        &manifest.content_lang,
        &manifest.ui_lang,
        entry.id(),
    )
}

/// Значение `LocalizedText` по `content_lang`, затем `ui_lang`, затем первый ключ, затем
/// `fallback`.
fn localized_value(
    text: &LocalizedText,
    content_lang: &str,
    ui_lang: &str,
    fallback: &str,
) -> String {
    text.get(content_lang)
        .or_else(|| text.get(ui_lang))
        .or_else(|| text.values().next())
        .cloned()
        .unwrap_or_else(|| fallback.to_owned())
}

/// `serde_json`-сериализация полей в `TEXT`; ошибка (практически невозможна) — `Corrupt`.
fn serialize(
    result: Result<String, serde_json::Error>,
    table: &'static str,
) -> Result<String, StorageError> {
    result.map_err(|err| StorageError::Corrupt {
        table,
        detail: format!("serialize: {err}"),
    })
}

fn course_not_found(id: &str) -> StorageError {
    StorageError::NotFound {
        entity: "course",
        id: id.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use mpt_core::clock::FixedClock;
    use mpt_core::model::profile::{NewProfile, UiLevel};
    use mpt_core::model::{
        CompilerInfo, FormulaEntry, LessonRef, LocalizedList, Manifest, TermEntry, WordEntry,
    };
    use rusqlite::params;

    use super::*;
    use crate::Db;

    const COURSE_ID: &str = "dev.rnd-center.sample-math";
    const INSTALL_PATH: &str = "/data/courses/dev.rnd-center.sample-math/0.1.0-abc123abc123";

    fn lt(value: &str) -> LocalizedText {
        BTreeMap::from([("ru".to_owned(), value.to_owned())])
    }

    fn manifest(id: &str, version: &str, lessons: &[&str], content_hash: &str) -> Manifest {
        Manifest {
            format_version: 1,
            id: id.to_owned(),
            version: version.to_owned(),
            title: lt("Математика"),
            subject: "math".to_owned(),
            content_lang: "ru".to_owned(),
            ui_lang: "ru".to_owned(),
            age: [8, 11],
            authors: Vec::new(),
            license: "CC-BY-4.0".to_owned(),
            tts_voices: Vec::new(),
            lessons: lessons
                .iter()
                .map(|lesson| LessonRef {
                    id: (*lesson).to_owned(),
                    title: lt(lesson),
                    file: format!("lessons/{lesson}.json"),
                })
                .collect(),
            exams: Vec::new(),
            compiler: CompilerInfo {
                name: "mptc".to_owned(),
                version: "0.1.0".to_owned(),
            },
            min_app_version: "0.1.0".to_owned(),
            built_at: "2026-12-04T10:54:32Z".to_owned(),
            files: BTreeMap::new(),
            content_hash: content_hash.to_owned(),
            signature: None,
        }
    }

    fn term(id: &str, aliases: &[&str]) -> LexiconEntry {
        LexiconEntry::Term(TermEntry {
            id: id.to_owned(),
            headword: lt(id),
            symbol: None,
            unit: None,
            definition: lt("определение"),
            image: None,
            aliases: aliases.iter().map(|alias| (*alias).to_owned()).collect(),
            cards: None,
        })
    }

    fn formula(id: &str) -> LexiconEntry {
        LexiconEntry::Formula(FormulaEntry {
            id: id.to_owned(),
            headword: lt(id),
            latex: "\\frac{a}{b}".to_owned(),
            parts: BTreeMap::new(),
            definition: Some(lt("формула")),
            aliases: Vec::new(),
            cards: None,
        })
    }

    fn word(id: &str) -> LexiconEntry {
        LexiconEntry::Word(WordEntry {
            id: id.to_owned(),
            lang: "en".to_owned(),
            headword: "knight".to_owned(),
            pos: None,
            ipa: None,
            translations: LocalizedList::from([("ru".to_owned(), vec!["рыцарь".to_owned()])]),
            rules: Vec::new(),
            audio: None,
            image: None,
            examples: Vec::new(),
            aliases: Vec::new(),
            cards: None,
        })
    }

    fn lexicon(entries: Vec<LexiconEntry>) -> CompiledLexicon {
        CompiledLexicon {
            entries,
            rules: Vec::new(),
        }
    }

    fn base_manifest() -> Manifest {
        manifest(COURSE_ID, "0.1.0", &["fractions", "compare"], "sha256:v1")
    }

    fn base_lexicon() -> CompiledLexicon {
        lexicon(vec![term("whole", &[]), term("part", &[])])
    }

    fn open_db() -> Db {
        Db::open_in_memory().expect("open in-memory db")
    }

    fn create_profile(db: &Db, clock: &FixedClock, name: &str) -> String {
        let new = NewProfile {
            display_name: name.to_owned(),
            avatar: "fox".to_owned(),
            ui_level: UiLevel::Middle,
        };
        db.profiles()
            .create(&new, clock)
            .expect("create profile")
            .id
    }

    fn install(
        db: &Db,
        clock: &FixedClock,
        manifest: &Manifest,
        lexicon: &CompiledLexicon,
    ) -> InstallReport {
        db.courses()
            .install(
                &CourseInstall {
                    manifest,
                    lexicon,
                    install_path: INSTALL_PATH,
                },
                clock,
            )
            .expect("install course")
    }

    fn uid(entry_id: &str) -> String {
        format!("{COURSE_ID}/{entry_id}")
    }

    fn add_vocab(db: &Db, profile_id: &str, item_uid: &str, ts: i64) {
        db.raw_conn()
            .execute(
                "INSERT INTO vocab (profile_id, item_uid, added_at) VALUES (?1, ?2, ?3)",
                params![profile_id, item_uid, ts],
            )
            .expect("insert vocab");
    }

    fn add_card(db: &Db, profile_id: &str, item_uid: &str, template: &str, due: i64) -> i64 {
        db.raw_conn()
            .execute(
                "INSERT INTO cards (profile_id, item_uid, template, due) \
                 VALUES (?1, ?2, ?3, ?4)",
                params![profile_id, item_uid, template, due],
            )
            .expect("insert card");
        db.raw_conn().last_insert_rowid()
    }

    fn add_review(db: &Db, card_id: i64, ts: i64) {
        db.raw_conn()
            .execute(
                "INSERT INTO review_log (card_id, ts, rating, elapsed_days, outcome_json) \
                 VALUES (?1, ?2, 3, 0.5, '{}')",
                params![card_id, ts],
            )
            .expect("insert review");
    }

    fn item_status(db: &Db, entry_id: &str) -> String {
        db.raw_conn()
            .query_row(
                "SELECT status FROM content_items WHERE uid = ?1",
                [uid(entry_id)],
                |row| row.get(0),
            )
            .expect("read content item status")
    }

    fn lesson_status(db: &Db, lesson_id: &str) -> String {
        db.raw_conn()
            .query_row(
                "SELECT status FROM lessons WHERE course_id = ?1 AND id = ?2",
                params![COURSE_ID, lesson_id],
                |row| row.get(0),
            )
            .expect("read lesson status")
    }

    fn card_suspended(db: &Db, profile_id: &str, item_uid: &str, template: &str) -> i64 {
        db.raw_conn()
            .query_row(
                "SELECT suspended FROM cards \
                 WHERE profile_id = ?1 AND item_uid = ?2 AND template = ?3",
                params![profile_id, item_uid, template],
                |row| row.get(0),
            )
            .expect("read card suspended")
    }

    fn count(db: &Db, sql: &str, bindings: &[&dyn rusqlite::ToSql]) -> i64 {
        db.raw_conn()
            .query_row(sql, bindings, |row| row.get(0))
            .expect("count rows")
    }

    #[test]
    fn first_install_writes_course_lessons_and_items() {
        let db = open_db();
        let clock = FixedClock::new(1_000);
        let manifest = manifest(COURSE_ID, "0.1.0", &["fractions", "compare"], "sha256:v1");
        let lexicon = lexicon(vec![
            word("knight"),
            term("whole", &[]),
            formula("fraction-notation"),
        ]);

        let report = install(&db, &clock, &manifest, &lexicon);

        assert_eq!(report.previous, None);
        assert_eq!(report.course.manifest, manifest);
        assert_eq!(report.course.install_path, INSTALL_PATH);
        assert_eq!(report.course.status, CourseStatus::Installed);
        assert_eq!(report.course.installed_at_ms, 1_000);
        assert_eq!(report.course.updated_at_ms, 1_000);
        assert_eq!(report.retired_items, 0);
        assert_eq!(report.retired_lessons, 0);
        assert_eq!(report.aliased_items, 0);
        assert_eq!(db.courses().list().expect("list"), vec![report.course]);

        let conn = db.raw_conn();
        let version: String = conn
            .query_row(
                "SELECT version FROM courses WHERE id = ?1",
                [COURSE_ID],
                |row| row.get(0),
            )
            .expect("course version");
        assert_eq!(version, "0.1.0");
        let format_version: i64 = conn
            .query_row(
                "SELECT format_version FROM courses WHERE id = ?1",
                [COURSE_ID],
                |row| row.get(0),
            )
            .expect("format version");
        assert_eq!(format_version, 1);
        let content_lang: String = conn
            .query_row(
                "SELECT content_lang FROM courses WHERE id = ?1",
                [COURSE_ID],
                |row| row.get(0),
            )
            .expect("content lang");
        assert_eq!(content_lang, "ru");
        let content_hash: String = conn
            .query_row(
                "SELECT content_hash FROM courses WHERE id = ?1",
                [COURSE_ID],
                |row| row.get(0),
            )
            .expect("content hash");
        assert_eq!(content_hash, "sha256:v1");
        let installed_at: i64 = conn
            .query_row(
                "SELECT installed_at FROM courses WHERE id = ?1",
                [COURSE_ID],
                |row| row.get(0),
            )
            .expect("installed_at");
        let updated_at: i64 = conn
            .query_row(
                "SELECT updated_at FROM courses WHERE id = ?1",
                [COURSE_ID],
                |row| row.get(0),
            )
            .expect("updated_at");
        assert_eq!(installed_at, updated_at);

        let lessons: Vec<(String, i64, String, String)> = {
            let mut stmt = conn
                .prepare(
                    "SELECT id, ord, file, status FROM lessons \
                     WHERE course_id = ?1 ORDER BY ord",
                )
                .expect("prepare lessons");
            stmt.query_map([COURSE_ID], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .expect("query lessons")
            .map(|row| row.expect("lesson row"))
            .collect()
        };
        assert_eq!(
            lessons,
            vec![
                (
                    "fractions".to_owned(),
                    0,
                    "lessons/fractions.json".to_owned(),
                    "active".to_owned()
                ),
                (
                    "compare".to_owned(),
                    1,
                    "lessons/compare.json".to_owned(),
                    "active".to_owned()
                ),
            ]
        );

        let word_row: (String, Option<String>, String, String) = conn
            .query_row(
                "SELECT kind, lang, headword, status FROM content_items WHERE uid = ?1",
                [uid("knight")],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .expect("word row");
        assert_eq!(
            word_row,
            (
                "word".to_owned(),
                Some("en".to_owned()),
                "knight".to_owned(),
                "active".to_owned()
            )
        );

        let term_row: (String, Option<String>, String, String) = conn
            .query_row(
                "SELECT kind, lang, headword, status FROM content_items WHERE uid = ?1",
                [uid("whole")],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .expect("term row");
        assert_eq!(
            term_row,
            (
                "term".to_owned(),
                None,
                "whole".to_owned(),
                "active".to_owned()
            )
        );

        let data_json: String = conn
            .query_row(
                "SELECT data_json FROM content_items WHERE uid = ?1",
                [uid("fraction-notation")],
                |row| row.get(0),
            )
            .expect("data_json");
        let data: serde_json::Value = serde_json::from_str(&data_json).expect("parse data_json");
        assert_eq!(data["kind"], "formula");
        assert_eq!(count(&db, "SELECT COUNT(*) FROM content_items", &[]), 3);
    }

    #[test]
    fn repeat_install_keeps_installed_at_and_zero_counters() {
        let db = open_db();
        let clock = FixedClock::new(1_000);
        let manifest = base_manifest();
        let lexicon = base_lexicon();
        let first = install(&db, &clock, &manifest, &lexicon);
        assert_eq!(first.course.installed_at_ms, 1_000);

        clock.set(2_000);
        let second = install(&db, &clock, &manifest, &lexicon);

        assert_eq!(second.previous, Some(first.course));
        assert_eq!(second.retired_items, 0);
        assert_eq!(second.retired_lessons, 0);
        assert_eq!(second.aliased_items, 0);
        assert_eq!(second.course.installed_at_ms, 1_000);
        assert_eq!(second.course.updated_at_ms, 2_000);
        assert_eq!(count(&db, "SELECT COUNT(*) FROM courses", &[]), 1);
        assert_eq!(count(&db, "SELECT COUNT(*) FROM lessons", &[]), 2);
        assert_eq!(count(&db, "SELECT COUNT(*) FROM content_items", &[]), 2);
    }

    #[test]
    fn update_retires_missing_item_and_suspends_its_card() {
        let db = open_db();
        let clock = FixedClock::new(1_000);
        let manifest_v1 = base_manifest();
        let lexicon_v1 = base_lexicon();
        install(&db, &clock, &manifest_v1, &lexicon_v1);

        let profile = create_profile(&db, &clock, "Аня");
        add_vocab(&db, &profile, &uid("whole"), 1_100);
        let card_id = add_card(&db, &profile, &uid("whole"), "recognize", 1_200);
        add_review(&db, card_id, 1_300);

        clock.set(2_000);
        let manifest_v2 = manifest(COURSE_ID, "0.2.0", &["fractions", "compare"], "sha256:v2");
        let lexicon_v2 = lexicon(vec![term("part", &[])]);
        let report = install(&db, &clock, &manifest_v2, &lexicon_v2);

        assert_eq!(report.retired_items, 1);
        assert_eq!(report.retired_lessons, 0);
        assert_eq!(report.aliased_items, 0);
        assert_eq!(item_status(&db, "whole"), "retired");
        assert_eq!(item_status(&db, "part"), "active");
        assert_eq!(card_suspended(&db, &profile, &uid("whole"), "recognize"), 1);
        assert_eq!(count(&db, "SELECT COUNT(*) FROM vocab", &[]), 1);
        assert_eq!(count(&db, "SELECT COUNT(*) FROM review_log", &[]), 1);
    }

    #[test]
    fn alias_moves_vocab_cards_and_review_log() {
        let db = open_db();
        let clock = FixedClock::new(1_000);
        let manifest_v1 = base_manifest();
        let lexicon_v1 = lexicon(vec![term("whole", &[])]);
        install(&db, &clock, &manifest_v1, &lexicon_v1);

        let profile = create_profile(&db, &clock, "Аня");
        add_vocab(&db, &profile, &uid("whole"), 1_100);
        let card_id = add_card(&db, &profile, &uid("whole"), "recognize", 1_200);
        add_review(&db, card_id, 1_300);

        clock.set(2_000);
        let manifest_v2 = manifest(COURSE_ID, "0.2.0", &["fractions", "compare"], "sha256:v2");
        let lexicon_v2 = lexicon(vec![term("part", &["whole"])]);
        let report = install(&db, &clock, &manifest_v2, &lexicon_v2);

        assert_eq!(report.retired_items, 1);
        assert_eq!(report.aliased_items, 1);
        assert_eq!(item_status(&db, "whole"), "retired");
        assert_eq!(item_status(&db, "part"), "active");

        let vocab_uid: String = db
            .raw_conn()
            .query_row(
                "SELECT item_uid FROM vocab WHERE profile_id = ?1",
                [&profile],
                |row| row.get(0),
            )
            .expect("vocab uid");
        assert_eq!(vocab_uid, uid("part"));

        let (card_uid, suspended): (String, i64) = db
            .raw_conn()
            .query_row(
                "SELECT item_uid, suspended FROM cards WHERE id = ?1",
                [card_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("card row");
        assert_eq!(card_uid, uid("part"));
        assert_eq!(suspended, 0);
        let review_card: i64 = db
            .raw_conn()
            .query_row("SELECT card_id FROM review_log WHERE id = 1", [], |row| {
                row.get(0)
            })
            .expect("review card");
        assert_eq!(review_card, card_id);

        let alias_new: String = db
            .raw_conn()
            .query_row(
                "SELECT new_uid FROM item_aliases WHERE old_uid = ?1",
                [uid("whole")],
                |row| row.get(0),
            )
            .expect("alias row");
        assert_eq!(alias_new, uid("part"));

        let again = install(&db, &clock, &manifest_v2, &lexicon_v2);
        assert_eq!(again.aliased_items, 0);
    }

    #[test]
    fn alias_conflict_with_new_uid_is_ignored() {
        let db = open_db();
        let clock = FixedClock::new(1_000);
        let manifest_v1 = base_manifest();
        let lexicon_v1 = base_lexicon();
        install(&db, &clock, &manifest_v1, &lexicon_v1);

        let profile_1 = create_profile(&db, &clock, "Аня");
        clock.advance(1);
        let profile_2 = create_profile(&db, &clock, "Боря");
        add_card(&db, &profile_1, &uid("whole"), "recognize", 1_200);
        add_card(&db, &profile_1, &uid("part"), "recognize", 1_200);
        add_card(&db, &profile_2, &uid("whole"), "recognize", 1_200);

        clock.set(2_000);
        let manifest_v2 = manifest(COURSE_ID, "0.2.0", &["fractions", "compare"], "sha256:v2");
        let lexicon_v2 = lexicon(vec![term("part", &["whole"])]);
        let report = install(&db, &clock, &manifest_v2, &lexicon_v2);

        assert_eq!(report.aliased_items, 1);
        assert_eq!(
            count(
                &db,
                "SELECT COUNT(*) FROM cards WHERE item_uid = ?1",
                &[&uid("whole")]
            ),
            1
        );
        assert_eq!(
            count(
                &db,
                "SELECT COUNT(*) FROM cards WHERE item_uid = ?1",
                &[&uid("part")]
            ),
            2
        );
        assert_eq!(
            card_suspended(&db, &profile_1, &uid("whole"), "recognize"),
            1
        );
        assert_eq!(
            card_suspended(&db, &profile_1, &uid("part"), "recognize"),
            0
        );
        assert_eq!(
            card_suspended(&db, &profile_2, &uid("part"), "recognize"),
            0
        );
    }

    #[test]
    fn update_retires_removed_lessons() {
        let db = open_db();
        let clock = FixedClock::new(1_000);
        let manifest_v1 = base_manifest();
        let lexicon_v1 = base_lexicon();
        install(&db, &clock, &manifest_v1, &lexicon_v1);

        clock.set(2_000);
        let manifest_v2 = manifest(COURSE_ID, "0.2.0", &["compare"], "sha256:v2");
        let report = install(&db, &clock, &manifest_v2, &lexicon_v1);

        assert_eq!(report.retired_lessons, 1);
        assert_eq!(report.retired_items, 0);
        assert_eq!(lesson_status(&db, "fractions"), "retired");
        assert_eq!(lesson_status(&db, "compare"), "active");
        let ord: i64 = db
            .raw_conn()
            .query_row(
                "SELECT ord FROM lessons WHERE course_id = ?1 AND id = 'compare'",
                [COURSE_ID],
                |row| row.get(0),
            )
            .expect("lesson ord");
        assert_eq!(ord, 0);
    }

    #[test]
    fn remove_retires_items_lessons_and_suspends_cards() {
        let db = open_db();
        let clock = FixedClock::new(1_000);
        let manifest = base_manifest();
        let lexicon = base_lexicon();
        install(&db, &clock, &manifest, &lexicon);

        let profile = create_profile(&db, &clock, "Аня");
        add_vocab(&db, &profile, &uid("whole"), 1_100);
        add_card(&db, &profile, &uid("whole"), "recognize", 1_200);

        clock.set(2_000);
        let removed = db
            .courses()
            .remove(COURSE_ID, &clock)
            .expect("remove course");
        assert_eq!(removed.status, CourseStatus::Installed);
        assert_eq!(removed.installed_at_ms, 1_000);
        assert_eq!(removed.install_path, INSTALL_PATH);

        let stored = db
            .courses()
            .get(COURSE_ID)
            .expect("get course")
            .expect("course row");
        assert_eq!(stored.status, CourseStatus::Removed);
        assert_eq!(stored.installed_at_ms, 1_000);
        assert_eq!(stored.updated_at_ms, 2_000);
        assert_eq!(lesson_status(&db, "fractions"), "retired");
        assert_eq!(lesson_status(&db, "compare"), "retired");
        assert_eq!(item_status(&db, "whole"), "retired");
        assert_eq!(item_status(&db, "part"), "retired");
        assert_eq!(card_suspended(&db, &profile, &uid("whole"), "recognize"), 1);
        assert_eq!(count(&db, "SELECT COUNT(*) FROM vocab", &[]), 1);
        assert!(db.courses().list().expect("list").is_empty());
    }

    #[test]
    fn reinstall_after_remove_reactivates_items_and_cards() {
        let db = open_db();
        let clock = FixedClock::new(1_000);
        let manifest = base_manifest();
        let lexicon = base_lexicon();
        install(&db, &clock, &manifest, &lexicon);

        let profile = create_profile(&db, &clock, "Аня");
        add_vocab(&db, &profile, &uid("whole"), 1_100);
        add_card(&db, &profile, &uid("whole"), "recognize", 1_200);

        clock.set(2_000);
        db.courses()
            .remove(COURSE_ID, &clock)
            .expect("remove course");

        clock.set(3_000);
        let report = install(&db, &clock, &manifest, &lexicon);

        assert_eq!(
            report.previous.as_ref().map(|course| course.status),
            Some(CourseStatus::Removed)
        );
        assert_eq!(report.course.status, CourseStatus::Installed);
        assert_eq!(report.course.installed_at_ms, 1_000);
        assert_eq!(report.course.updated_at_ms, 3_000);
        assert_eq!(report.retired_items, 0);
        assert_eq!(report.retired_lessons, 0);
        assert_eq!(item_status(&db, "whole"), "active");
        assert_eq!(item_status(&db, "part"), "active");
        assert_eq!(lesson_status(&db, "fractions"), "active");
        assert_eq!(card_suspended(&db, &profile, &uid("whole"), "recognize"), 0);
        assert_eq!(count(&db, "SELECT COUNT(*) FROM vocab", &[]), 1);
    }

    #[test]
    fn corrupt_manifest_json_reports_corrupt() {
        let db = open_db();
        let clock = FixedClock::new(1_000);
        let manifest = base_manifest();
        let lexicon = base_lexicon();
        install(&db, &clock, &manifest, &lexicon);
        db.raw_conn()
            .execute(
                "UPDATE courses SET manifest_json = 'not json' WHERE id = ?1",
                [COURSE_ID],
            )
            .expect("corrupt manifest");

        let get_error = db.courses().get(COURSE_ID).expect_err("get must fail");
        assert!(matches!(
            get_error,
            StorageError::Corrupt {
                table: "courses",
                ..
            }
        ));
        let list_error = db.courses().list().expect_err("list must fail");
        assert!(matches!(
            list_error,
            StorageError::Corrupt {
                table: "courses",
                ..
            }
        ));
    }

    #[test]
    fn lesson_statuses_are_filtered_by_profile() {
        let db = open_db();
        let clock = FixedClock::new(1_000);
        let manifest = base_manifest();
        let lexicon = base_lexicon();
        install(&db, &clock, &manifest, &lexicon);

        let profile_1 = create_profile(&db, &clock, "Аня");
        clock.advance(1);
        let profile_2 = create_profile(&db, &clock, "Боря");
        db.raw_conn()
            .execute(
                "INSERT INTO lesson_progress \
                 (profile_id, course_id, lesson_id, status, read_ratio, updated_at) \
                 VALUES (?1, ?2, 'compare', 'started', 0.5, 1_500)",
                params![profile_1, COURSE_ID],
            )
            .expect("insert progress 1");
        db.raw_conn()
            .execute(
                "INSERT INTO lesson_progress \
                 (profile_id, course_id, lesson_id, status, read_ratio, updated_at) \
                 VALUES (?1, ?2, 'fractions', 'completed', 1.0, 1_500)",
                params![profile_2, COURSE_ID],
            )
            .expect("insert progress 2");

        let statuses_1 = db
            .courses()
            .lesson_statuses(&profile_1, COURSE_ID)
            .expect("statuses 1");
        assert_eq!(
            statuses_1,
            BTreeMap::from([("compare".to_owned(), LessonProgressStatus::Started)])
        );
        let statuses_2 = db
            .courses()
            .lesson_statuses(&profile_2, COURSE_ID)
            .expect("statuses 2");
        assert_eq!(
            statuses_2,
            BTreeMap::from([("fractions".to_owned(), LessonProgressStatus::Completed)])
        );
        assert!(
            db.courses()
                .lesson_statuses("missing-profile", COURSE_ID)
                .expect("statuses missing")
                .is_empty()
        );
    }

    #[test]
    fn failed_install_rolls_back_all_rows() {
        let db = open_db();
        let clock = FixedClock::new(1_000);
        let manifest_v1 = base_manifest();
        let lexicon_v1 = base_lexicon();
        install(&db, &clock, &manifest_v1, &lexicon_v1);

        // Искусственная ошибка на шаге псевдонимов.
        db.raw_conn()
            .execute("DROP TABLE item_aliases", [])
            .expect("drop item_aliases");

        clock.set(2_000);
        let manifest_v2 = manifest(COURSE_ID, "0.2.0", &["compare"], "sha256:v2");
        let lexicon_v2 = lexicon(vec![term("part", &["whole"])]);
        let error = db
            .courses()
            .install(
                &CourseInstall {
                    manifest: &manifest_v2,
                    lexicon: &lexicon_v2,
                    install_path: INSTALL_PATH,
                },
                &clock,
            )
            .expect_err("install must fail");
        assert!(matches!(error, StorageError::Sqlite(_)));

        let stored = db
            .courses()
            .get(COURSE_ID)
            .expect("get course")
            .expect("course row");
        assert_eq!(stored.manifest.version, "0.1.0");
        assert_eq!(stored.updated_at_ms, 1_000);
        assert_eq!(lesson_status(&db, "fractions"), "active");
        assert_eq!(lesson_status(&db, "compare"), "active");
        assert_eq!(item_status(&db, "whole"), "active");
        assert_eq!(item_status(&db, "part"), "active");
        assert_eq!(count(&db, "SELECT COUNT(*) FROM lessons", &[]), 2);
        assert_eq!(count(&db, "SELECT COUNT(*) FROM content_items", &[]), 2);
    }
}
