# 01. Архитектура

Модульный монолит: Rust владеет данными, правилами и проверками, Svelte рисует готовые модели и
отправляет события. Решения и их обоснования — в `00_DECISIONS.md`.

## 1. Структура репозитория

Целевая структура. Подробная карта модулей с текущим статусом и задачами — `06_PROJECT_STRUCTURE.md`.

```
/
├─ CLAUDE.md
├─ justfile                      # единая точка входа для команд
├─ Cargo.toml                    # workspace
├─ package.json / vite.config.ts   # SvelteKit 3: конфиг Kit в vite.config.ts
├─ crates/
│  ├─ mpt-core/                  # домен, без IO и без Tauri
│  │  └─ src/{model,markup,tokenize,validate,quiz,srs,recognize,cards}/
│  ├─ mpt-storage/               # rusqlite, migrations/, repo/
│  ├─ mpt-importer/              # unzip, verify, install, update
│  ├─ mpt-services/              # tts/, llm/, secrets/, cache/ (feature-gated)
│  └─ mptc/                      # CLI: check | media | tts | build | watch; align — после MVP
├─ src-tauri/
│  ├─ src/commands/{app,library,reader,vocab,quiz,review,profile,settings,tts,games}.rs
│  ├─ src/state.rs               # AppState: db, paths, providers
│  ├─ src/error.rs               # AppError -> serde
│  ├─ src/protocols/mptgame.rs   # протокол для мини-игр (Фаза 7)
│  └─ capabilities/*.json
├─ src/                          # SvelteKit SPA
│  ├─ lib/ipc/                   # bindings.ts (generated) + client.ts (обёртки, обработка AppError)
│  ├─ lib/ui/                    # дизайн-система: Button, Card, Sheet, Popover, tokens.css
│  ├─ lib/features/
│  │  ├─ library/  reader/  player/  vocab/  quiz/  review/
│  │  ├─ profile/  settings/  parent-gate/  author/ (ADR-30)
│  │  ├─ canvas/   (Фаза 5)     games/ (Фаза 7)
│  ├─ lib/i18n/                  # Paraglide messages
│  └─ routes/                    # +layout.ts: export const ssr = false
├─ tools/mptc-tts/               # Python-помощник синтеза Piper для mptc (ADR-29), не в приложении
├─ courses/                      # исходники эталонных курсов
│  ├─ sample-en/  sample-math/
├─ games/                        # исходники мини-игр (отдельные Vite-проекты)
├─ schemas/                      # JSON Schema (генерируется из mpt-core)
├─ tests/e2e/                    # WebdriverIO + tauri-driver
└─ docs/
```

## 2. Слои и зависимости

```
Svelte features ──> lib/ipc (generated) ──IPC──> src-tauri commands
                                                   │
                         ┌─────────────────────────┼───────────────────────┐
                         ▼                         ▼                       ▼
                   mpt-storage               mpt-importer             mpt-services
                         │                         │                       │
                         └──────────────> mpt-core <───────────────────────┘
                                             ▲
                                           mptc (CLI)
```

Правила:
- `mpt-core` не зависит ни от одного другого крейта проекта и не делает IO (кроме чтения байтов,
  переданных вызывающим). Всё в нём детерминировано и покрыто unit-тестами.
- Команда Tauri — 5–30 строк: достать состояние → вызвать сервис → вернуть DTO. Логики в командах нет.
- Фичи фронтенда не импортируют друг друга напрямую; общее — через `lib/ui` и `lib/ipc`.

## 3. Ключевые потоки данных

### 3.1 Импорт курса
```
UI (за ParentGate): диалог выбора файла (tauri-plugin-dialog) → path
 → cmd library_import(path, onProgress: Channel<ImportProgressDto>)      (ADR-31)
   → library::import (src-tauri, замок библиотеки, spawn_blocking)
     → importer::stage_package: лимиты, белый список путей, manifest (format_version →
       min_app_version → строго), хэши при распаковке в import-staging/, строгий JSON
     → importer::check_upgrade(строка курса из БД): install | update | unchanged | downgrade
     → StagedPackage::activate: rename → courses/<id>/<version>-<hash12>/
     → storage::Courses::install (одна транзакция; retire пропавших, aliases)
     → ActivatedInstall::commit (удалить прежний каталог) | rollback при ошибке БД
 ← ImportResultDto | AppError{code: "import.*" | "db.*"}
```

