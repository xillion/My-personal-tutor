//! Соединение с БД: прагмы и встроенные миграции (`docs/03_DATA_MODEL.md`, «Правила»).

use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;
use rusqlite_migration::{M, Migrations};

use crate::cards::{Cards, ReviewLog};
use crate::courses::Courses;
use crate::error::StorageError;
use crate::profiles::Profiles;
use crate::settings::Settings;
use crate::vocab::Vocab;

/// Встроенные миграции, только вперёд (ADR-09). Новая миграция — новый элемент в конце.
const MIGRATION_LIST: &[M<'static>] = &[
    M::up(include_str!("../migrations/001_init.sql")),
    M::up(include_str!("../migrations/002_student_vocab.sql")).foreign_key_check(),
];

/// Миграции в виде, который принимает `rusqlite_migration` (для `to_latest` и `validate`).
pub(crate) const MIGRATIONS: Migrations<'static> = Migrations::from_slice(MIGRATION_LIST);

/// Версия схемы, до которой эта сборка мигрирует БД (`PRAGMA user_version`).
pub const SCHEMA_VERSION: i64 = 2;

/// `busy_timeout` соединения, мс.
pub(crate) const BUSY_TIMEOUT_MS: u64 = 5000;

/// Открытая и смигрированная БД. Одно соединение; в Tauri — за `Mutex` (ADR-09).
#[derive(Debug)]
pub struct Db {
    conn: Connection,
}

impl Db {
    /// Открывает (создаёт) файловую БД по `path` и мигрирует её до [`SCHEMA_VERSION`].
    ///
    /// Порядок: `Connection::open` → `busy_timeout = 5000` → проверка `user_version` →
    /// `journal_mode = WAL` → `synchronous = NORMAL` → `foreign_keys = ON` → миграции.
    /// Родительский каталог не создаётся (это делает вызывающий, T-006). Если `user_version`
    /// больше [`SCHEMA_VERSION`] — [`StorageError::SchemaTooNew`], файл не меняется.
    /// Если ФС не поддерживает WAL и SQLite вернул другой режим, это не ошибка.
    /// Повторное открытие той же БД идемпотентно.
    pub fn open(path: &Path) -> Result<Self, StorageError> {
        Self::from_connection(Connection::open(path)?, true)
    }

    /// БД в памяти для тестов: те же прагмы и миграции, но без WAL (у in-memory он недоступен).
    pub fn open_in_memory() -> Result<Self, StorageError> {
        Self::from_connection(Connection::open_in_memory()?, false)
    }

    /// Текущее `PRAGMA user_version`.
    pub fn schema_version(&self) -> Result<i64, StorageError> {
        Ok(self
            .conn
            .pragma_query_value(None, "user_version", |row| row.get(0))?)
    }

    /// Репозиторий профилей.
    #[must_use]
    pub fn profiles(&self) -> Profiles<'_> {
        Profiles::new(&self.conn)
    }

    /// Репозиторий курсов (T-201).
    #[must_use]
    pub fn courses(&self) -> Courses<'_> {
        Courses::new(&self.conn)
    }

    /// Репозиторий словаря ученика (ADR-32).
    #[must_use]
    pub fn vocab(&self) -> Vocab<'_> {
        Vocab::new(&self.conn)
    }

    /// Репозиторий карточек SRS (T-402).
    #[must_use]
    pub fn cards(&self) -> Cards<'_> {
        Cards::new(&self.conn)
    }

    /// Журнал повторений (T-402).
    #[must_use]
    pub fn review_log(&self) -> ReviewLog<'_> {
        ReviewLog::new(&self.conn)
    }

    /// Репозиторий настроек.
    #[must_use]
    pub fn settings(&self) -> Settings<'_> {
        Settings::new(&self.conn)
    }

    /// Общие шаги открытия: проверка версии схемы, прагмы, миграции.
    fn from_connection(mut conn: Connection, use_wal: bool) -> Result<Self, StorageError> {
        conn.busy_timeout(Duration::from_millis(BUSY_TIMEOUT_MS))?;

        // Версию проверяем до прагм: `journal_mode = WAL` переписывает заголовок файла, а БД от
        // более новой сборки должна остаться нетронутой.
        let found: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if found > SCHEMA_VERSION {
            return Err(StorageError::SchemaTooNew {
                found,
                supported: SCHEMA_VERSION,
            });
        }

        if use_wal {
            // Возвращённый режим может отличаться (ФС без WAL, in-memory) — это не ошибка.
            let _mode: String =
                conn.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
        }

        conn.execute_batch("PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON;")?;

        MIGRATIONS.to_latest(&mut conn)?;

        Ok(Self { conn })
    }
}

