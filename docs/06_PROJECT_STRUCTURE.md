# 06. Структура проекта

Карта репозитория: где что лежит, что уже сделано, что появится и в какой задаче.
Архитектурные правила (слои, IPC, безопасность) — в `01_ARCHITECTURE.md`, решения — в
`00_DECISIONS.md`, задачи — в `04_ROADMAP.md`.

Статус: **есть** — код в `main` или в текущей ветке; **план T-xxx** — появится в указанной задаче.
Документ обновляется в той же задаче, которая добавляет, переносит или удаляет модуль.

## Обзор

```
/
├─ crates/            Rust: доменное ядро, хранилище, импорт, сервисы, CLI-компилятор курсов
├─ src-tauri/         Rust: приложение Tauri — команды IPC, состояние, конфигурация окна
├─ src/               Svelte 5: SPA — IPC-клиент, дизайн-система, фичи, маршруты
├─ messages/          Строки UI (Paraglide): ru.json, en.json
├─ static/fonts/      Шрифты Andika и OpenDyslexic (OFL-1.1) с источниками
├─ scripts/           Node-скрипты проверок и подготовки (часть `just check`)
├─ courses/           Исходники эталонных курсов                    (план T-107)
├─ schemas/           JSON Schema формата курса, генерирует `just gen` (T-101)
├─ games/             Исходники мини-игр                             (план T-703)
├─ tests/e2e/         E2E: WebdriverIO + tauri-driver (Linux, Windows)
├─ docs/              Документация: ADR, архитектура, формат, данные, роадмап, тесты
└─ .github/workflows/ CI: `just check` на Linux, Windows, macOS; `e2e` на Linux, Windows;
                      `prerelease.yml` — установщики alpha/beta на теге (ADR-26)
```

Поток данных: **Svelte** (рендер и события) → `src/lib/ipc/client.ts` → **IPC Tauri** →
`src-tauri/src/commands/*` (тонкие команды) → крейты `mpt-*` (логика) → DTO обратно в UI.
Правильные ответы и проверка остаются в Rust (CLAUDE.md, правило 6).

## Rust: `crates/`

Cargo workspace (`Cargo.toml`, edition 2024, Rust 1.100 — ADR-23). Зависимости только к
`mpt-core`; `mpt-core` не зависит ни от одного крейта проекта и не делает IO.