### 3.2 Открытие урока
```
cmd get_lesson(course_id, lesson_id) → CompiledLesson (AST + абсолютные пути медиа)
UI: LessonRenderer рендерит блоки; токены — <span data-tid="s0.w1">
cmd get_entry(uid) по клику → EntryCard (перевод, IPA, правила, примеры, статус в словаре)
```

### 3.3 Караоке
```
AudioPlayer (Svelte 5 class, .svelte.ts):
  bytes = cmd course_media(course_id, lesson.audio)   (ADR-12, T-004.4: единый путь на всех ОС)
  src = URL.createObjectURL(new Blob([bytes], {type: 'audio/mp4'}))  — revoke при уходе с урока
  rAF loop: t = audio.currentTime → binarySearch(timeline, t) → activeTid
  при смене activeTid: снять класс с предыдущего span, поставить на новый (без ре-рендера дерева)
  click(span) → audio.currentTime = token.t[0]
  shadowing: пауза на sentence.end, продолжение по кнопке или пробелу
```
`timeline` — плоский отсортированный массив `{start, end, tid}`, строится один раз при загрузке урока.

`course_media(course_id: String, path: String) -> Result<tauri::ipc::Response, AppError>`
(T-304): `path` — относительный путь медиа из DTO пакета (`media/<hash>.m4a`); принимается
только файл из манифеста активной версии курса с расширением `.m4a` (иначе
`app.invalid_argument`; нет курса — `db.not_found`); файл > 32 МиБ — `app.invalid_argument`.
Ответ — сырые байты (`tauri::ipc::Response`, без JSON). Аудио слов (T-305) и заданий идёт той же
командой. `convertFileSrc` для аудио не используется: на WebKitGTK `asset://` не играет.

### 3.4 Изучение и повторение
```
"Изучать" → cmd vocab_add(profileId, uid, lessonId?) → VocabAddedDto; cards по templates_for
Сводка:     cmd review_stats(profileId, utcOffsetMin) → ReviewStatsDto
Повторение: cmd review_next(profileId, {nativeLang, utcOffsetMin}) → ReviewCardDto | null
              { cardId, quiz: QuizItemViewDto, attempt, maxAttempts, isRepeat, progress }
            cmd review_answer(profileId, cardId, answer | null («не знаю»), {durationMs, hintUsed})
              → core::check_answer → SessionQueue::record_attempt
              → (первый показ окончен) rating_from_outcome → Scheduler::review → Cards::record_review
            ← ReviewAnswerDto { result: AnswerResultDto, retry, rating?, nextDueAtMs? }
            cmd review_prompt_audio(profileId, cardId) → ArrayBuffer (listen; Blob URL)
```
Сессия — в памяти `src-tauri`, одна на профиль; полный `QuizItem` остаётся в Rust (ADR-34).

### 3.5 Квиз урока / экзамен
```
cmd quiz_start(lesson | exam_id, seed) → QuizSession { items: QuizItemView[] (без правильных ответов!) }
cmd quiz_answer(session_id, item_id, answer, meta) → AnswerResult
cmd quiz_finish(session_id) → QuizSummary
```
**Правильные ответы не уходят во фронтенд до ответа** — проверка только в Rust. В IPC идёт
`QuizItemView` (без ответов и `targets`), полный `QuizItem` остаётся в Rust; ответ — `Answer`,
результат — `AnswerResult` (`mpt-core::model::quiz`, ADR-25).

## 4. IPC-контракт

- Все команды объявлены через `#[tauri::command] #[specta::specta]` и собираются в
  `src-tauri/src/commands/mod.rs`. Генерация — `just gen`.
- Нейминг: `domain_verb` (`library_import`, `vocab_add`, `review_next`).
- DTO — отдельные структуры (`*Dto`), а не внутренние модели хранилища.
- Ошибки: `AppError { code: AppErrorCode, message: String, details: Option<serde_json::Value> }`,
  где `AppErrorCode` — enum с точечной иерархией (`import.unsafe_entry`, `import.bad_manifest`,
  `db.not_found`, `quiz.session_expired`…). Тексты для пользователя UI берёт из i18n по `code`.