#[cfg(test)]
impl Db {
    /// Соединение для тестов репозиториев, которым нужен сырой SQL (`vocab`, `cards`,
    /// `review_log`, `lesson_progress`): публичного API для них пока нет (T-402).
    pub(crate) const fn raw_conn(&self) -> &Connection {
        &self.conn
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use std::path::PathBuf;

    use super::*;

    /// Временный каталог под `temp_dir`, удаляемый на выходе (в том числе при панике).
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("mpt-db-test-{}", uuid::Uuid::now_v7()));
            std::fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
        }

        fn db_path(&self) -> PathBuf {
            self.0.join("app.sqlite3")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn embedded_migrations_are_valid() {
        MIGRATIONS.validate().expect("migrations must validate");
    }

    #[test]
    fn file_db_sets_wal_and_foreign_keys_pragmas() {
        let dir = TempDir::new();
        let db = Db::open(&dir.db_path()).expect("open db");

        let foreign_keys: i64 = db
            .conn
            .pragma_query_value(None, "foreign_keys", |row| row.get(0))
            .expect("read foreign_keys");
        assert_eq!(foreign_keys, 1);

        let journal_mode: String = db
            .conn
            .pragma_query_value(None, "journal_mode", |row| row.get(0))
            .expect("read journal_mode");
        assert_eq!(journal_mode, "wal");
    }

    #[test]
    fn in_memory_db_sets_foreign_keys_without_wal() {
        let db = Db::open_in_memory().expect("open db");

        let foreign_keys: i64 = db
            .conn
            .pragma_query_value(None, "foreign_keys", |row| row.get(0))
            .expect("read foreign_keys");
        assert_eq!(foreign_keys, 1);

        let journal_mode: String = db
            .conn
            .pragma_query_value(None, "journal_mode", |row| row.get(0))
            .expect("read journal_mode");
        assert_eq!(journal_mode, "memory");
    }

    #[test]
    fn schema_version_is_two() {
        let db = Db::open_in_memory().expect("open db");
        assert_eq!(SCHEMA_VERSION, 2);
        assert_eq!(db.schema_version().expect("schema version"), SCHEMA_VERSION);
    }

    #[test]
    fn migration_002_moves_progress_and_drops_old_vocab_table() {
        let mut conn = Connection::open_in_memory().expect("open in-memory");
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .expect("enable foreign keys");
        Migrations::from_slice(&MIGRATION_LIST[..1])
            .to_latest(&mut conn)
            .expect("migrate to 001");

        conn.execute(
            "INSERT INTO profiles (id, display_name, avatar, ui_level, created_at) \
             VALUES ('profile', 'Аня', 'fox', 'middle', 900)",
            [],
        )
        .expect("insert profile");
        conn.execute(
            "INSERT INTO courses (id, version, format_version, title_json, subject, \
             content_lang, content_hash, install_path, manifest_json, status, installed_at, \
             updated_at) \
             VALUES ('dev.test.course', '0.1.0', 1, '{}', 'en', 'en', 'sha256:v1', '/tmp/course', \
             '{}', 'installed', 900, 900)",
            [],
        )
        .expect("insert course");

        let word_json = serde_json::json!({
            "kind": "word",
            "id": "knight",
            "lang": "en",
            "headword": "Knight",
            "translations": { "ru": ["рыцарь"] },
            "aliases": ["old-knight"],
            "audio": "media/aaaaaaaaaaaaaaaa.m4a",
            "image": "media/bbbbbbbbbbbbbbbb.png",
        })
        .to_string();
        let term_json = serde_json::json!({
            "kind": "term",
            "id": "whole",
            "headword": { "ru": "Целое" },
            "definition": { "ru": "Определение" },
        })
        .to_string();
        conn.execute(
            "INSERT INTO content_items (uid, course_id, entry_id, kind, lang, headword, data_json, \
             status) VALUES ('dev.test.course/knight', 'dev.test.course', 'knight', 'word', 'en', \
             'Knight', ?1, 'active')",
            [&word_json],
        )
        .expect("insert word item");
        conn.execute(
            "INSERT INTO content_items (uid, course_id, entry_id, kind, lang, headword, data_json, \
             status) VALUES ('dev.test.course/whole', 'dev.test.course', 'whole', 'term', NULL, \
             'Целое', ?1, 'active')",
            [&term_json],
        )
        .expect("insert term item");

        conn.execute(
            "INSERT INTO vocab (profile_id, item_uid, added_at, source_lesson) \
             VALUES ('profile', 'dev.test.course/knight', 1100, 'lesson-1')",
            [],
        )
        .expect("insert old vocab");
        conn.execute(
            "INSERT INTO cards (id, profile_id, item_uid, template, due, last_review, suspended) \
             VALUES (7, 'profile', 'dev.test.course/knight', 'recognize', 1200, 1400, 1)",
            [],
        )
        .expect("insert word card");
        conn.execute(
            "INSERT INTO cards (id, profile_id, item_uid, template, due, suspended) \
             VALUES (9, 'profile', 'dev.test.course/whole', 'recall', 1300, 1)",
            [],
        )
        .expect("insert term card");
        conn.execute(
            "INSERT INTO review_log (id, card_id, ts, rating, elapsed_days, duration_ms, \
             outcome_json) VALUES (3, 7, 1500, 3, 0.5, 100, '{}')",
            [],
        )
        .expect("insert review log");

        MIGRATIONS.to_latest(&mut conn).expect("migrate to latest");

        let entries: Vec<(i64, String, String, String, String)> = conn
            .prepare(
                "SELECT id, kind, headword, headword_key, data_json FROM vocab_entries \
                 ORDER BY added_at, id",
            )
            .expect("prepare entries")
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            })
            .expect("query entries")
            .map(|row| row.expect("entry row"))
            .collect();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].1, "word");
        assert_eq!(entries[0].2, "Knight");
        assert_eq!(entries[0].3, "knight");
        let word_data: serde_json::Value =
            serde_json::from_str(&entries[0].4).expect("word data json");
        assert_eq!(word_data["kind"], "word");
        assert!(word_data.get("aliases").is_none());
        assert!(word_data.get("audio").is_none());
        assert!(word_data.get("image").is_none());
        assert_eq!(entries[1].1, "term");
        // SQL `lower()` без ICU понижает только ASCII — это задокументированное приближение.
        assert_eq!(entries[1].3, "Целое");

        let sources: Vec<(String, String, Option<String>, i64)> = conn
            .prepare(
                "SELECT course_id, entry_id, lesson_id, vocab_id FROM vocab_sources \
                 ORDER BY added_at, course_id, entry_id",
            )
            .expect("prepare sources")
            .query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .expect("query sources")
            .map(|row| row.expect("source row"))
            .collect();
        assert_eq!(sources.len(), 2);
        assert_eq!(
            sources[0],
            (
                "dev.test.course".to_owned(),
                "knight".to_owned(),
                Some("lesson-1".to_owned()),
                1
            )
        );
        assert_eq!(
            sources[1],
            ("dev.test.course".to_owned(), "whole".to_owned(), None, 2)
        );

        let cards: Vec<(i64, i64, String, i64)> = conn
            .prepare("SELECT id, vocab_id, template, suspended FROM cards ORDER BY id")
            .expect("prepare cards")
            .query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .expect("query cards")
            .map(|row| row.expect("card row"))
            .collect();
        assert_eq!(
            cards,
            vec![
                (7, 1, "recognize".to_owned(), 0),
                (9, 2, "recall".to_owned(), 0),
            ]
        );

        let review_log: Vec<(i64, i64)> = conn
            .prepare("SELECT id, card_id FROM review_log ORDER BY id")
            .expect("prepare review_log")
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .expect("query review_log")
            .map(|row| row.expect("review row"))
            .collect();
        assert_eq!(review_log, vec![(3, 7)]);

        let mut check = conn
            .prepare("PRAGMA foreign_key_check")
            .expect("prepare foreign_key_check");
        let violations = check
            .query_map([], |_| Ok(()))
            .expect("run foreign_key_check")
            .count();
        assert_eq!(violations, 0);

        let old_vocab: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'vocab'",
                [],
                |row| row.get(0),
            )
            .expect("look for old vocab table");
        assert_eq!(old_vocab, 0);
    }
}