| Путь | Статус | Назначение |
|------|--------|------------|
| `crates/mpt-core/` | есть (каркас) | Доменное ядро: детерминированная логика без IO и без Tauri |
| `mpt-core/src/clock.rs` | есть (T-003) | `Clock` (`now_ms`), `FixedClock` для тестов |
| `mpt-core/src/model/` | есть (T-003, T-101) | `profile`; формат курса (`02_COURSE_FORMAT.md`, ADR-25): `common`, `course` (`CourseSource`, `Manifest`), `lexicon`, `lesson` (`CompiledLesson`, `Block`, `Inline`), `quiz` (`QuizItem`, `QuizItemView`, `Answer`, `AnswerResult`), `exam`; `schema` — список JSON Schema. `serde` + `schemars`, без `specta` |
| `mpt-core/tests/course_format_examples.rs` | есть (T-101) | Round-trip всех YAML/JSON-примеров из `02_COURSE_FORMAT.md` (читает документ), отказ на неизвестных полях |
| `mpt-core/src/markup/` | есть (T-102) | `parse_lesson` (`lesson.md` → `CompiledLesson` + медиа + диагностики `line:col`), `parse_yaml`; внутри: `diag` (`Pos`, `Diagnostic`, `LineIndex`), `source` (frontmatter, секции `:::`), `attrs`, `inline` (`RawInline`), `lexindex`, `blocks`, `reading` (ADR-04, ADR-27) |
| `mpt-core/src/tokenize/` | есть (T-102) | `tokenize`, `normalize`, `sentence_ends` — слова UAX #29 + правила ADR-27 (ADR-05) |
| `mpt-core/src/align.rs` | есть (T-108.3) | `align_sentence`, `split_interval`: интервалы слов по фонемам синтеза (ADR-29 п. 4) |
| `mpt-core/src/package.rs` | есть (T-106) | Чистая сборка пакета: `compile_exam` (пулы экзамена), `sha256_tag`, `content_hash` (`02_COURSE_FORMAT.md` §3.1) |
| `mpt-core/tests/golden/` | план T-102.6 | Golden-снапшоты `insta`: `lesson.md` → AST JSON |
| `mpt-core/src/validate/` | есть (T-103) | `check_course(&CourseSources) -> CheckReport` (ADR-28): `CourseDiagnostic` с файлом, `line:col`, кодом; внутри: `syntax` (BCP-47, id, semver, пути, glob, медиа), `items` (упражнение, экзамен, таймкод), `course` (весь курс) |
| `mpt-core/src/quiz/` | контракт T-401.1, реализация T-401.2 | `check_answer`, `view` (`QuizItem → QuizItemView`), `normalize`, числа `numeric` (ADR-14, ADR-33) |
| `mpt-core/src/rng.rs` | есть (T-401.1) | `SeededRng` (SplitMix64, заморожен): перемешивание по seed (ADR-33 п. 1) |
| `mpt-core/src/srs/` | план T-402 | Интервальное повторение FSRS, оценка из результата упражнения (ADR-08) |
| `mpt-core/src/cards/` | контракт T-401.1, реализация T-401.3 | Карточки SRS → `QuizItem`: наборы шаблонов, дистракторы по ярусам (ADR-07, ADR-32, ADR-33). Карточка слова в Popover — T-301/T-303 |
| `mpt-core/src/recognize/` | план T-502 | Распознавание рисунков `$Q` (ADR-19) |
| `mpt-core/src/clock.rs` | план T-003 | Трейт `Clock` и фиктивные часы для тестов |
| `crates/mpt-storage/` | есть (T-003) | SQLite (`rusqlite` bundled + `rusqlite_migration`): `Db::open`, прагмы, миграции `migrations/`, репозитории `profiles`, `settings`; `SystemClock`, `StorageError` |
| `crates/mpt-importer/` | контракт (T-201.1), реализация T-201.2–T-201.3 | Безопасный импорт `.mpt`: `stage_package` (лимиты, белый список путей, манифест, sha256), `CourseLayout`/`activate`/`sweep` (атомарная установка), `check_upgrade` (ADR-18, ADR-31) |
| `crates/mpt-services/` | есть (каркас) | Внешние сервисы: TTS-каскад (T-305), LLM (T-602), SecretStore (T-601), кэши |
| `crates/mptc/` | есть: `--version`, `--help`, `schema --out <dir>` (T-101), `check` (T-103), `media` (T-104), `tts` (T-108), `build` (T-106) | CLI-компилятор курсов: `check` (T-103), `tts` (T-108, ADR-29), `build` (T-106), `align` (T-105, после MVP) |
| `mptc/src/schema.rs` | есть (T-101) | `mptc schema`: пишет `schemas/*.schema.json`, удаляет устаревшие |
| `mptc/src/check.rs` | есть (T-103) | `mptc check <dir> [--json]`: снимок каталога → `check_course` → вывод (§2.2 формата) |
| `mptc/src/media.rs` | есть (T-104) | ffmpeg-конвейер медиа, кэш `.mptc-cache/media` |
| `mptc/src/course.rs` | есть (T-108.4) | `load_course`: снимок → `check_course` → разобранные уроки и экзамены (общая часть `tts` и `build`) |
| `mptc/src/build.rs` | есть (T-106) | `mptc build <dir> [-o <file>]`: озвучка → медиа → `manifest.json`/JSON/`media/` → детерминированный zip `<out>.tmp` → `<out>` |
| `mptc/src/tts/` | есть (T-108.4) | Озвучка Piper: запуск помощника, кэш `.mptc-cache/tts`, озвучка курса и `--say` (ADR-29) |
| `mpt-core/src/align/` | план T-108.3 | Выравнивание слов-токенов с фонемами Piper (позже — со словами WhisperX, T-105) |
| `tools/mptc-tts/` | есть (T-108.1) | Python-помощник синтеза (`piper-tts` закреплён), скачивание голосов с SHA-256; в приложение не входит |
| `mptc/tests/cli.rs` | есть | Интеграционные тесты бинаря: коды выхода, не-UTF-8 аргументы |
| `mptc/tests/fixtures/` | есть (T-103) | Курсы `good-minimal`, `build-sample` (T-106), `warn-unused`, `bad-*` — по одному коду ошибки на курс |

## Rust: `src-tauri/` (пакет `mpt-app`)

Приложение Tauri 2. Lib `mpt_app` + бинарь `my-personal-tutor`. Команды — 5–30 строк:
состояние → сервис → DTO.