- События (Rust → UI): `tts_state`. Прогресс долгой команды — `tauri::ipc::Channel<T>`
  аргументом команды, а не глобальное событие (ADR-31 п. 6; `library_import`).
- Сериализация `AppErrorCode`: каждый вариант — `#[serde(rename = "domain.reason")]`, в TS это
  union строковых литералов. `client.ts` сопоставляет код с i18n-сообщением через исчерпывающий
  `switch` (проверка `never`), поэтому новый код без перевода ломает `pnpm check`.
- Стартовый набор кодов (Фаза 0): `app.internal`, `app.invalid_argument` (T-002);
  `db.failed`, `db.not_found`, `db.migration_failed`, `profile.invalid_name` (T-006).
  Новые коды добавляются вместе с командой, которой они нужны: `import.*` (T-201, ADR-31),
  `review.session_expired` (T-402, ADR-34).
- Результат команды в TS — `{ status: "ok", data } | { status: "error", error: AppError }`
  (`tauri-specta`); `client.ts` превращает его в `{ ok: true, data } | { ok: false, error }`.
- Генерация, версии и правило чисел в DTO (≤ 2^53, время — unix ms как `number`) — ADR-23.
- **`i64` → TS `number` (T-002):** `specta-typescript` 0.0.15 запрещает экспорт `i64`/`u64`/
  `usize`/`i128` (ошибка `BigIntForbidden`). Каждое такое поле DTO аннотируется явно:
  `#[specta(type = specta_typescript::Number)] pub built_at_ms: i64` (для `Option<i64>` —
  `#[specta(type = Option<specta_typescript::Number>)]`). Глобальный
  `Builder::dangerously_cast_bigints_to_number()` **не используется**: неаннотированное поле
  должно ронять `just gen`, а аннотация отмечает место, где действует правило «≤ 2^53».
- **Поля DTO в IPC — `camelCase`** (`#[serde(rename_all = "camelCase")]` на каждом `*Dto`):
  так же Tauri именует аргументы команд, в TS — `builtAtMs`, `dataDir`. Имена команд в
  `bindings.ts` — camelCase (`commands.appPing`), IPC-имя — snake_case (`app_ping`).
- **`AppError.details`** в TS — `unknown` (`#[specta(type = Option<specta_typescript::Unknown>)]`):
  `serde_json::Value` содержит `i64`/`u64` и не экспортируется; форма деталей зависит от кода,
  `client.ts` сужает её сам. Поле отсутствует в JSON, если деталей нет (в TS `details?: unknown | null`).
- **Без serde-фаз:** builder вызывает `disable_serde_phases()`, иначе тип с
  `skip_serializing_if` раздваивается на `X_Serialize`/`X_Deserialize`, а `X` становится их union.
  Единый тип описывает обе стороны: поля, которые различаются по фазам, становятся `?:`/`| null`.
- **Пути в DTO** — строки (`to_string_lossy`), только для отображения и `convertFileSrc`.
- **`just gen`** = `cargo run --locked -p mpt-app --features gen-bindings --bin gen_bindings`
  (бинарь за feature, чтобы не попасть в установщики, ADR-26): вызывает
  `mpt_app::export_bindings()` (тот же `specta_builder()`, что в `run()`), окно не создаёт.
  `just gen-check` = `just gen` + `node scripts/check-generated.mjs`: пустой
  `git status --porcelain -- src/lib/ipc/bindings.ts schemas/` (видит и неотслеживаемые файлы).
- **Команды стенда «Проверка платформы» (`platform_*`, T-004.5)** — в общем `bindings.ts`:
  `platform_prepare_media` (копирует встроенное аудио в `$APPDATA/courses/_spike/`) и
  `platform_media_bytes` (байты `speech.m4a` для Blob URL). Стенд есть во всех сборках и
  открывается ролью автора (§4a); новых `AppErrorCode` он не вводит.
