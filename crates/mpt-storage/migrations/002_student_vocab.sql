-- 002_student_vocab: словарь ученика (ADR-32, docs/03_DATA_MODEL.md). Применённый файл не
-- редактируется (ADR-09). PRAGMA не пишутся: миграция идёт в транзакции при
-- `foreign_keys = ON` (Db::open), поэтому дочерние таблицы удаляются раньше родительских, а
-- `DROP TABLE` нигде не каскадирует в сохраняемые данные. После миграции — foreign_key_check.

-- 1. Запись словаря ученика: собственная копия данных, не зависит от курса.
CREATE TABLE vocab_entries (
  id                INTEGER PRIMARY KEY,
  profile_id        TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
  kind              TEXT NOT NULL CHECK (kind IN ('word','phrase','term','formula','constant','law','definition')),
  lang              TEXT,                         -- у word/phrase; иначе NULL (как content_items.lang)
  headword          TEXT NOT NULL,                -- для показа и поиска
  headword_key      TEXT NOT NULL,                -- mpt_core::model::vocab::headword_key(headword)
  data_json         TEXT NOT NULL,                -- LexiconEntry без aliases/audio/image
  audio             TEXT,                         -- '<sha256>.<ext>' в media/ профиля
  image             TEXT,
  user_edited       INTEGER NOT NULL DEFAULT 0 CHECK (user_edited IN (0,1)),
  origin_course_id  TEXT,                         -- источник данных; NULL — своё слово
  origin_entry_id   TEXT,
  added_at          INTEGER NOT NULL,
  updated_at        INTEGER NOT NULL,
  CHECK ((origin_course_id IS NULL) = (origin_entry_id IS NULL))
);
CREATE INDEX idx_vocab_entries_key ON vocab_entries(profile_id, kind, headword_key);
CREATE INDEX idx_vocab_entries_origin ON vocab_entries(origin_course_id, origin_entry_id);

-- 2. Происхождение: из каких курсов и уроков пришла запись. Без FK на courses — переживает
--    удаление курса.
CREATE TABLE vocab_sources (
  profile_id  TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
  course_id   TEXT NOT NULL,
  entry_id    TEXT NOT NULL,                      -- id элемента в курсе
  vocab_id    INTEGER NOT NULL REFERENCES vocab_entries(id) ON DELETE CASCADE,
  lesson_id   TEXT,
  added_at    INTEGER NOT NULL,
  PRIMARY KEY (profile_id, course_id, entry_id)
);
CREATE INDEX idx_vocab_sources_vocab ON vocab_sources(vocab_id);
CREATE INDEX idx_vocab_sources_course ON vocab_sources(course_id, entry_id);

-- 3. Перенос старого `vocab` и элементов, на которые есть карточки: одна запись на
--    (профиль, item_uid), без слияния между курсами. Медиа не копируются (SQL не видит
--    файлов): audio/image = NULL. headword_key — приближение lower(trim()) (только ASCII);
--    до релиза 0.1 строк в этих таблицах нет (UI словаря не существовал).
INSERT INTO vocab_entries (profile_id, kind, lang, headword, headword_key, data_json, audio,
                           image, user_edited, origin_course_id, origin_entry_id, added_at,
                           updated_at)
SELECT p.profile_id, ci.kind, ci.lang, ci.headword, lower(trim(ci.headword)),
       json_remove(ci.data_json, '$.aliases', '$.audio', '$.image'), NULL, NULL, 0,
       ci.course_id, ci.entry_id, p.added_at, p.added_at
FROM (
  SELECT profile_id, item_uid, MIN(added_at) AS added_at
  FROM (
    SELECT profile_id, item_uid, added_at FROM vocab
    UNION ALL
    SELECT profile_id, item_uid, COALESCE(last_review, due) FROM cards
  )
  GROUP BY profile_id, item_uid
) AS p
JOIN content_items AS ci ON ci.uid = p.item_uid
ORDER BY p.profile_id, p.added_at, p.item_uid;

INSERT INTO vocab_sources (profile_id, course_id, entry_id, vocab_id, lesson_id, added_at)
SELECT ve.profile_id, ve.origin_course_id, ve.origin_entry_id, ve.id, v.source_lesson, ve.added_at
FROM vocab_entries AS ve
LEFT JOIN vocab AS v
  ON v.profile_id = ve.profile_id
 AND v.item_uid = ve.origin_course_id || '/' || ve.origin_entry_id;

-- 4. Карточки ссылаются на запись ученика. `suspended` теперь — только ручная приостановка:
--    курс его больше не трогает, перенесённые карточки активны.
CREATE TABLE cards_new (
  id            INTEGER PRIMARY KEY,
  profile_id    TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
  vocab_id      INTEGER NOT NULL REFERENCES vocab_entries(id) ON DELETE CASCADE,
  template      TEXT NOT NULL,                    -- recognize | recall | listen | formula_meaning | ...
  stability     REAL,                             -- FSRS MemoryState; NULL = новая
  difficulty    REAL,
  due           INTEGER NOT NULL,
  reps          INTEGER NOT NULL DEFAULT 0,
  lapses        INTEGER NOT NULL DEFAULT 0,
  last_review   INTEGER,
  suspended     INTEGER NOT NULL DEFAULT 0,
  UNIQUE (profile_id, vocab_id, template)
);
INSERT INTO cards_new (id, profile_id, vocab_id, template, stability, difficulty, due, reps,
                       lapses, last_review, suspended)
SELECT c.id, c.profile_id, ve.id, c.template, c.stability, c.difficulty, c.due, c.reps,
       c.lapses, c.last_review, 0
FROM cards AS c
JOIN content_items AS ci ON ci.uid = c.item_uid
JOIN vocab_entries AS ve
  ON ve.profile_id = c.profile_id
 AND ve.origin_course_id = ci.course_id
 AND ve.origin_entry_id = ci.entry_id;

CREATE TABLE review_log_new (
  id            INTEGER PRIMARY KEY,
  card_id       INTEGER NOT NULL REFERENCES cards_new(id) ON DELETE CASCADE,
  ts            INTEGER NOT NULL,
  rating        INTEGER NOT NULL CHECK (rating BETWEEN 1 AND 4),
  elapsed_days  REAL NOT NULL,
  duration_ms   INTEGER,
  outcome_json  TEXT NOT NULL                     -- {correct, attempts, hints, answer}
);
INSERT INTO review_log_new (id, card_id, ts, rating, elapsed_days, duration_ms, outcome_json)
SELECT id, card_id, ts, rating, elapsed_days, duration_ms, outcome_json FROM review_log;

-- 5. Старые таблицы: сначала дочерние. RENAME переписывает REFERENCES в review_log_new.
DROP TABLE review_log;
DROP TABLE cards;
DROP TABLE vocab;
ALTER TABLE cards_new RENAME TO cards;
ALTER TABLE review_log_new RENAME TO review_log;
CREATE INDEX idx_cards_due ON cards(profile_id, suspended, due);
CREATE INDEX idx_review_log_card ON review_log(card_id);