| Путь | Статус | Назначение |
|------|--------|------------|
| `src/lib.rs` | есть | `run()` — запуск приложения (в `setup` — `AppState::open`); `init_tracing()`; `specta_builder()` — единый реестр команд для `run()` и генерации; `export_bindings()` |
| `src/main.rs` | есть | Точка входа: `init_tracing()`, затем `run()`, возвращает `ExitCode` |
| `src/error.rs` | есть | `AppError { code, message, details? }`, `AppErrorCode` (`app.*`, `db.*`, `profile.invalid_name`; новые коды добавляются вместе с командой), `From<StorageError>` |
| `src/commands/mod.rs` | есть | Сбор команд (`collect_commands!`), включая `platform_prepare_media`/`platform_media_bytes`; без feature-флагов |
| `src/commands/app.rs` | есть | `app_ping` (эхо), `app_info` (версия, ОС, архитектура, пути данных, время сборки) |
| `src/commands/library.rs`, `src/library.rs` | контракт (T-201.1), реализация T-201.5 | Библиотека: `library_import`/`library_list`/`library_remove`, склейка импортёра и `mpt-storage::Courses` (ADR-31) |
| `src/commands/platform.rs`, `src/platform.rs` | есть (T-004.5) | Стенд «Проверка платформы»: копирование встроенного аудио `speech.m4a`, байты медиа. Есть во всех сборках |
| `src/commands/profile.rs` | есть (T-006) | `profile_list/create/update/archive`, DTO профиля; сервисные функции `(&Db, &dyn Clock, …)` с тестами |
| `src/commands/settings.rs` | есть (T-006) | `settings_get/set`, `JsonValue`; `null` в `settings_set` отвергается |
| `src/commands/{library,reader,vocab,quiz,review,tts,games}.rs` | план T-201…T-702 | Команды фич |
| `src/state.rs` | есть (T-006) | `AppState { db, clock, paths }`, `AppPaths` (`data_dir/mpt.sqlite3`), `with_db` (`spawn_blocking` под замком) |
| `src/protocols/mptgame.rs` | план T-701 | Протокол `mptgame://` для песочницы мини-игр (ADR-17) |
| `src/bin/gen_bindings.rs` | есть | За feature `gen-bindings` (не попадает в установщики, ADR-26). `just gen`: пишет `src/lib/ipc/bindings.ts`, без окна |
| `build.rs` | есть | `tauri-build`; время сборки `MPT_BUILT_AT_MS`; манифест Windows для всех целей, включая тесты |
| `tauri.conf.json` | есть | Identifier `dev.rnd-center.mpt`, окно, CSP и asset scope (`01_ARCHITECTURE.md §4a`) |
| `tauri.dist.conf.json` | есть (T-409) | Оверлей предварительных сборок CI (`tauri build --config`, ADR-26): GStreamer в AppImage, зависимости `.deb`, ad-hoc подпись macOS. alpha и beta собираются одинаково (ADR-30 п. 4) |
| `capabilities/default.json` | есть | Права окна: только `core:default` |
| `windows-app-manifest.xml` | есть | Манифест Windows (Common-Controls v6) |
| `spikes/speech.m4a` | есть | Встроенное тестовое аудио стенда — запись Piper (AAC-LC); `speech.json` — её таймкоды в формате `mptc tts --say` |
| `tests/` | есть | Интеграционные тесты контракта ошибок |
| `icons/` | есть (временные) | Иконки шаблона Tauri — заменить до релиза (KI-004, T-408) |

## Фронтенд: `src/` (SvelteKit 3 SPA, Svelte 5 runes)

Конфигурация Kit — в `vite.config.ts` (Kit 3 не читает `svelte.config.js`), импорты — через `#lib/*`.