- Пакет `src-tauri` называется `mpt-app` (lib + bin): `lib.rs` содержит `run()` и
  `specta_builder()`, `src/bin/gen_bindings.rs` экспортирует bindings без запуска окна.
- `Clock`: трейт `mpt_core::clock::Clock { fn now_ms(&self) -> i64 }` и фиктивные часы для тестов —
  в `mpt-core`; `SystemClock` — в `mpt-storage` (первый потребитель с IO). Вводится в T-003.

### 4.1 Профили и настройки (T-006)

Команды — `async fn` в `src-tauri/src/commands/{profile,settings}.rs`, все через
`AppState::with_db` (ниже). `profile_get` и `settings_delete` не вводятся, пока нет потребителя.

| Команда | Аргументы (TS) | Результат `data` | Ошибки |
|---------|----------------|------------------|--------|
| `profile_list` | — | `ProfileDto[]` (активные, по `createdAtMs`, `id`) | `db.*` |
| `profile_create` | `input: NewProfileDto` | `ProfileDto` | `profile.invalid_name`, `app.invalid_argument` (`avatar`), `db.*` |
| `profile_update` | `id: string, patch: ProfilePatchDto` | `ProfileDto` | как у create + `db.not_found` (нет или архивный) |
| `profile_archive` | `id: string` | `null` (повтор — не ошибка) | `db.not_found`, `db.*` |
| `settings_get` | `scope: string, key: string` | `JsonValue \| null` (`null` — не задано) | `app.invalid_argument` (`scope`, `key`), `db.*` |
| `settings_set` | `scope: string, key: string, value: JsonValue` | `null` | `app.invalid_argument` (`scope`, `key`, `value`), `db.not_found` (профиль scope), `db.*` |

`scope` — `"global"` или id профиля (`SettingsScope::parse`); `value: null` в `settings_set`
отвергается (`app.invalid_argument`, `{ field: "value" }`), потому что `null` в ответе
`settings_get` значит «не задано».

**DTO** (зеркала моделей `mpt-core`; в `mpt-core` нет `specta`, правило «DTO — не модели»):
`ProfileDto { id, displayName, avatar, uiLevel, createdAtMs: number }` (без `archivedAtMs`:
архивные в IPC не отдаются); `NewProfileDto { displayName, avatar, uiLevel }`;
`ProfilePatchDto { displayName?, avatar?, uiLevel? }` (`?: T | null`, отсутствие = без изменений);
`UiLevelDto = "junior" | "middle" | "senior"`; `JsonValue = unknown` — newtype над
`serde_json::Value` с `#[specta(type = specta_typescript::Unknown)]` (у specta rc.28 `Value`
содержит `i64`/`u64` и падает на `BigIntForbidden`, как `AppError.details`).

**Коды и `details`** (`impl From<StorageError> for AppError`, `src-tauri/src/error.rs`):

| `StorageError` | `code` | `details` |
|----------------|--------|-----------|
| `Sqlite`, `Corrupt`; сбой создания каталога / открытия при запуске | `db.failed` | — |
| `Migration` / `SchemaTooNew` | `db.migration_failed` | `{ reason: "migration" }` / `{ reason: "schema_too_new", found, supported }` |
| `NotFound` | `db.not_found` | `{ entity: "profile", id }` |
| `InvalidName` | `profile.invalid_name` | `{ reason: "empty" \| "forbidden_char" }` или `{ reason: "too_long", len, max }` |
| `InvalidAvatar` / `InvalidSettingsScope` / `InvalidSettingsKey` | `app.invalid_argument` | `{ field: "avatar" \| "scope" \| "key" }` |
| `SettingsValueTooLarge`; `value: null` | `app.invalid_argument` | `{ field: "value", len, max }` / `{ field: "value" }` |

Имя профиля в `message` и логи не попадает (только причина).

**Состояние** (`src-tauri/src/state.rs`):

