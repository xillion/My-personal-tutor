# 03. Модель данных (SQLite)

`rusqlite` + `rusqlite_migration` (ADR-09). Время — `INTEGER` unix ms (UTC). JSON — `TEXT`.
Миграции: `crates/mpt-storage/migrations/NNN_name.sql`, только вперёд.

## 001_init.sql (стартовая схема)

```sql
-- PRAGMA здесь не пишутся: rusqlite_migration выполняет миграцию в транзакции, где
-- `PRAGMA foreign_keys` не действует. Прагмы ставит Db::open (см. «Правила»).

CREATE TABLE profiles (
  id            TEXT PRIMARY KEY,                 -- uuid v7
  display_name  TEXT NOT NULL,
  avatar        TEXT NOT NULL DEFAULT 'fox',
  ui_level      TEXT NOT NULL DEFAULT 'middle' CHECK (ui_level IN ('junior','middle','senior')),
  created_at    INTEGER NOT NULL,
  archived_at   INTEGER
);

CREATE TABLE settings (
  scope       TEXT NOT NULL,                      -- 'global' | profile_id
  key         TEXT NOT NULL,
  value_json  TEXT NOT NULL,
  PRIMARY KEY (scope, key)
);

CREATE TABLE courses (
  id              TEXT PRIMARY KEY,               -- manifest.id
  version         TEXT NOT NULL,
  format_version  INTEGER NOT NULL,
  title_json      TEXT NOT NULL,
  subject         TEXT NOT NULL,
  content_lang    TEXT,
  content_hash    TEXT NOT NULL,
  install_path    TEXT NOT NULL,
  manifest_json   TEXT NOT NULL,
  status          TEXT NOT NULL DEFAULT 'installed' CHECK (status IN ('installed','removed')),
  installed_at    INTEGER NOT NULL,
  updated_at      INTEGER NOT NULL
);

CREATE TABLE lessons (
  course_id   TEXT NOT NULL REFERENCES courses(id) ON DELETE CASCADE,
  id          TEXT NOT NULL,
  ord         INTEGER NOT NULL,
  title_json  TEXT NOT NULL,
  file        TEXT NOT NULL,
  status      TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','retired')),
  PRIMARY KEY (course_id, id)
);

CREATE TABLE content_items (
  uid         TEXT PRIMARY KEY,                   -- course_id/entry_id
  course_id   TEXT NOT NULL REFERENCES courses(id) ON DELETE CASCADE,
  entry_id    TEXT NOT NULL,
  kind        TEXT NOT NULL CHECK (kind IN ('word','phrase','term','formula','constant','law','definition')),
  lang        TEXT,
  headword    TEXT NOT NULL,                      -- для поиска
  data_json   TEXT NOT NULL,                      -- полная запись lexicon
  status      TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','retired'))
);
CREATE INDEX idx_items_course ON content_items(course_id);
CREATE INDEX idx_items_headword ON content_items(headword);

CREATE TABLE item_aliases (                       -- миграция переименованных ID
  old_uid  TEXT PRIMARY KEY,
  new_uid  TEXT NOT NULL REFERENCES content_items(uid) ON DELETE CASCADE
);

CREATE TABLE vocab (                              -- «активный словарь» профиля
  profile_id     TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
  item_uid       TEXT NOT NULL REFERENCES content_items(uid) ON DELETE CASCADE,
  added_at       INTEGER NOT NULL,
  source_lesson  TEXT,
  PRIMARY KEY (profile_id, item_uid)
);

CREATE TABLE cards (
  id            INTEGER PRIMARY KEY,
  profile_id    TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
  item_uid      TEXT NOT NULL REFERENCES content_items(uid) ON DELETE CASCADE,
  template      TEXT NOT NULL,                    -- recognize | recall | listen | formula_meaning | ...
  stability     REAL,                             -- FSRS MemoryState; NULL = новая
  difficulty    REAL,
  due           INTEGER NOT NULL,
  reps          INTEGER NOT NULL DEFAULT 0,
  lapses        INTEGER NOT NULL DEFAULT 0,
  last_review   INTEGER,
  suspended     INTEGER NOT NULL DEFAULT 0,
  UNIQUE (profile_id, item_uid, template)
);
CREATE INDEX idx_cards_due ON cards(profile_id, suspended, due);

CREATE TABLE review_log (
  id            INTEGER PRIMARY KEY,
  card_id       INTEGER NOT NULL REFERENCES cards(id) ON DELETE CASCADE,
  ts            INTEGER NOT NULL,
  rating        INTEGER NOT NULL CHECK (rating BETWEEN 1 AND 4),
  elapsed_days  REAL NOT NULL,
  duration_ms   INTEGER,
  outcome_json  TEXT NOT NULL                     -- {correct, attempts, hints, answer}
);

CREATE TABLE quiz_attempts (
  id           INTEGER PRIMARY KEY,
  profile_id   TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
  session_id   TEXT NOT NULL,
  source       TEXT NOT NULL CHECK (source IN ('course','exam','review','ai')),
  quiz_uid     TEXT NOT NULL,                     -- course_id/lesson_id/q1 | ai/<hash>
  correct      INTEGER NOT NULL,
  attempts     INTEGER NOT NULL DEFAULT 1,
  hints_used   INTEGER NOT NULL DEFAULT 0,
  duration_ms  INTEGER,
  answer_json  TEXT,
  ts           INTEGER NOT NULL
);

CREATE TABLE lesson_progress (
  profile_id   TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
  course_id    TEXT NOT NULL,
  lesson_id    TEXT NOT NULL,
  status       TEXT NOT NULL CHECK (status IN ('new','started','completed')),
  read_ratio   REAL NOT NULL DEFAULT 0,
  best_score   REAL,
  updated_at   INTEGER NOT NULL,
  PRIMARY KEY (profile_id, course_id, lesson_id)
);

CREATE TABLE exam_results (
  id          INTEGER PRIMARY KEY,
  profile_id  TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
  course_id   TEXT NOT NULL,
  exam_id     TEXT NOT NULL,
  seed        INTEGER NOT NULL,
  score       REAL NOT NULL,
  passed      INTEGER NOT NULL,
  ts          INTEGER NOT NULL
);

CREATE TABLE tts_cache (
  key           TEXT PRIMARY KEY,                 -- sha256(provider|voice|rate|text)
  provider      TEXT NOT NULL,
  path          TEXT NOT NULL,
  bytes         INTEGER NOT NULL,
  created_at    INTEGER NOT NULL,
  last_used_at  INTEGER NOT NULL
);
```