| Путь | Статус | Назначение |
|------|--------|------------|
| `app.html`, `app.css`, `app.d.ts` | есть | HTML-оболочка, подключение Tailwind и токенов, типы env (`VITE_MPT_E2E`) |
| `lib/ipc/bindings.ts` | есть, генерируется | Типизированные команды и DTO из Rust (`just gen`; руками не править) |
| `lib/ipc/client.ts` | есть | `call()` → `{ ok, data } \| { ok, error }`, нормализация ошибок, `errorMessage(code)` с исчерпывающим `switch`, `mediaSrc()`. Единственная точка входа фич в IPC |
| `lib/ui/tokens.css` | есть | Дизайн-токены Tailwind v4 `@theme`: цвета, шрифт `--font-reading`, размеры, зона нажатия |
| `lib/ui/fonts.css` | есть | `@font-face` Andika и OpenDyslexic; переключение `data-font="dyslexic"` |
| `lib/ui/*` компоненты | есть (T-005.1) | Button, IconButton, Card, ProgressBar, EmptyState, Toast, Dialog, Sheet, Popover; `motion.svelte.ts`; `index.ts` |
| `lib/i18n/locale.ts` | есть | Локаль ru/en: синхронизация `lang`/`dir` на `<html>`, смена языка |
| `lib/paraglide/` | генерируется, не в git | Скомпилированные сообщения Paraglide |
| `lib/features/shell/` | есть (T-005.2) | Оболочка: `AppShell` (nav + `<main>`), `AppNav` (ссылки с `aria-current`), `LayoutState` в `layout.svelte.ts` (`matchMedia` ≥ 900 px → боковая панель, иначе нижняя; context), `nav.ts` (пункты, активность), `NavIcon` (свои SVG); необязательный сниппет `account` (блок профиля в навигации) |
| `lib/features/profile/` | есть (T-005.3) | `SessionState` в `session.svelte.ts` (активный профиль, `uiLevel`, `data-ui-level` на `<html>`, `global`/`session.last_profile_id`; context), `ProfilePickerState` (список, предвыбор, создание, тексты ошибок `profile.invalid_name` по `details.reason`), `SessionGate` (выбор профиля до оболочки), `ProfilePicker`, `ProfileCreateForm`, `ProfileSwitch` (в навигации, читает `getLayoutState`), `Avatar` + `avatars.ts` (свои SVG, id = `profiles.avatar`, первый `fox`) |
| `lib/features/dev/` | есть | Состояние страницы `/dev`; gate dev-маршрута (`DEV` или `VITE_MPT_E2E`) |
| `lib/features/spikes/` | есть (T-004.5) | Стенд «Проверка платформы»: аудио, джиттер, караоке, перо, KaTeX, CSP; отчёт JSON |
| `lib/features/reader/katex-trust.ts` | есть | Безопасный рендер формул KaTeX: разрешён только `\htmlData`; постоянный код для T-302 |
| `lib/features/reader/` (остальное) | план T-302…T-304 | LessonRenderer, Popover карточки, AudioPlayer и караоке |
| `lib/features/{library,vocab,quiz,review,settings}/` | план T-201…T-406 | Фичи MVP |
| `lib/features/parent-gate/` | есть (T-005.4) | Родительский шлюз: `ParentGate.svelte`, `gate-state.svelte.ts` — пример на умножение, клавиатура, разблокировка на 10 мин, пауза 30 с после 3 ошибок |
| `lib/features/{canvas,games}/` | план T-501, T-702 | Планшет и песочница игр |
| `lib/features/author/` | есть (T-008) | Роль «Автор курсов» (`AppRoleState`, `global`/`app.role`), гейт маршрутов `/author/**` (ADR-30) |
| `routes/author/` | есть (T-008, T-004.5), план T-203 | Меню «Для авторов»: `/author/platform` (стенд проверок), `/author/ui` (витрина), позже T-203 |
| `routes/+layout.ts` | есть | `ssr = false` (SPA) |
| `routes/+layout.svelte` | есть | Корневой layout: стили, локаль, заголовок окна; `AppShell` для всех маршрутов, кроме `/dev` и `/dev/*` |
| `routes/+page.svelte` | есть | Стартовая страница (временная), внутри оболочки; ни один пункт навигации не активен |
| `routes/{courses,vocab,review,settings}/` | есть (T-005.2) | Разделы-заглушки с EmptyState; наполнение — T-301, T-401, T-402…; `/settings` закрыт ParentGate (T-005.4) |
| `routes/dev/` | есть, только DEV | Проверка IPC: `app_ping`, `app_info` |
| `test/` | есть | Настройка Vitest и хелперы mockIPC |

Граница IPC проверяется ESLint: `@tauri-apps/*` и `bindings*` разрешены только в `src/lib/ipc/`,
`@tauri-apps/api/mocks` — только в тестах.

## Локализация и ресурсы

| Путь | Назначение |
|------|------------|
| `messages/ru.json`, `en.json` | Строки UI; ключи во всех локалях обязаны совпадать (`scripts/check-messages.mjs`) |
| `project.inlang/` | Настройки Paraglide: локали, базовая `ru`, стратегия `localStorage` + `baseLocale` (ADR-20) |
| `static/fonts/andika/`, `opendyslexic/` | woff2 + `OFL.txt`; источники, версии и sha256 — `static/fonts/SOURCE.md` (ADR-15) |

## Сборка, проверки, CI