```rust
pub struct AppState {
    db: Result<Arc<std::sync::Mutex<Db>>, AppError>, // Err — БД не открылась в setup
    clock: Arc<dyn Clock>,                          // SystemClock; в тестах FixedClock
    paths: AppPaths,                                // data_dir, db_file = data_dir/mpt.sqlite3
}
impl AppState {
    /// Клонирует Arc'и, выполняет `f` в `tauri::async_runtime::spawn_blocking` под замком.
    pub async fn with_db<T: Send + 'static>(
        &self,
        f: impl FnOnce(&Db, &dyn Clock) -> Result<T, AppError> + Send + 'static,
    ) -> Result<T, AppError>;
}
```

- `std::sync::Mutex` (без новой зависимости); отравленный замок снимается `into_inner` с
  `tracing::warn!` — транзакция `rusqlite` при панике откатывается в `Drop`. Ошибка `JoinHandle`
  (`tauri::Error`) → `app.internal`.
- `setup`: `app_data_dir()` (ошибка — `setup` падает: без каталога данных не работает и
  asset-scope) → `create_dir_all` → `Db::open`. Ошибка двух последних логируется
  `tracing::error!` и сохраняется в `db: Err(..)`: приложение стартует, каждая команда БД
  возвращает клон этой ошибки (`db.failed` / `db.migration_failed`), UI показывает её текст.
- `tracing`: `mpt_app::init_tracing()` в `main.rs` до `run()` — `tracing_subscriber::fmt()`
  в stderr, `INFO` (в debug-сборке `DEBUG`), `try_init` (повтор не ошибка). Без `env-filter`
  и файлов; файловые логи — отдельная задача.

**Тесты команд.** `tauri::test`/`mock_builder` не используются. Тело команды — один вызов
`state.with_db(move |db, clock| service_fn(db, clock, args)).await`; `service_fn` (`pub(crate)`,
тот же модуль) принимает `&Db`, `&dyn Clock` и DTO и тестируется на `Db::open_in_memory()` +
`FixedClock`. `AppState::with_db` — отдельные тесты через `tauri::async_runtime::block_on`
(успех, сохранённая ошибка открытия). Логика хранилища уже покрыта T-003 и не дублируется.

### 4.2 Библиотека (T-201)

Контракт — ADR-31; DTO — `src-tauri/src/commands/library.rs`, склейка — `src-tauri/src/library.rs`.

| Команда | Аргументы | Результат | Ошибки |
|---------|-----------|-----------|--------|
| `library_import` | `path: string` (абсолютный), `onProgress: Channel<ImportProgressDto>` | `ImportResultDto { course, outcome, retiredItems, retiredLessons }` | `import.*`, `db.*`, `app.invalid_argument` |
| `library_list` | `profileId: string` | `LibraryCourseDto[]` (по времени установки; уроки — как в манифесте, со статусом профиля) | `db.*` |
| `library_remove` | `courseId: string` | `null` | `db.not_found` (`{entity: "course", id}`), `db.*` |

`ImportProgressDto { phase: "checking" | "extracting" | "verifying" | "installing", done, total }`
(`total = 0` — неопределённый индикатор). Коды и `details` (UI сужает по `code`):