## 002_student_vocab.sql (словарь ученика, ADR-32)

Файл: `crates/mpt-storage/migrations/002_student_vocab.sql` (в `MIGRATION_LIST` с T-400.2,
`.foreign_key_check()`, `SCHEMA_VERSION = 2`). Таблицы `vocab` и `cards` из 001 заменяются:

- `vocab_entries` — запись ученика: `id INTEGER PK`, `profile_id` (FK, CASCADE), `kind`,
  `lang` (word/phrase, иначе NULL), `headword`, `headword_key`, `data_json` (`LexiconEntry` без
  `aliases`/`audio`/`image`), `audio`/`image` (имя `<sha256>.<ext>` в `media/` профиля),
  `user_edited 0|1`, `origin_course_id`/`origin_entry_id` (оба NULL — своё слово),
  `added_at`, `updated_at`. Индексы `(profile_id, kind, headword_key)`,
  `(origin_course_id, origin_entry_id)`.
- `vocab_sources` — происхождение: PK `(profile_id, course_id, entry_id)`, `vocab_id` (FK,
  CASCADE), `lesson_id`, `added_at`. Без FK на `courses`.
- `cards` — пересоздана: `item_uid` → `vocab_id INTEGER REFERENCES vocab_entries(id) ON DELETE
  CASCADE`, `UNIQUE (profile_id, vocab_id, template)`; id карточек сохранены, `suspended`
  сброшен в 0 (теперь только ручная приостановка). `review_log` пересоздана без изменений
  колонок (ссылка на новую `cards`), индекс `idx_review_log_card`.
- Перенос: одна запись на `(profile_id, item_uid)` из старых `vocab` ∪ `cards`, источник —
  этот элемент (`lesson_id` из `vocab.source_lesson`), `added_at` — минимум из
  `vocab.added_at` и `COALESCE(last_review, due)` карточек; `headword_key = lower(trim())`
  (приближение), медиа NULL, без слияния курсов.

## Контракт словаря ученика (ADR-32, T-400)

Код: `mpt-core::model::vocab::{VocabEntry, VocabOrigin, VocabSource, VocabAdded,
VocabAddOutcome, headword_key, is_valid_media_name, VOCAB_MEDIA_EXTENSIONS}`,
`LexiconEntry::{lang, display_headword}`, `mpt-storage::{Vocab, CourseEntryAdd,
CourseEntrySync, CourseSyncTarget, EntryMedia, VocabEdit, VocabSyncReport}` (`Db::vocab()`),
`Courses::active_entry` (активный элемент установленного курса).