| Путь | Назначение |
|------|------------|
| `justfile` | Единая точка входа: `dev`, `build`, `build-e2e`, `check`, `gen`, `gen-check`, `fmt`, `lint`, `typecheck`, `test`, `offline`, `licenses`, `e2e`, `course-sample` (T-107). Windows — PowerShell 7 |
| `scripts/check-generated.mjs` | `gen-check`: сгенерированные файлы не изменены и не появились новые |
| `scripts/check-messages.mjs` | Полнота переводов во всех локалях |
| `scripts/check-no-external-urls.mjs` | Офлайн-сборка: в `build/` нет внешних URL (ADR-21) |
| `scripts/check-release-bundle.mjs` | Релизная сборка: в `build/` нет разметки `/dev` (`ping-output`), а страницы автора обязательны (маркеры `showcase-buttons`, `platform-stand`) |
| `scripts/third-party-notices.mjs` | `THIRD_PARTY_NOTICES.txt` предварительного релиза: пакеты Ubuntu в AppImage, Rust (`cargo-about`), npm, шрифты (ADR-26) |
| `licenses/about.toml`, `licenses/rust.hbs` | Конфигурация и текстовый шаблон `cargo-about` для нотисов Rust-крейтов |
| `scripts/release-meta.mjs` | Предварительные сборки (ADR-26): сверка тега с версией `Cargo.toml`/`package.json`, канал alpha/beta, описание релиза из `.github/prerelease-notes.md` |
| `scripts/check-npm-licenses.mjs` | Лицензии prod-зависимостей npm по allowlist ADR-24 |
| `scripts/prepare.mjs` | `pnpm install`: `svelte-kit sync` и компиляция Paraglide |
| `deny.toml` | `cargo deny check licenses`: allowlist лицензий Rust (ADR-24) |
| `.github/workflows/ci.yml` | `just check` на ubuntu-24.04 / windows-latest / macos-latest; job `e2e` на ubuntu-24.04 (`xvfb-run`, WebKitWebDriver) и windows-latest (msedgedriver по версии WebView2 раннера); actionlint; Windows-артефакт со спайками |
| `.github/workflows/prerelease.yml` | Предварительные сборки alpha/beta (T-409, ADR-26): тег `v*-alpha.*`/`v*-beta.*` → NSIS, AppImage + `.deb`, universal `.dmg` → черновик pre-release; `workflow_dispatch` — пробный прогон без публикации |
| `.github/prerelease-notes.md` | Шаблон описания предварительного релиза для тестировщиков |
| `pnpm-workspace.yaml` | Настройки pnpm: `allowBuilds` (install-скрипты `edgedriver`/`geckodriver` из `webdriverio` запрещены — драйверы ставятся отдельно) |
| `tests/e2e/support/app.mjs` | E2E: запуск `tauri-driver` и сессии WebdriverIO, песочница XDG-каталогов (Linux) |
| `tests/e2e/specs/*.e2e.mjs` | E2E-сценарии (`node:test`, `pnpm test:e2e`); `smoke.e2e.mjs` — окно, `/dev`, `app_ping` |
| `tests/e2e/README.md` | Установка драйверов (WebKitWebDriver, msedgedriver той же версии, что WebView2), запуск, переменные |
| `rust-toolchain.toml`, `.nvmrc`, `.node-version` | Версии toolchain: Rust 1.100.0, Node 24 (ADR-23) |
| `eslint.config.js`, `.prettierrc`, `rustfmt.toml`, `clippy.toml` | Линтеры и форматирование |

## Документация: `docs/`

| Файл | Содержание |
|------|------------|
| `00_DECISIONS.md` | ADR — обязательные решения |
| `01_ARCHITECTURE.md` | Слои, потоки данных, IPC-контракт, безопасность WebView |
| `02_COURSE_FORMAT.md` | Формат курса: исходники и скомпилированный пакет |
| `03_DATA_MODEL.md` | БД, миграции, прогресс |
| `04_ROADMAP.md` | Задачи, зависимости, приёмка |
| `05_TESTING.md` | Стратегия тестов, Definition of Done |
| `06_PROJECT_STRUCTURE.md` | Этот документ |
| `BUILDING.md` | Сборка и запуск на Windows, Linux, macOS; артефакты CI |
| `KNOWN_ISSUES.md` | Журнал известных проблем (S1–S4) |
| `qa/manual-checklist.md` | Ручной QA: смоук на macOS (нет `tauri-driver`), локальный прогон E2E |
| `spikes/raw/` | Сырые JSON со стенда спайков (Fedora 44 — T-004.1); сводный отчёт — план T-004.2 |

## Служебное

| Путь | Назначение |
|------|------------|
| `CLAUDE.md` | Инструкции для агентов Claude Code |
| `.claude/agents/`, `.claude/commands/` | Профили субагентов и команды `/task`, `/phase-plan`, `/review`, `/adr` |
| `CHANGELOG.md` | Изменения (Keep a Changelog) |
| `LICENSE` | GPL-3.0-or-later (ADR-24) |