| Код | Когда | `details` |
|-----|-------|-----------|
| `import.io_failed` | файл не читается, нет места или прав | `{ context, kind: "not_found" \| "permission_denied" \| "storage_full" \| "other" }` |
| `import.not_a_package` | не zip / повреждён | — |
| `import.too_large` | лимиты ADR-31 п. 5 | `{ limit, actual, max }` |
| `import.unsafe_entry` | zip-slip, абсолютный путь, `\`, симлинк, каталог, дубликат, файл вне белого списка, перекрытие | `{ path, issue }` |
| `import.bad_manifest` | нет `manifest.json`, не разбирается, неверные поля | — |
| `import.unsupported_format` | `format_version` вне `[min, max]` | `{ found, min, max }` |
| `import.app_too_old` | `min_app_version` выше приложения | `{ required, current }` |
| `import.integrity` | состав файлов или хэши не совпадают с манифестом | `{ path, issue }` |
| `import.bad_content` | JSON содержимого не разбирается или ссылки неверны | `{ path }` |
| `import.downgrade` | установлена более новая версия | `{ installed, incoming }` |

## 4a. Безопасность WebView (Фаза 0)

- Capabilities окна `main`: только `core:default` и плагины, которые явно нужны фиче
  (`dialog` — с T-202). `fs` и `shell` не выдаются (ADR-11).
- Asset protocol включён, `scope`: `["$APPDATA/courses/**"]`.
- Стартовая CSP (`app.security.csp`; T-004 подтверждает или уточняет):
  `default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline';
  img-src 'self' asset: http://asset.localhost data: blob:;
  media-src 'self' asset: http://asset.localhost blob:; font-src 'self' data:;
  connect-src 'self' ipc: http://ipc.localhost; object-src 'none'; frame-src 'none'`.
  `'unsafe-inline'` в `style-src` нужен KaTeX (inline-стили); `unsafe-eval` запрещён.
  Итог T-004.4 (реализует T-004.6): `connect-src 'self' ipc: http://ipc.localhost` — SvelteKit
  запрашивает свой `/_app/version.json` при фокусе окна даже с `version.pollInterval: 0`
  (`updated.check()` на `focus`/`visibilitychange`, `@sveltejs/kit` 3.4), KI-026; в
  `vite.config.ts` — `sveltekit({ …, version: { pollInterval: 0 } })`, таймер опроса не нужен
  офлайн-приложению. `'self'` — только файлы самого приложения; asset- и внешние источники
  по-прежнему закрыты. Аудио курса — Blob (`media-src blob:`), `asset:` в `media-src`
  остаётся только для сравнения на стенде.
  `frame-src` расширяется для `mptgame:` только в Фазе 7.
- В `tauri dev` на десктопе CSP не применяется (WebView грузит `devUrl` напрямую). Проверки CSP
  (стенд «Проверка платформы», E2E T-007) выполняются на сборке `tauri build --debug`, а не
  только в dev.
- **Роль автора (ADR-30, T-008, T-004.5).** Витрина UI — `/author/ui`, стенд «Проверка
  платформы» — `/author/platform`. Обе страницы есть **во всех** сборках, а `load()` маршрута
  открывает их только при `global`/`app.role = "author"`, иначе — `redirect` на `/`. Пункт
  «Для авторов» появляется в навигации только в режиме автора, а в меню — карточки «Проверка
  платформы» и «Витрина UI». Ни feature-флага, ни cargo-feature, ни Vite-плагина у стенда нет.
- Dev-маршрут `/dev` доступен только при `import.meta.env.DEV` или в E2E-сборке (ниже); в
  `pnpm build` — 404, а его разметка (`ping-output`) в `build/` не попадает
  (`pnpm check:release-bundle`).
- **Предварительные сборки (T-409, ADR-26).** alpha = beta (ADR-30 п. 4): одна и та же
  release-сборка без feature-флагов и без `VITE_MPT_*`; стенд «Проверка платформы» есть в любой
  сборке и открывается ролью автора. `/dev` закрыт в обоих каналах. `pnpm check:release-bundle`
  проверяет, что страницы автора на месте (маркеры `showcase-buttons`, `platform-stand`), а
  разметки `/dev` (`ping-output`) нет. Команды стенда пишут и читают только встроенное тестовое
  аудио в `$APPDATA/courses/_spike/`, в сеть не ходят.