- Все методы, кроме `course_sync_targets`/`sync_from_course` (все профили), фильтруют по
  `profile_id`; запись другого профиля — `NotFound { entity: "vocab_entry" }`.
- `add_from_course` — дедупликация по ADR-32 п. 3; `already_present` ничего не меняет (урок
  источника не переписывается). Профиль может быть архивным; нет строки — `NotFound
  { entity: "profile" }`.
- `edit` — данные целиком, `kind` обязан совпасть (`InvalidVocabEntry { reason:
  "kind_mismatch" }`), пустой после `trim` заголовок — `"empty_headword"`; ставит
  `user_edited = 1`, `updated_at = now`; медиа не меняет.
- Имя медиа вне `is_valid_media_name` — `InvalidVocabEntry { reason: "media_name" }`.
- `remove` — каскад на `vocab_sources`, `cards`, `review_log`.
- `sync_from_course` — ADR-32 п. 4; `updated_at` меняется, только если данные, заголовок или
  медиа действительно изменились.
- Файлы: `<app_data>/profiles/<profile_id>/media/` — модуль `src-tauri/src/vocab_media.rs`
  (T-400.3); байты медиа во фронтенд — через IPC (Blob URL).

## Контракт SRS (T-402, ADR-34)

Код: `mpt-core::srs::{Scheduler, CardState, MemoryState, Scheduled, Rating, ReviewOutcome,
rating_from_outcome, median_ms, elapsed_days, day_start_ms, DailyLimits, DayCounts,
ReviewLogOutcome, Mastery, mastery, SessionQueue, QueueCard, QueueSlot, Step, QueueError}`,
`mpt-storage::{Cards, CardRow, CardCounts, ReviewRecord, ReviewLog, ReviewLogEntry}`
(`Db::cards()`, `Db::review_log()`), `Courses::active_entries` (второй ярус дистракторов).
Схема не меняется.

- `cards`: `stability`/`difficulty` обе `NULL` — новая (`CardState.memory = None`); одна
  `NULL` — `Corrupt`. `template` — `CardTemplate::as_str`, неизвестная строка — `Corrupt`.
  `due`/`last_review` — unix ms. `reps` — первые показы в сессиях, `lapses` — `Again` у
  неновой.
- `review_log`: `rating` 1–4 (`Rating::as_i64`), `elapsed_days` — целые сутки с прошлого
  повторения (новая — 0), `duration_ms` — до 600 000, `outcome_json` —
  `ReviewLogOutcome {correct, attempts, hints, answer}` (`answer: null` — «не знаю»). Пишутся
  только первые показы сессии; повторы ошибок — нет.
- Изоляция: все методы фильтруют по `profile_id` (у `review_log` — через `cards`); карточка
  другого профиля — `NotFound { entity: "card" }`, запись — `"vocab_entry"`.
- `Cards::ensure_for_entry` — `INSERT OR IGNORE` по `UNIQUE (profile_id, vocab_id, template)`,
  `due = now`. `record_review` — одна транзакция: `UPDATE cards` + `INSERT review_log`.
- Настройки профиля: `srs.new_per_day` (10, 0…100), `srs.reviews_per_day` (50, 0…500) —
  JSON-число; иное — значение по умолчанию.

Таблицы следующих фаз (отдельными миграциями): `ai_items` (сгенерированные вопросы, жалобы),
`game_sessions`, `stroke_samples` (по согласию — для улучшения шаблонов).

## Контракт хранилища (T-003)

Код: `mpt-core::{clock, model::profile}`, `mpt-storage::{Db, Profiles, Settings, SettingsScope,
StorageError, SystemClock}`. Решения, зафиксированные `architect` 2026-11-30:

- **Время** — `i64` unix ms UTC (`Clock::now_ms`); поля моделей с суффиксом `_ms`
  (`created_at_ms` ↔ колонка `created_at`). Время берётся только из переданного `&dyn Clock`.
- **id профиля** — UUID v7 текстом (`Uuid::to_string`: нижний регистр, с дефисами), метка
  времени — `clock.now_ms()` (отрицательное → 0), случайная часть — `getrandom`.
- **Профили:** `list` — только активные, `ORDER BY created_at, id`; `get` возвращает и архивный,
  нет id → `NotFound`; `update` архивного или несуществующего → `NotFound`, пустой патч допустим;
  `archive` повторно — успех, первое `archived_at` не меняется; нет id → `NotFound`. Дубликаты
  имён разрешены. Удаления профиля в T-003 нет.