- **E2E-сборка (T-007).** `just build-e2e` = `tauri build --debug --no-bundle` с
  `VITE_MPT_E2E=1`: CSP действует, открыта только страница `/dev` (смоук жмёт `app_ping`).
  Отдельный флаг, а не
  `vite build --mode development`: бандл остаётся production-сборкой, а флаг открывает только
  этот маршрут. Витрина `/author/ui` и стенд `/author/platform` доступны во всех сборках;
  touch-targets включает режим автора через `settings_set` (ADR-30), открывает стенд и меряет
  кнопки витрины (T-005.4, T-008, T-004.5).
  Защита релиза: шаблон `/dev` обёрнут в условие из литералов сборки
  (`import.meta.env.DEV || import.meta.env.VITE_MPT_E2E === '1'`) и в `pnpm build` вырезается;
  `pnpm check:release-bundle` (в `just check`) падает, если в `build/` есть разметка `/dev`
  (маркер `ping-output`), и **требует** маркеры `showcase-buttons` и `platform-stand` страниц
  автора — иначе страница молча выпала бы из релиза. `load()` `/dev` отвечает 404
  (`devPageEnabled()` в `gate.ts`), а `/author/ui` и `/author/platform` перенаправляют ученика
  на `/`.
  Вырезается только разметка `/dev`: скрипт страницы (`DevState`) остаётся в чанке маршрута,
  но не исполняется. Тест `scripts/check-release-bundle.test.mjs` следит, что запрещённые и
  обязательные маркеры есть в исходниках, а окно оверлея совпадает с `tauri.conf.json`.
  Окно E2E-сборки задаётся оверлеем `src-tauri/tauri.e2e.conf.json` (`tauri build --config`,
  JSON Merge Patch: массив `app.windows` заменяется целиком, поэтому окно `main` в оверлее
  повторяет `tauri.conf.json`). Оверлей добавляет `additionalBrowserArgs` (только WebView2):
  аргументы wry по умолчанию (`--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection`)
  плюс `--remote-debugging-port=0 --enable-automation` и др. Причина (KI-025): msedgedriver
  включает отладку через `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`, а wry всегда задаёт
  `AdditionalBrowserArguments` через API, и env не применяется. `DevToolsActivePort` WebView2
  пишет в `WEBVIEW2_USER_DATA_FOLDER`, который msedgedriver задаёт и который учитывается.
  Релизная конфигурация и код `src-tauri` не меняются; порт отладки открыт только в E2E-бинаре.

## 5. Состояние фронтенда

- Svelte 5 runes. Состояние фичи — класс в `*.svelte.ts` (`class ReaderState { lesson = $state(...) }`),
  инстанс создаётся в компоненте-странице и передаётся через context.
- Глобальное: `session` (активный профиль, уровень UI, parentUnlocked с таймаутом), `settings`.
  `SessionState` (`lib/features/profile/session.svelte.ts`, T-005.3) создаёт корневой
  `+layout.svelte` и кладёт в context (`getSessionContext`). Пока профиль не выбран, маршруты с
  оболочкой показывают экран выбора (`SessionGate`); `/dev*` гейт не проходят. Последний
  профиль — настройка `global` / `session.last_profile_id` (строка-id): при запуске он
  предвыбран, но вход только явным выбором; архивный или удалённый id игнорируется. Уровень UI
  активного профиля — атрибут `data-ui-level` на `<html>`.
- Сетевых и файловых вызовов в компонентах нет — только методы state-классов, которые вызывают `lib/ipc`.

## 6. Дизайн-система для детей

- Токены в `lib/ui/tokens.css` (Tailwind v4 `@theme`): цвета палитры подсветки (`--hl-blue`…)
  в двух вариантах — обычный и для дальтоников.
- Минимальная зона нажатия 48 px; основной шрифт 18–22 px; Andika, опционально OpenDyslexic
  (ADR-15): токен `--font-reading`, переключается атрибутом `data-font` на `<html>`.
- Компоненты на Bits UI (Popover, Dialog, Tabs, Tooltip), стилизованные под детский UI.
- Навигация: боковая панель при ширине ≥ 900 px, нижняя панель — уже.
- Обратная связь: звук + анимация на верный и неверный ответ; всё отключаемо.

## 7. Платформенные абстракции

| Трейт | Desktop MVP | Позже |
|-------|-------------|-------|
| `SecretStore` | `keyring` | mobile secure storage plugin |
| `TtsProvider` | course audio (синтез Piper при сборке, ADR-29) | cloud, `tts` (system) + cache (T-604) |
| `LlmProvider` | — | OpenAI-compatible, Anthropic, Ollama |
| `Clock` | system | fake в тестах (SRS, сессии) |

## 8. Нефункциональные бюджеты

| Метрика | Бюджет |
|---------|--------|
| Холодный старт до экрана профилей | < 2 с |
| Рендер урока на 2000 токенов | < 200 мс |
| Кадр караоке (смена активного токена) | < 4 мс |
| Импорт курса 50 МБ | < 10 с, с прогрессом |
| Установщик desktop | < 25 МБ (без курсов) |
| JS-бандл (gzip) | < 400 КБ без KaTeX-шрифтов |