- **Имя:** `normalize_display_name` — `str::trim` (Unicode `White_Space`), внутренние пробелы не
  трогаются, без NFC; длина 1–40 в `char` (не графемах); запрещены `Cc`, U+2028/2029 и
  bidi-управляющие (U+061C, U+200E/F, U+202A–E, U+2066–9); ZWJ и селекторы вариантов разрешены.
  В БД пишется обрезанное имя.
- **Аватар:** только форма `[a-z0-9-]{1,32}`; список аватаров знает UI.
- **Настройки:** `scope` — `"global"` или id профиля без префикса (`SettingsScope::parse`
  принимает только каноничный UUID). Ключ — сегменты `[a-z0-9_]+` через точку, ≤ 64 байт.
  Значение — `serde_json::Value`, хранится компактной строкой в `value_json`, ≤ 64 КиБ;
  битый JSON при чтении → `Corrupt`. `set` — upsert; для профильного scope профиль должен
  существовать (архивный допустим), иначе `NotFound`. `delete` отсутствующей записи — `Ok(false)`.
  Известные ключи `global`: `session.last_profile_id` (T-005.3), `app.role` — `"student"` |
  `"author"`, нет записи или иное значение — `"student"` (ADR-30, T-008; без миграции).
- **Открытие:** `Db::open` не создаёт каталог. Сразу после `busy_timeout` 5000 мс
  (`Connection::busy_timeout`) читается `user_version`: > `SCHEMA_VERSION` → `SchemaTooNew`,
  файл не меняется побайтно (поэтому проверка — до WAL, который переписывает заголовок). Затем
  прагмы до миграций: `journal_mode = WAL` (только файловая БД; если ФС вернула другой режим —
  не ошибка), `synchronous = NORMAL`, `foreign_keys = ON`; затем
  `Migrations::to_latest`. Миграции — `const` из `include_str!`, тест `MIGRATIONS.validate()`.
- **Коды IPC (T-006):** `Sqlite`/`Corrupt` → `db.failed`; `Migration`/`SchemaTooNew` →
  `db.migration_failed`; `NotFound` → `db.not_found`; `InvalidName` → `profile.invalid_name`;
  `InvalidAvatar`/`InvalidSettings*`/`SettingsValueTooLarge` → `app.invalid_argument`.

## Контракт курсов (T-201)

Код: `mpt-core::model::library::{InstalledCourse, CourseStatus, LessonProgressStatus}`,
`mpt-storage::{Courses, CourseInstall, InstallReport}` (`Db::courses()`). Схема 001 не меняется.
Семантика `install`/`remove` — ADR-31 п. 8–9 с поправкой ADR-32 (прогресс не трогают); `install_path` — абсолютный путь каталога версии;
`manifest_json` — источник истины, колонки `version`…`content_hash` — его копии для запросов;
`content_items.headword` — `headword` слова/фразы, у остальных видов — значение для
`content_lang` курса, иначе `ui_lang`, иначе первое по ключу. `NotFound` курса —
`entity = "course"`.

## Правила

- Соединение открывает `mpt_storage::Db::open`, который **до миграций** выполняет
  `PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;
  PRAGMA synchronous = NORMAL;` (для in-memory БД в тестах — без WAL). Миграции встраиваются в
  бинарь (`include_str!`), версия — `PRAGMA user_version` (механизм `rusqlite_migration`).
- Миграции только вперёд (ADR-09): применённый файл миграции не редактируется даже до релиза 0.1 —
  иначе БД разработчиков молча разойдутся со схемой. Исправление = новая миграция.
- Удаление курса не трогает словарь ученика и карточки (ADR-32): сервис удаляет файлы курса,
  ставит `courses.status = 'removed'`, элементы и уроки — `retired`. Повторная установка
  восстанавливает `lesson_progress`. `DELETE FROM courses` (каскад на `lessons`,
  `content_items`) — только явным действием родителя; словарь и карточки он не удаляет.
- Все запросы к прогрессу фильтруются по `profile_id` — тест на изоляцию профилей обязателен.
- Экспорт профиля: JSON `{ format: "mpt-progress", version: 1, profile, vocab_entries (с
  `sources`), cards, review_log, quiz_attempts, lesson_progress, exam_results, media }`;
  `cards.vocab_id` и `review_log.card_id` — локальные id экспорта, `media` — объект
  `{ "<sha256>.<ext>": "<base64>" }` для файлов из `audio`/`image` записей. Импорт
  идемпотентен (ключ записи — источники, для своих слов — `kind`+`lang`+`headword_key`).
