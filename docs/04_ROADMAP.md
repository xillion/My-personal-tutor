# 04. Роадмап и задачи для агентов

Каждая задача рассчитана на одну сессию Claude Code и один PR. Формат задачи:

- **ID / название** — `[ ]` не начата, `[~]` в работе, `[x]` готова (обновляет оркестратор).
- **Агент** — исполнитель; `qa-tester` и `code-reviewer` участвуют во всех задачах по процессу `/task`.
- **Зависит от** — задачи, которые должны быть `[x]`.
- **Размер** — S (до ~300 строк), M (~300–900), L (> 900: перед стартом разбить через `/phase-plan`).
- **Приёмка** — проверяемые условия. Задача не закрывается, пока они не проверены.

Параллельно можно вести задачи без взаимных зависимостей, каждую в своём git worktree.

**Пересмотр 2026-12-03 (`architect`, решения владельца):** озвучка уроков — синтез Piper при
сборке курса (ADR-29: новые T-108.1–T-108.4, T-105 — после MVP, T-106 зависит от T-108, T-305
упрощена), роли «Ученик»/«Автор курсов» и меню «Для авторов» (ADR-30: новая T-008, стенд
T-004 переносится на Piper и в меню — T-004.5).

---

## Фаза 0. Фундамент и снятие рисков

Цель: пустое, но правильно устроенное приложение собирается на трёх ОС; критичные
платформенные риски проверены до написания фич.

План пересмотрен `architect` 2026-11-26 (`/phase-plan Фаза 0`): добавлены T-000, T-006, T-007;
T-001, T-004, T-005 разбиты на подзадачи; команды из T-003 вынесены в T-006, потому что им нужен
`AppError` из T-002. Версии и механизм `just gen` — ADR-23, безопасность WebView — `01_ARCHITECTURE.md §4a`.
Задача с подзадачами закрывается, когда закрыты все её подзадачи и выполнена общая приёмка.
Задачи, где есть человек (T-004.3, Q-вопросы), помечены явно.

### [x] T-000 Инициализация репозитория — оркестратор · S
Зависит от: —
- `git init -b main`; `.gitignore` (`target/`, `node_modules/`, `build/`, `.svelte-kit/`, `dist/`,
  `.mptc-cache/`, `.claude/settings.local.json`, `.claude/.headroom*`), `.editorconfig`,
  `CHANGELOG.md` (Keep a Changelog, раздел `Unreleased`), `LICENSE` (полный текст GPL-3.0, ADR-24).
- Первый коммит: `docs/`, `CLAUDE.md`, `README.md`, `.claude/agents/`, `.claude/commands/`.
- Репозиторий публичный (ADR-24, Q-1). Remote создаёт человек; агент только добавляет его URL
  (`git remote add origin …`) и не пушит без подтверждения.

Приёмка: `git log --oneline main` — ровно 1 коммит; `git status --porcelain` пуст;
`git check-ignore .claude/settings.local.json` печатает путь; `LICENSE` — GPL-3.0.

### [x] T-001 Каркас монорепозитория — `architect` → `rust-core`, `svelte-ui` · L (разбита на T-001.1–T-001.4)
Зависит от: T-000

Общая приёмка: `just dev` открывает окно; `just check` зелёный локально (Linux) и в CI на
ubuntu/windows/macos. Сборка артефактов на теге перенесена в T-408, предварительные сборки — T-409.

#### [x] T-001.1 Cargo workspace и toolchain — `rust-core` · S
Зависит от: T-000
- `rust-toolchain.toml`, корневой `Cargo.toml` (edition 2024, resolver 3, `[workspace.package]`,
  `[workspace.dependencies]`, `[workspace.lints]`), `rustfmt.toml`, `clippy.toml` — всё по ADR-23;
  `license = "GPL-3.0-or-later"` в `[workspace.package]` (ADR-24).
- Крейты `mpt-core`, `mpt-storage`, `mpt-importer`, `mpt-services` (lib, один тест в каждом) и
  `mptc` (bin, `--version`). Зависимости между крейтами — строго по `01_ARCHITECTURE.md §2`.

Приёмка: `cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings &&
cargo test --workspace` зелёные; `cargo tree -p mpt-core -e normal` не содержит крейтов проекта
и `tauri`; `unwrap()` в не-тестовом коде даёт ошибку clippy с `-D warnings` (проверено один раз
вручную, отражено в PR).

#### [x] T-001.2 Tauri 2 + SvelteKit SPA — `svelte-ui` (+ `rust-core` для `src-tauri`) · M
Зависит от: T-001.1
- Скаффолд `create-tauri-app` (SvelteKit + TS) во временный каталог с переносом в корень;
  версии подняты до ADR-23 (Kit 3, Vite 8, TS 6). `src-tauri` — пакет `mpt-app` в workspace,
  lib + bin (`run()`, `specta_builder()` — заглушка до T-002).
- Добавить `mpt-storage`, `mpt-importer`, `mpt-services` в `[workspace.dependencies]` и в
  `[dependencies]` `mpt-app` (в T-001.1 их нет: cargo 1.100 предупреждает о неиспользуемых
  workspace-зависимостях). Временную dev-зависимость этих крейтов на `mpt-core` перевести в
  `[dependencies]` в первой задаче, где крейт начинает использовать `mpt-core`.
- `adapter-static` с `fallback: 'index.html'`, `src/routes/+layout.ts`: `export const ssr = false`.
  `tsconfig`: `strict`, `noUncheckedIndexedAccess`.
- `tauri.conf.json`: identifier `dev.rnd-center.mpt` (ADR-24; после первого релиза не меняется),
  CSP и asset scope по `01_ARCHITECTURE.md §4a`, capabilities только `core:default`.

Приёмка: `just dev` (или `pnpm tauri dev`, пока нет `justfile`) открывает окно со стартовой
страницей; `pnpm build` создаёт `build/index.html`; `cargo test -p mpt-app` компилируется и
проходит; `capabilities/*.json` не содержат `fs:`/`shell:`; `identifier` = `dev.rnd-center.mpt`;
`package.json` содержит `"license": "GPL-3.0-or-later"`.

#### [x] T-001.3 Фронтенд-инструменты — `svelte-ui` · M
Зависит от: T-001.2
- Tailwind v4 (`@theme` в `src/lib/ui/tokens.css`), Bits UI, Paraglide 3 (ru — по умолчанию, en),
  одно сообщение `app_title` на стартовой странице.
- Andika (woff2: regular, bold, italic, bold italic) локально в `static/fonts/andika/` вместе с
  `OFL.txt`; подключение через `@font-face`.
- OpenDyslexic (woff2: regular, bold, italic, bold italic) локально в `static/fonts/opendyslexic/`
  с файлом лицензии из официального дистрибутива (ожидается OFL-1.1 — сверить по файлу, не по
  памяти). В PR записать покрытие кириллицы и IPA; стек `font-family: "OpenDyslexic", "Andika"`.
- ESLint flat config + `eslint-plugin-svelte` + Prettier; `no-restricted-imports` для
  `@tauri-apps/api/core` вне `src/lib/ipc/**`; игнор `src/lib/ipc/bindings.ts` и `schemas/`.
- Vitest + jsdom + `@testing-library/svelte`; скрипты `lint`, `check` (svelte-check), `test`.
- Известная проблема из T-001.2: в `tauri dev` при первой загрузке scoped `<style>` компонента не
  применяется (vite-plugin-svelte 7.3 + Vite 8 отдаёт исходник `.svelte` вместо CSS для
  `?svelte&type=style&lang.css`; после первого HMR и в production всё корректно). Разобраться
  (обновление плагина / issue upstream) и проверить на стартовой странице после подключения Tailwind.

Приёмка: `pnpm lint && pnpm check && pnpm test` зелёные; тест Vitest через ESLint Node API:
файл-фикстура с импортом `@tauri-apps/api/core` в `src/lib/features/x/` даёт ошибку, тот же
импорт в `src/lib/ipc/` — нет; тест переключения локали ru/en для `app_title`; в `build/` нет
ссылок на внешние хосты (`rg -n "https?://" build/ --glob '*.{html,css}'` пуст, проверка
встроена в `just check`).

#### [x] T-001.4 `justfile` и CI — `rust-core` · S
Зависит от: T-001.3
- Рецепты: `dev`, `build`, `test`, `check`, `gen`, `gen-check`, `fmt`, `lint`, `e2e`,
  `course-sample`. До T-002 `gen` — заглушка, которая печатает «нечего генерировать» и возвращает 0;
  `e2e` и `course-sample` — заглушки с указанием задачи (T-007, T-107).
- `just check` = `cargo fmt --check` + clippy `-D warnings` + `cargo test --workspace` +
  `pnpm lint` + `pnpm check` + `pnpm test` + `gen-check` + проверка внешних ссылок (T-001.3).
- Рецепты работают на Windows (`set windows-shell` или кроссплатформенные команды).
- Из T-001.3: `just check` выполняет `pnpm build && pnpm check:offline` (скрипт требует готовый
  `build/`). Проверка лицензий npm — по `--prod` (ADR-24); dev-цепочка содержит разрешительные
  BlueOak-1.0.0 и Apache-2.0 WITH LLVM-exception — добавить их в allowlist для dev или не проверять dev.
- `.github/workflows/ci.yml`: матрица ubuntu-24.04 / windows-latest / macos-latest, системные
  зависимости Tauri по официальному списку prerequisites, кэш cargo и pnpm,
  `pnpm install --frozen-lockfile`, `just check`. Actions — с зафиксированными версиями.
  Репозиторий публичный (ADR-24): матрица из трёх ОС гоняется на каждом PR.
- Проверка лицензий зависимостей (ADR-24): `deny.toml` + `cargo deny check licenses` (инструмент
  `cargo-deny` в CI ставится как бинарь, в бандл не попадает) и проверка лицензий npm-пакетов
  (`pnpm licenses list --prod` + скрипт со списком разрешённых SPDX); обе входят в `just check`.

Приёмка: `just --list` показывает все рецепты; `just check` зелёный на Linux локально;
`actionlint` без ошибок; `cargo deny check licenses` зелёный; после появления remote CI зелёный на трёх ОС. Если remote ещё
нет, задача закрывается с пометкой «CI не прогонялся» в CHANGELOG, а прогон CI становится первым
пунктом следующей задачи.

### [x] T-002 Типизированный IPC и ошибки — `rust-core` (+ `svelte-ui` для `client.ts`) · M
Зависит от: T-001
- `tauri-specta`, `specta`, `specta-typescript` — точные версии из ADR-23; `specta_builder()`
  в `mpt-app`, бинарь `gen_bindings`; `just gen` пишет `src/lib/ipc/bindings.ts`.
- `AppError`/`AppErrorCode` по `01_ARCHITECTURE.md §4` (коды `app.internal`, `app.invalid_argument`).
- Способ экспорта `i64` как TS `number` (ADR-23) выбран, проверен на поле `AppInfoDto.built_at_ms`
  и описан в `01_ARCHITECTURE.md §4`.
- Команды `app_ping(message: String) -> Result<String, AppError>` (эхо; пустая строка —
  `app.invalid_argument`) и `app_info() -> Result<AppInfoDto, AppError>`
  (`version`, `os`, `arch`, `data_dir`, `courses_dir`, `built_at_ms`).
- `src/lib/ipc/client.ts`: `call()` → `{ ok: true, data } | { ok: false, error }`;
  `errorMessage(code)` — исчерпывающий `switch` по `AppErrorCode` с Paraglide-сообщениями.
- Dev-страница `/dev` (только `import.meta.env.DEV`) с кнопкой `app_ping` и выводом `app_info`.

- Из T-001.4: `gen-check` через `git diff --exit-code` не видит новые неотслеживаемые файлы —
  заменить на проверку `git status --porcelain -- src/lib/ipc/bindings.ts schemas/` (пустой вывод).

Приёмка: два подряд `just gen` дают нулевой `git diff`; `just gen-check` входит в `just check`
и падает, если `bindings.ts` устарел (проверено один раз вручную); Rust-тест: `AppError`
сериализуется в `{"code":"app.internal","message":"…"}` без `details`, если их нет;
Vitest + `mockIPC`: `call()` возвращает `ok` для `app_ping` и `error` с типизированным кодом;
добавление варианта в `AppErrorCode` без перевода ломает `pnpm check` (проверено вручную, описано
в PR); под `just dev` кнопка на `/dev` показывает ответ `app_ping`.

### [x] T-003 Хранилище и миграции — `rust-core` · M
Зависит от: T-001
- `mpt-core::clock` (`Clock`, `FixedClock` для тестов) и `mpt-storage::SystemClock`
  (`01_ARCHITECTURE.md §4`).
- `mpt-storage::Db::open(path)` / `Db::open_in_memory()`: прагмы до миграций, встроенная миграция
  `001_init.sql` из `03_DATA_MODEL.md` (без `PRAGMA` внутри файла).
- Репозитории `profiles` (list без архивных, get, create с uuid v7, update, archive) и `settings`
  (get/set/delete по `(scope, key)`, значение — JSON). Модели профиля — `mpt-core::model::profile`
  (`Profile`, `UiLevel`, `NewProfile`, `ProfilePatch`); правило имени: после trim 1–40 символов,
  без управляющих символов (проверка в `mpt-core`).

Приёмка: `cargo test -p mpt-storage` зелёный и включает тесты: миграции на пустой БД;
повторный `open` той же файловой БД идемпотентен (`user_version` = 1); `Migrations::validate()`;
`foreign_keys` = 1 и `journal_mode` = `wal` на файловой БД; CRUD профилей; архивный профиль не
попадает в list; невалидное имя отвергается; настройки двух профилей изолированы.
`cargo tree -p mpt-storage` не содержит `tauri`.

### [ ] T-004 Платформенные спайки — `svelte-ui` + `rust-core` + `qa-tester` + человек · L (разбита на T-004.1–T-004.5)
Зависит от: T-002

Пересмотр 2026-12-03 (ADR-29, ADR-30): стенд переписывается — озвучка образца — фрагмент Piper с
таймкодами слов, раздел системного TTS удалён, стенд живёт в меню «Для авторов» во всех сборках
(T-004.5). Прогоны T-004.2–T-004.3 — на стенде T-004.5 из обычной сборки. Порядок:
T-004.1 → T-004.5 → T-004.2 → T-004.3 → T-004.4.

Общая приёмка: отчёт `docs/spikes/2026-12-platforms.md` заполнен для Windows 10 и 11 и Linux
(Ubuntu 24.04 и Fedora); macOS — только автоматические проверки в CI, ручные строки помечены
«не проверено: нет устройства» и перенесены в чек-лист T-408 (ADR-24); по каждому провалу
записано решение (fallback или изменение ADR через `architect`).

#### [x] T-004.1 Стенд `/dev/spikes` — `svelte-ui` + `rust-core` · M
Зависит от: T-002
- Тестовое аудио: скрипт `scripts/make-spike-audio.sh` (локальный TTS `espeak-ng`/`say` +
  `ffmpeg`) создаёт ~30 с речи в `.m4a` (AAC-LC, моно, 64 kbps) и тот же звук в `.ogg` (Opus) для
  сравнения; файлы коммитятся в `src-tauri/spikes/` (источник — собственный синтез).
- Команды за feature `spikes`: `spike_prepare_media()` копирует файлы в
  `$APPDATA/courses/_spike/` и возвращает пути (проверяется настоящий asset scope из §4a);
  `spike_tts_voices()`, `spike_tts_speak(text, lang, rate)` через крейт `tts`.
- Страница с разделами: (1) аудио через `convertFileSrc` и через Blob URL: play, seek на 50 %,
  событие `ended`, `playbackRate = 0.75` с `preservesPitch`; (2) джиттер `currentTime` в rAF за
  10 с (p50/p95/max, мс); (3) TTS en/ru: список голосов, скорость; (4) `PointerEvent`:
  `pointerType`, диапазон `pressure`, число coalesced-событий; (5) KaTeX с `trust`, разрешающим
  только `\htmlData`, клик по части формулы показывает `data-t`; (6) счётчик нарушений CSP
  (`securitypolicyviolation`). Кнопка «Скопировать результат в JSON».
- Функция `trust` для KaTeX — постоянный код в `src/lib/features/reader/katex-trust.ts`
  (переиспользуется в T-302).

Приёмка: на Linux под `just dev` (с feature `spikes`) все шесть разделов выдают результат;
Vitest: `katex-trust` разрешает `\htmlData` и запрещает `\href`, `\url`, `\includegraphics`,
`\htmlStyle`, `\htmlClass`, `\htmlId`; в релизной сборке без feature `spikes` команды
`spike_*` отсутствуют в `bindings.ts`.

#### [x] T-004.5 Стенд проверок на Piper и в меню автора — `dsh` (`svelte-ui` + `rust-core`) · M
Зависит от: T-004.1, T-008 (фикстура озвучки — из контракта T-108, а не из T-108.4)
- Озвучка образца: `src-tauri/spikes/speech.m4a` + `speech.json` (формат `mptc tts --say`,
  `02_COURSE_FORMAT.md` §2.3; ~27 с en, Piper `en_GB-alba-medium`) уже закоммичены architect
  прототипом конвейера ADR-29 вместе с `src-tauri/spikes/README.md` (атрибуция); после T-108.4
  пересоздаются командой `mptc tts --say`. `speech.ogg` и `scripts/make-spike-audio.sh`
  удаляются.
- Раздел (3) TTS заменяется разделом «Караоке»: воспроизведение фикстуры, подсветка текущего слова
  по таймкодам (rAF + бинарный поиск, как T-304), клик по слову → seek; в отчёте — расхождение
  `currentTime` с таймкодом слова в момент смены подсветки (p50/p95, мс). Разделы (1), (2), (4),
  (5), (6) — без изменений.
- Перенос в меню автора (ADR-30 п. 4): маршрут `/author/platform`; удалить cargo-feature `spikes`,
  крейт `tts`, команды `spike_tts_*`, `bindings.spikes.ts`, `src/lib/ipc/spikes.ts` (обёртки — в
  `client.ts`), `VITE_MPT_SPIKES`, `SPIKES_STAND_BUILD`, плагин `stubSpikesStandInRelease`,
  `just build-spikes`, `pnpm check:alpha-bundle`; `spike_prepare_media`/`spike_media_bytes` →
  `platform_prepare_media`/`platform_media_bytes` в `bindings.ts`. `check-release-bundle`: маркеры
  страниц автора обязательны, `ping-output` запрещён. `prerelease.yml`: alpha = beta, без
  `libspeechd2`; `ci.yml` без `VITE_MPT_SPIKES`. Обновить `01_ARCHITECTURE.md` §4a, `BUILDING.md`,
  `06_PROJECT_STRUCTURE.md`, шаблон `.github/prerelease-notes.md`.

Приёмка: `just check` зелёный; в `bindings.ts` есть `platform_*` и нет `spike_*`; `cargo tree -p
mpt-app` без `tts`; `pnpm build` + `check:release-bundle` находит маркеры стенда и не находит
`ping-output`; Vitest: караоке-раздел подсвечивает слова в правильном порядке на фейковых часах;
E2E: в режиме автора `/author/platform` открывается, в режиме ученика — перенаправление на `/`;
ручная проверка на Linux в `just build` (без `--features`): все разделы дают результат.

#### [x] T-004.2 Прогон на Linux и шаблон отчёта — `qa-tester` · S
Зависит от: T-004.5
- Отчёт `docs/spikes/2026-12-platforms.md`: таблица «ОС/дистрибутив × проверка → результат,
  цифры, JSON», версии WebKitGTK/GStreamer; раздел «Караоке» — расхождение подсветки, мс.
- Linux: Ubuntu 24.04 (VM или CI-раннер с xvfb — только для проверок без звука) и Fedora
  (машина разработчика). Для AAC записать, какие пакеты GStreamer нужны
  (`gst-plugins-good`, `gst-libav` или аналоги) и есть ли декодер «из коробки».
- Linux: собрать AppImage со встроенным GStreamer (ADR-24) и прогнуть раздел (1) в нём на системе
  **без** установленного декодера AAC (чистая VM или контейнер с удалёнными плагинами).

Приёмка: строки Linux заполнены; для каждого провала описано воспроизведение.

#### [~] T-004.3 Прогон на Windows — человек (+ `qa-tester` вносит результаты) · S
Зависит от: T-004.2
- Человек ставит alpha-сборку (ADR-26) на Windows 10 и Windows 11, включает режим автора (ADR-30),
  открывает «Для авторов → Проверка платформы» и присылает JSON со страницы (караоке —
  на слух и глазами: подсветка не отстаёт и не опережает слово). Раздел (4) — с планшетом **Ugee M808** (перьевой планшет без экрана): записать
  `pointerType`, диапазон `pressure` и coalesced-события с включённым и выключенным Windows Ink в
  драйвере Ugee. Если повезёт — то же на Linux (Fedora), отдельной строкой.
- macOS: устройства нет (ADR-24) — ручные строки «не проверено», перенос в чек-лист T-408.
- `qa-tester` переносит результаты в отчёт.

Приёмка: строки Windows 10 и 11 заполнены, включая раздел (4) с Ugee M808; строки macOS помечены
«не проверено: нет устройства» с переносом в T-408.

#### [x] T-004.4 Решения по итогам спайков — `architect` · S
Зависит от: T-004.3 (решение владельца 2026-12-05: выполнена по прогонам Linux и Windows 10, не
дожидаясь Windows 11; T-004.3 остаётся `[~]` до прогона W11 владельцем, при расхождении решения
дополняются)
- Каждому провалу — решение: fallback (Blob URL и т. п.) или новый ADR (ADR-12 аудио, ADR-29
  озвучка и таймкоды, ADR-19 перо).
- Подтвердить или пересмотреть бандлинг GStreamer (ADR-24): точная опция конфигурации Tauri
  (по документации), состав плагинов и их лицензии, прирост размера AppImage; зависимости
  пакетов для `.deb`/`.rpm`. Затронутые задачи (T-104, T-108, T-304, T-501)
  получают уточнённую приёмку.
- Если AAC не работает даже в AppImage со встроенным GStreamer или караоке по таймкодам Piper
  заметно расходится со звуком на одной из ОС, задача **останавливается с вопросом человеку** (CLAUDE.md: спайк показал, что подход не
  работает). AAC без системных плагинов — ожидаемо и решается бандлингом, остановки не требует.

Приёмка: в отчёте нет провалов без решения; изменения ADR и роадмапа внесены в том же PR.
Итог: ADR-12 — единый путь аудио через Blob URL из байтов IPC (`course_media`), лимит 32 МиБ;
ADR-19 — на Linux перо работает как мышь (WebKitGTK не отдаёт `pen`, настройки нет),
`simulatePressure`; ADR-24 — `bundleMediaFramework` с белым списком плагинов (декодер AAC —
`faad`, без FFmpeg/fdk-aac), цель ≤ 100 МБ, зависимости `.rpm`; KI-026 — `pollInterval: 0` +
`connect-src 'self'`. Караоке по таймкодам Piper в пределах кадра на всех ОС — ADR-29 без
изменений. Реализация конфигурации — T-004.6; macOS — T-408.

#### [x] T-004.6 Поставка GStreamer и CSP по итогам спайков — `dsh` · S
Зависит от: T-004.4
- `scripts/stage-gst-plugins.sh`: каталог-витрина из белого списка ADR-24 (имя файла плагина
  определяется `gst-inspect-1.0 <элемент>`; на Ubuntu и Fedora), экспорт
  `GSTREAMER_PLUGINS_DIR`/`GSTREAMER_HELPERS_DIR`; `prerelease.yml` и `BUILDING.md` (локальная
  сборка AppImage на Fedora) используют его; на раннер ставится `gstreamer1.0-plugins-bad`
  (только ради `libgstfaad.so`). Проверка AppImage в `prerelease.yml`: есть `libgstfaad.so`,
  `libgstisomp4.so`, `libgstaudiofx.so`; нет `libgstlibav.so`, `libgstfdkaac.so`,
  `libavcodec*`, `libx264*`, `libx265*`; размер AppImage в логе, > 120 МБ — ошибка.
- Уведомления о лицензиях AppImage: фраза атрибуции FAAD2 (ADR-24).
- KI-026: `sveltekit({ …, version: { pollInterval: 0 } })` в `vite.config.ts`, CSP
  `connect-src 'self' ipc: http://ipc.localhost` в `tauri.conf.json` (`01_ARCHITECTURE.md` §4a).
- Строка L3 отчёта (Ubuntu 24.04): AppImage из CI в контейнере `ubuntu:24.04` без пакетов
  GStreamer-плагинов, `xvfb-run` + tauri-driver, как L2; заодно KI-034.

Приёмка: пробный прогон Prerelease зелёный, AppImage ≤ 120 МБ (цель ≤ 100 МБ), проверки
состава плагинов проходят; на стенде из этой AppImage без системных плагинов (L3) разделы
(1)–(3) по Blob: play, seek, `ended`, 0.75×, караоке p95 ≤ 17 мс; на стенде в сборке с CSP
(Linux) раздел (6) не показывает нарушений `connect-src` после фокуса окна; `just check` зелёный.

### [x] T-005 Оболочка UI и дизайн-система — `svelte-ui` · L (разбита на T-005.1–T-005.4)
Зависит от: T-001.3

Общая приёмка: навигация работает с клавиатуры; зоны нажатия ≥ 48 px подтверждены E2E-тестом
в реальном WebView (jsdom размеры не считает); выбранный профиль сохраняется между запусками.

#### [x] T-005.1 Токены и базовые компоненты — `svelte-ui` · M
Зависит от: T-001.3
- `tokens.css`: цвета, типографика (Andika, 18–22 px; токен `--font-reading`, вариант OpenDyslexic
  через `data-font="dyslexic"` на `<html>`, ADR-15), радиусы, отступы; палитра подсветки
  (`--hl-blue`, `--hl-green`, `--hl-orange`, `--hl-purple`, `--hl-red`) в обычном варианте и для
  дальтоников; повышенный контраст; `prefers-reduced-motion` и настройка «без анимаций»
  (атрибут на `<html>`).
- Компоненты в `src/lib/ui`: Button, IconButton, Card, ProgressBar, EmptyState, Toast, Dialog,
  Sheet, Popover (Dialog/Sheet/Popover — на Bits UI). Витрина `/dev/ui` (только DEV).

Приёмка: компонентный тест на каждый компонент (рендер, активация Enter/Space для кнопок,
закрытие Dialog/Sheet/Popover по Esc с возвратом фокуса); тест: при включённом «без анимаций»
у анимируемых компонентов нет transition-классов; тест: `data-font="dyslexic"` меняет
вычисленный `--font-reading`, а у `.katex` шрифт не меняется; строки — только через Paraglide.

#### [x] T-005.2 Layout и навигация — `svelte-ui` · S
Зависит от: T-005.1
- Маршруты `/courses`, `/vocab`, `/review`, `/settings` с EmptyState; боковая панель при ширине
  ≥ 900 px, нижняя — уже; активный пункт отмечен `aria-current="page"`.

Приёмка: компонентный тест: обход пунктов навигации `Tab`, активация `Enter` меняет маршрут;
тест переключения раскладки по ширине (через `matchMedia`-мок).

#### [x] T-005.3 Профили и состояние сессии — `svelte-ui` · M
Зависит от: T-005.2, T-006
- Экран выбора профиля (аватарки: собственный набор SVG без внешних лицензий, id совпадают с
  `profiles.avatar`, по умолчанию `fox`) и создания профиля (имя, аватар, уровень UI).
- `session.svelte.ts`: класс `SessionState` (активный профиль, уровень UI), передаётся через
  context. Последний профиль — в настройке `global` / `session.last_profile_id`; при запуске он
  предвыбран, но экран выбора показывается.

Приёмка: Vitest + `mockIPC`: создание профиля вызывает `profile_create` и делает его активным;
ошибка `profile.invalid_name` показывается дружелюбным текстом; при старте вызывается
`settings_get` и предвыбирается последний профиль; ручная проверка: перезапуск `just dev` —
последний профиль предвыбран.

#### [x] T-005.4 ParentGate и E2E-проверка размеров — `svelte-ui` (+ `qa-tester` для E2E) · S
Зависит от: T-005.1, T-007
- `ParentGate`: пример на умножение двузначного на однозначное, крупная цифровая клавиатура;
  разблокировка на 10 минут (часы инжектируются); после 3 неверных ответов — пауза 30 с.
  Шлюз — UX-барьер для ребёнка, а не защита от атакующего: команды Rust им не закрываются
  (зафиксировать в комментарии компонента).
- Из ревью T-005.2: E2E «клик по `a[href="/vocab"]` → `location.pathname === '/vocab'`, `aria-current` на пункте» — связку `+layout.svelte` ↔ роутер компонентные тесты не покрывают.
- E2E-тест на `/dev/ui` и экране профилей: `getBoundingClientRect()` ≥ 48×48 для Button,
  IconButton, пунктов навигации, клавиш ParentGate, аватарок.

Приёмка: Vitest с фиктивными таймерами: верный ответ разблокирует, через 10 мин 1 с блокировка
возвращается; неверный ответ не разблокирует; 3 ошибки → кнопки неактивны 30 с; E2E-тест
размеров зелёный в `just e2e` на Linux.

### [x] T-006 Команды профилей и настроек — `rust-core` · S
Зависит от: T-002, T-003
- `AppState { db: Mutex<Db>, clock, paths }`; БД `app_data_dir()/mpt.sqlite3` открывается в
  `setup`; ошибка миграции логируется (`tracing`) и даёт `db.migration_failed`.
- Команды (через `spawn_blocking`): `profile_list`, `profile_create`, `profile_update`,
  `profile_archive`, `settings_get(scope, key)`, `settings_set(scope, key, value)`; DTO
  `ProfileDto`; коды `db.failed`, `db.not_found`, `profile.invalid_name`. Затем `just gen`.

Приёмка: команды — тонкие (≤ 30 строк), логика покрыта тестами T-003; `bindings.ts` обновлён,
`just gen-check` зелёный; ручная проверка: после первого запуска файл БД существует по пути
из `app_info.data_dir`; профиль, созданный через `/dev`, виден после перезапуска.

### [x] T-007 Каркас E2E — `qa-tester` · M
Зависит от: T-002
- WebdriverIO + `tauri-driver` в `tests/e2e/`; `just e2e` собирает debug-бинарь
  (`tauri build --debug --no-bundle`) и запускает тесты.
- Смоук-тест: окно открылось, на `/dev` кнопка `app_ping` показывает ответ.
- Отдельный CI-job `e2e` на ubuntu (xvfb + WebKitWebDriver) и windows (msedgedriver той же версии,
  что WebView2). macOS — только ручной чек-лист (`tauri-driver` не поддерживает macOS).

Приёмка: `just e2e` зелёный на Linux локально; CI-job `e2e` зелёный на ubuntu и windows после
появления remote; шаги установки драйверов описаны в `tests/e2e/README.md`.
Снимает риск E2E-01 (T-407) заранее.

### [x] T-008 Режим «Автор курсов» и меню «Для авторов» — `dsh` (`svelte-ui`) · M
Зависит от: T-005.3, T-005.4, T-006
Решение владельца 2026-12-03, ADR-30.
- `src/lib/features/author/`: `AppRoleState` (роль из `settings` `global`/`app.role`, по умолчанию
  `student`), функция-гейт для `load()` маршрутов `/author/**` (не автор → `redirect` на `/`).
- Экран `/settings`: раздел «Режим автора» — включение за `ParentGate`, выключение без шлюза.
- Навигация: пункт «Для авторов» (`/author`) только в режиме автора; страница `/author` —
  список инструментов (карточки-ссылки ≥ 48 px).
- Витрина `/dev/ui` → `/author/ui` во всех сборках (условие сборки и маркер `dev-ui-buttons` из
  запретов `check-release-bundle` убрать, маркер становится обязательным); E2E зон нажатия
  включает режим автора через `settings_set` и открывает `/author/ui`. Стенд переносит T-004.5.

Приёмка: Vitest + `mockIPC`: без настройки роль `student`, пункта меню нет; включение требует
верного ответа шлюза и пишет `settings_set('global','app.role','author')`; выключение пишет
`student` без шлюза; неизвестное значение → `student`; `load()` `/author/ui` в режиме ученика
перенаправляет на `/`. E2E (`just e2e`): режим автора → пункт «Для авторов» → `/author/ui`, зоны
нажатия ≥ 48 px; `pnpm build` + `check:release-bundle` зелёный (витрина в сборке, `/dev` нет).

---

## Фаза 1. Модель контента и компилятор курсов

Цель: из исходников эталонного курса собирается валидный `.mpt`.

### [x] T-101 Доменные модели — `architect` · M
Зависит от: T-001, T-002 (версии `specta` и `just gen` из T-002)
- `mpt-core::model`: Manifest, CourseSource, LexiconEntry (по kind), Rule, CompiledLesson
  (Block/Inline), Timing, QuizItem (tagged union), ExamSpec, AnswerResult.
- `serde` (`deny_unknown_fields` для исходников), `schemars` → `schemas/*.json`, `specta` для DTO.
- Подкоманда `mptc schema --out schemas/`, подключённая к `just gen` (ADR-23).
- Документ `02_COURSE_FORMAT.md` сверен с кодом.

Приёмка: `just gen` генерирует схемы; тесты round-trip (serde) для примеров из `02_COURSE_FORMAT.md`.
Итог: решения — ADR-25; specta в `mpt-core` не добавлен (DTO — в `src-tauri`), YAML — `serde-saphyr`.

### [x] T-102 Парсер разметки и токенизатор — `rust-core` · L (разбита на T-102.1–T-102.6)
Зависит от: T-101
- Markdown: `pulldown-cmark` (GFM-таблицы, math) + собственный разбор `[..]{..}` и `::: kind {..}`.
- Токенизатор: `unicode-segmentation` + правила апострофов/дефисов/чисел по языку; разбиение на предложения.
- Присвоение `tid` (`s{N}.w{M}`), инвариант «склейка = исходник».
- Ошибки с позицией `line:col`. YAML frontmatter и `lexicon/*.yaml` — `serde-saphyr` (ADR-25).

Приёмка: golden-снапшоты для уроков эталонных курсов; тесты токенизатора из `05_TESTING.md`;
`proptest`: на произвольном вводе парсер не паникует.
План `architect` 2026-12-03: правила разбора — ADR-27; реализация — `dsh` по L3-спецификациям
(по одной на подзадачу), ревью и приёмка — по процессу `/task`. Эталонных курсов ещё нет (T-107),
поэтому golden-снапшоты T-102.6 — на фикстурах в духе `sample-en`/`sample-math`; T-107
добавляет снапшоты настоящих уроков.

#### [x] T-102.1 Контракт `markup` и `tokenize` — `architect` · S
Зависит от: T-101
- Публичные типы и сигнатуры `mpt-core::markup` (`parse_lesson`, `LessonContext`,
  `ParsedLesson`, `MediaUse`, `Diagnostic`/`DiagnosticKind` с кодами, `Pos`, `parse_yaml`) и
  `mpt-core::tokenize` (`tokenize`, `Token`, `normalize`, `Piece`, `sentence_ends`); внутренние
  модули со заглушками `todo!()`; конвейер `parse_lesson`; `LineIndex` и `parse_yaml` реализованы.
- `Sentence.paragraph` (ADR-27 п. 7), ADR-27, зависимости `pulldown-cmark`,
  `unicode-segmentation`, dev — `insta`, `proptest`.

Приёмка: `just check` зелёный; заглушки тестами не вызываются.

#### [x] T-102.2 Токенизатор — `dsh` · M
Зависит от: T-102.1
- `tokenize`, `normalize`, `sentence_ends` по ADR-27 п. 6–7.

Приёмка: тесты из `05_TESTING.md` (апострофы `don't`, `I'm`, `rock’n’roll`; дефисы; `3.14`,
`1,000`; «» и ""; кириллица + латиница; эмодзи); сокращения `Mr.`, `т.е.`, инициалы; `proptest`:
склейка токенов = вход, токены смежны и непусты, нет двух `space`/`punct` подряд, нет паники.

#### [x] T-102.3 Исходник: frontmatter, секции, атрибуты — `dsh` · M
Зависит от: T-102.1
- `source::split_frontmatter`, `source::scan_sections`, `attrs::parse_attrs` (ADR-27 п. 3–4).

Приёмка: табличные тесты на каждый код ошибки этих функций с ожидаемой позицией `line:col`
(незакрытый и вложенный контейнер, лишний `:::`, `game`, кавычки и `\"`, повтор ключа, `{}`,
нет `}`); `\r\n` и BOM; `proptest`: нет паники.

#### [x] T-102.4 Markdown → блоки, спаны, словарь — `dsh` · M
Зависит от: T-102.2, T-102.3
- `lexindex::LexIndex`, `blocks::{parse_markdown, parse_paragraphs, lower_container}`:
  подмножество Markdown, спаны и выделения, `math_block` с `{f=…}`, `\htmlData{t=…}`,
  `theory`/`callout`/`practice`, медиа (ADR-27 п. 1–4).

Приёмка: тесты на каждый блок и инлайн модели (кроме `reading`), на каждую ошибку
`markup.*` этих модулей с позицией; `\[` — текст; спан в ячейке таблицы.

#### [x] T-102.5 `reading`: предложения, `tid`, поиск слов — `dsh` · M
Зависит от: T-102.4
- `reading::build_reading` (ADR-27 п. 5–7), снятие `#![allow(dead_code)]` в `markup/mod.rs`.

Приёмка: `tid` сквозные по двум `reading`; `paragraph`; спан не делит предложение; слова в
спане с `w|p` без ссылки; предупреждения о словах — одно на форму; `markup.span_splits_word`;
`parse_lesson` на примере §1.2 формата даёт ожидаемый AST.

#### [x] T-102.6 Golden-снапшоты и свойства `parse_lesson` — `dsh` · S
Зависит от: T-102.5
- `crates/mpt-core/tests/golden/` — 3 фикстуры (`en-story`, `math-energy`, `errors`) и
  снапшоты `insta` (`assert_json_snapshot!`, файлы `.snap` в git); `proptest` для `parse_lesson`.

Приёмка: снапшоты стабильны (`cargo test` без `INSTA_UPDATE`); `proptest`: `parse_lesson` не
паникует на произвольной строке и на строках из алфавита разметки (`[]{}:$*\n` + слова); при
`Ok` все `tid` уникальны, `N` идут подряд с 0, `M` в каждом предложении — подряд с 0.

### [x] T-103 Валидатор и `mptc check` — `content-pipeline` · M
Зависит от: T-102
- Все правила из `02_COURSE_FORMAT.md §2`; ошибки и предупреждения с кодами.
- CLI `mptc check <dir>` с человекочитаемым выводом и `--json`.

Приёмка: набор «плохих» курсов в `crates/mptc/tests/fixtures/bad-*`, каждый даёт ожидаемый код ошибки.
Заметка ревью T-101: `numeric.answer`/`tolerance` — отвергать `.nan`/`.inf` (YAML их допускает,
serde — тоже); то же для `pass_ratio` (0–1) и таймкодов.
План `architect` 2026-12-03: правила, коды и вывод — ADR-28 и `02_COURSE_FORMAT.md` §2.1–2.2;
реализация — `dsh` по L3-спецификациям.

#### [x] T-103.1 Контракт `validate` — `architect` · S
Зависит от: T-102
- `mpt-core::validate`: `CourseSources`, `check_course`, `CheckReport`, `CourseDiagnostic`,
  `CourseDiagnosticKind` с кодами, `AUDIO_EXTENSIONS`/`IMAGE_EXTENSIONS`; внутренние `syntax`,
  `items`, `course` — заглушки `todo!()`. `Severity::as_str`/`Display`. ADR-28, §2.1–2.2 формата.

Приёмка: `just check` зелёный; заглушки тестами не вызываются.

#### [x] T-103.2 Синтаксис значений и проверки элементов — `dsh` · M
Зависит от: T-103.1
- `validate::syntax` (BCP-47, id, id курса, semver, `resolve_path`, `glob_match`, `media_kind`),
  `validate::items` (`check_quiz_item`, `check_exam_values`, `check_timing`); атрибут `lang` в
  `markup` — через `is_well_formed_lang` (ADR-28 п. 4).

Приёмка: табличные тесты на каждую функцию (валидные и невалидные теги: `zh-Hant-TW`, `es-419`,
`de-CH-1901` / `x-foo`, `en-a-bbb`, `e`; пути с `..`, `\`, `http:`); каждый код `quiz.*`,
`value.not_finite` (`.nan`, `.inf` из YAML), `exam.*`, `timings.invalid`; `proptest`: нет паники.

#### [x] T-103.3 Проверка курса целиком — `dsh` · M
Зависит от: T-103.2
- `validate::course::check`: загрузка YAML со `Spanned`, `parse_lesson` уроков, уникальность id,
  ссылки, переводы `ui_lang`, медиа, экзамены (glob, `pick`), правки таймкодов, неиспользуемые
  элементы, каскад (ADR-28 п. 2); снятие `#![allow(dead_code)]` в `validate/mod.rs`.

Приёмка: тест на каждый код §2.1 на курсе-снимке в памяти с позицией; каскад; корректный курс
в духе `sample-en` — без ошибок; детерминированный порядок.

#### [x] T-103.4 `mptc check` и плохие курсы — `dsh` · S
Зависит от: T-103.3
- `mptc check <dir> [--json]`: снимок каталога (лимиты, симлинки, скрытые), вывод §2.2, коды
  выхода; фикстуры `crates/mptc/tests/fixtures/{good-minimal,warn-unused,bad-*}`.

Приёмка: каждый `bad-*` даёт ожидаемый код и выход 1; `good-minimal` — 0 без диагностик;
`warn-unused` — 0 с `lexicon.unused_entry`; `--json` соответствует §2.2; нет каталога — выход 1.

### [x] T-104 Медиа-конвейер — `content-pipeline` · M
Зависит от: T-103
- ffmpeg: аудио → AAC `.m4a` моно, нормализация громкости; изображения → webp/png с ограничением размера.
- Контент-адресуемые имена, кэш в `.mptc-cache/` (не перекодировать неизменённое).
- Понятная ошибка, если `ffmpeg` не найден.

Приёмка: повторная сборка без изменений не вызывает ffmpeg; результат проигрывается в спайке T-004.
Итог: `mptc media <dir>`, `crates/mptc/src/media.rs`; T-108 подаёт в конвейер синтезированные WAV.
Итог T-004.4: `.m4a` из конвейера играет через Blob URL на Fedora, в AppImage без системного
GStreamer и на Windows 10; формат не меняется.

### [x] T-108 Озвучка синтезом Piper в `mptc` — `architect` → `dsh` · L (разбита на T-108.1–T-108.4)
Зависит от: T-104
Решение владельца 2026-12-03, ADR-29; формат — `02_COURSE_FORMAT.md` §1.1 («Озвучка
синтезом»), §2.1 (коды `reading.*`, `tts.*`), §2.3. Контракт (`TtsConfig`, `TTS_VOICES`,
`Manifest.tts_voices`) внесён вместе с ADR-29.

Итог T-004.4: караоке по таймкодам Piper отстаёт от звука в пределах кадра (p95 ≈ 15 мс) на
Fedora, в AppImage и на Windows 10, на слух совпадает — ADR-29 без изменений.

Общая приёмка: `mptc tts courses/<фикстура>` с настоящим Piper озвучивает `reading` en и ru и
слова словаря, покрытие ≥ 95% на тексте с `don't`, числами, дефисами и `Mr.`; повторный запуск
не вызывает Python; без Python или голосов — понятная ошибка и код выхода 1.

#### [x] T-108.1 Помощник Piper и его адаптер в `mptc` — `dsh` · M
Зависит от: T-104
- `tools/mptc-tts/`: `mptc_tts.py` (протокол v1: JSON stdin → WAV + JSON stdout, `--probe`),
  `requirements.txt` (закреплённый `piper-tts[alignment]==1.8.0`), `fetch_voices.py` +
  `voices.lock` (SHA-256 голосов белого списка), `README.md`.
- `crates/mptc/src/tts/helper.rs`: поиск Python (`MPTC_PYTHON`), голоса (`MPTC_TTS_VOICES`),
  встроенный помощник → `.mptc-cache/tts/`, запуск без оболочки, разбор ответа, кэш по ключу ADR-29 п. 5.
- Фикстуры ответа настоящего Piper (en, ru) для T-108.3.

Приёмка: тесты на фиктивном помощнике (скрипт вместо Python): запрос, разбор, ошибки (нет Python,
код выхода ≠ 0, битый JSON, чужая версия протокола), кэш-попадание без запуска; ручной прогон с
настоящим Piper записан в PR.

#### [x] T-108.2 Правила проверки озвучки — `dsh` · S
Зависит от: T-103 (контракт ADR-29; варианты `CourseDiagnosticKind` и `TtsConfig::voice_for`
внесены architect)
- `validate`: коды `reading.recorded_audio`, `tts.unknown_voice`, `tts.voice_lang_mismatch`,
  `tts.invalid_rate`, `tts.prompt_audio_silent`, ⚠ `tts.no_voice` (`02_COURSE_FORMAT.md` §2.1);
  фикстуры `bad-*` для `mptc check`; эталонный `good-minimal` без `audio=` в `reading`.

Приёмка: тест на каждый код с позицией; курс без `tts` и без `reading` — без новых диагностик.

#### [x] T-108.3 Выравнивание слов по фонемам `mpt-core::align` — `dsh` · M
Зависит от: T-108.1
- Чистая функция: фонемы слов + поток `(фонема, сэмплы)` предложения → интервалы слов
  (НОП без меток ударения и `^ $ _`, расширение до пауз, группы фонем для служебных слов,
  интерполяция остальных — `02_COURSE_FORMAT.md` §2.3); `split_interval` для спана с `say`.
  Контракт (`align_sentence`, `split_interval`, `WordSpan`, `MIN_COVERAGE`) внесён architect.
- Прототип architect на настоящем Piper: фикстуры T-108.1 — 20/20 (en) и 10/10 (ru); текст
  стенда (68 слов en: `Mr.`, `don't`, `7:30`, `3.5`, `twenty-one`, `well-known`) — 67/68;
  ru (34 слова: `т.е.`, `25`, `3-м`, `1,5`, `7:30`) — 34/34.

Приёмка: на фикстурах T-108.1 покрытие ≥ 95%, интервалы монотонны и внутри предложения;
табличные тесты (пропуск слова, лишняя фонема, редукция `ɪ`/`i`); `proptest`: нет паники.

#### [x] T-108.4 `mptc tts` и озвучка курса — `dsh` · M
Зависит от: T-108.1, T-108.2, T-108.3
- Сбор заданий из курса (`reading` без `audio`, `word`/`phrase` без `audio`), голос по языку,
  `say`, паузы, вызов помощника, таймкоды `t` у слов и предложений, `timings.override.yaml`,
  WAV → конвейер T-104; библиотечная функция для T-106; режим `--say … -o` (T-004.5).
- `just tts-setup` (venv `.venv-tts` + голоса в `.mptc-voices/`, оба в `.gitignore`); раздел
  `BUILDING.md` для авторов.
- Контракт для T-106 (`crates/mptc/src/course.rs`: `load_course`; `crates/mptc/src/tts/voice.rs`:
  `voice_course`, `say`, `SayDocument`) внесён architect с `todo!()`.

Приёмка: общая приёмка T-108; отчёт покрытия по урокам; `--say` пишет `.m4a` + `.json`.

### [x] T-106 Сборка пакета `mptc build` — `content-pipeline` · S
Зависит от: T-103, T-104, T-108
- Сборка `.mpt` по `02_COURSE_FORMAT.md §3`, sha256 файлов, `content_hash`, детерминированный zip
  (фиксированный порядок и время в записях); озвучка и таймкоды — T-108.4, `manifest.tts_voices`
  по использованным голосам.

Приёмка: две сборки одного источника (тёплый кэш `.mptc-cache`, ADR-29 п. 5) побайтно совпадают.

### [x] T-107 Эталонные курсы — `content-author` · M
Зависит от: T-103 (для проверки; писать можно с T-101), T-106 (сборка с озвучкой)
- `courses/sample-en`: 2 урока (теория + reading с аудио + practice), ≥ 20 слов, 3 фразы,
  4 правила чтения, вопросы всех типов MVP, 1 minor-экзамен.
- `courses/sample-math`: 1 урок (дроби или кинетическая энергия): формулы с `\htmlData`,
  6 терминов, `numeric` и `single_choice`.
- Озвучка — Piper при сборке (ADR-29): `tts` в `course.yaml`, без `audio=` в `reading`;
  `courses/*/LICENSE.md` называет голос и его лицензию.
- `just course-sample` собирает оба пакета в `dist/courses/`. Для E2E собранные пакеты
  **коммитятся** в `tests/e2e/fixtures/courses/*.mpt` (решение владельца 2026-12-03): CI не
  ставит Python и голоса; пакеты пересобираются локально командой `just course-sample` при
  изменении курсов или формата, а `just check` сверяет, что они собраны из текущих исходников
  (хеш исходников в манифесте или рядом).

Приёмка: `mptc check` без ошибок; содержание соответствует возрасту 8–11 лет (чек-лист в описании агента).

---

## Фаза 2. Импорт и библиотека

### [x] T-201 Импортёр — `rust-core` · L (разбита на T-201.1–T-201.5)
Зависит от: T-003, T-106
- `mpt-importer`: лимиты, zip-slip, проверка манифеста (сначала нестрого `format_version` и
  `min_app_version`, затем строго — ADR-25) и хэшей, атомарная установка,
  обновление с сохранением прогресса (ADR-18), удаление (retire).
- Команды `library_import(path)` с событиями прогресса, `library_list`, `library_remove`.

Приёмка: все тесты импорта из `05_TESTING.md`; импорт эталонного курса < 2 с.
План `architect` 2026-12-04: контракт и решения — ADR-31 (раскладка, откат, версии, лимиты,
канал прогресса), `01_ARCHITECTURE.md` §4.2, `03_DATA_MODEL.md` «Контракт курсов»; схема БД не
меняется. Реализация — `dsh` по L3-спецификациям; `code-reviewer` обязателен (импорт —
недоверенные данные, прогресс детей). T-201.2 и T-201.4 идут параллельно.

#### [x] T-201.1 Контракт импорта и библиотеки — `architect` · S
Зависит от: T-003, T-106
- ADR-31; `mpt-core::model::library`; `is_course_id`/`is_semver`/`is_valid_id` публичны;
  `mpt-importer` (`ImportError` и `LimitKind`/`EntryIssue`/`IntegrityIssue`, `Limits`,
  `stage_package`, `StagedPackage`, `CourseLayout`, `ActivatedInstall`, `sweep`,
  `remove_install_dir`, `check_app_version`, `check_upgrade`) и `mpt-storage::Courses` с
  заглушками `todo!()`; `AppErrorCode` `import.*` + `From<ImportError>`; DTO и команды
  `library_*` (возвращают `app.internal` до T-201.5); `bindings.ts`, `client.ts`, i18n кодов.

Приёмка: `cargo check --workspace --all-targets`, `pnpm check`, `gen-check` зелёные.

#### [x] T-201.2 Чтение и проверка пакета — `dsh` · M
Зависит от: T-201.1
- `mpt-importer`: `stage_package`, `check_app_version`, `check_upgrade` (ADR-31 п. 3–5);
  тестовый сборщик zip-фикстур в `tests/`.

Приёмка: тесты импорта из `05_TESTING.md` уровня пакета (валидный `sample-en.mpt` и
`sample-math.mpt`; битый JSON; нет обязательного файла; sha256; zip-slip; абсолютный путь;
`\`; симлинк; каталог; дубликат; лишний файл; zip-bomb по коэффициенту и по сумме;
перекрытие; неподдерживаемый `format_version`; `min_app_version`); при любой ошибке staging
пуст; `cargo test -p mpt-importer` и clippy зелёные.

#### [x] T-201.3 Атомарная установка на диске — `dsh` · S
Зависит от: T-201.2
- `CourseLayout::install_dir`, `StagedPackage::activate`, `ActivatedInstall::{commit,
  rollback}`, `sweep`, `remove_install_dir`, `Drop` для `StagedPackage` (ADR-31 п. 1–2).

Приёмка: тесты на временных каталогах: `activate` поверх остатка, `commit` удаляет прежнюю
версию и не трогает чужие пути, `rollback`, `sweep` не трогает `_spike` и `keep`.

#### [x] T-201.4 Репозиторий курсов — `dsh` · M
Зависит от: T-201.1
- `mpt-storage::Courses` (`list`, `get`, `install`, `remove`, `lesson_statuses`) по ADR-31
  п. 8–9 и `03_DATA_MODEL.md`.

Приёмка: тесты in-memory: установка, повторная установка, обновление с удалённым и
переименованным (`aliases`) элементом — `vocab`, `cards`, `review_log` сохранены и
перепривязаны; удаление → восстановление; изоляция профилей в `lesson_statuses`; откат
транзакции при ошибке.

#### [x] T-201.5 Склейка и команды `library_*` — `dsh` · M
Зависит от: T-201.3, T-201.4
- `src-tauri/src/library.rs`, тела команд, замок библиотеки и `CourseLayout` в `AppState`,
  `sweep` в `setup`, тесты отображения `ImportError → AppError`.

Приёмка: интеграционный тест: импорт `sample-en.mpt` в пустой каталог данных < 2 с (debug),
повторный импорт → `unchanged`, удаление → восстановление прогресса; `just check` зелёный;
ревью `code-reviewer` по всей T-201 без `blocker`/`major`.

### [ ] T-202 Экран библиотеки — `svelte-ui` · M
Зависит от: T-005, T-201
- Импорт через `tauri-plugin-dialog` (за ParentGate), карточки курсов, список уроков с прогрессом,
  удаление, пустое состояние, ошибки импорта человеческим языком.
- Контракт (architect, 2026-12-06): ADR-35; плагин `=2.8.4`, capability `dialog:allow-open`,
  `client.ts`: `pickCoursePackage`, `libraryImport` (канал прогресса), `libraryList`,
  `libraryRemove`; E2E-подмена диалога `window.__MPT_E2E_PICK__` только в `build-e2e`.

Приёмка: компонентные тесты с `mockIPC`; E2E: импорт обоих эталонных пакетов
(`tests/e2e/fixtures/courses/sample-*.mpt`) через UI за ParentGate, удаление;
`pnpm check:release-bundle` без `__MPT_E2E_PICK__`; ручная проверка нативного диалога.

### [ ] T-203 Dev-режим авторов — `content-pipeline` + `svelte-ui` · M (можно отложить)
Зависит от: T-201, T-302
- В меню «Для авторов» (ADR-30, T-008) — «Курс из папки»: открыть папку исходников; `mpt-core`
  компилирует на лету, file watcher перезагружает открытый урок; ошибки валидации — панелью
  поверх урока. Синтеза на клиенте нет (ADR-29): `reading` без готового аудио — без звука.

---

## Фаза 3. Умная читалка

### [ ] T-301 Команды чтения — `rust-core` · S
Зависит от: T-201
- Сначала ADR: экспорт AST урока в TS — зеркальные DTO или `specta` за feature в `mpt-core` (ADR-25, п. 3).
- `reader_get_lesson` (AST без поля `quiz`, абсолютные пути медиа), `reader_get_entry(uid)`
  (EntryCard + статус в словаре профиля), `progress_update`.

### [ ] T-302 LessonRenderer — `svelte-ui` · L
Зависит от: T-301
- Рендер всех типов блоков и инлайнов; токены — `<span data-tid>`; подсветка палитрой;
  `lang` на спанах; KaTeX (math и math_block, `\htmlData` → кликабельно); таблицы, изображения.
- Клик/тап/Enter по токену → событие `tokenActivate(ref | tid)`.

Приёмка: снапшот-тесты рендера эталонных уроков; бюджет 2000 токенов < 200 мс (бенчмарк в Vitest).

### [ ] T-303 Карточка элемента (Popover) — `svelte-ui` · M
Зависит от: T-302
- Слово: перевод, IPA, правило с подсветкой букв (`pattern`), пример, кнопка «Послушать»,
  кнопка «Изучать / В словаре». Термин/формула: определение, символ, единицы, формула.
- На узком экране — нижний Sheet вместо Popover.

### [ ] T-304 AudioPlayer и караоке — `svelte-ui` · M
Зависит от: T-302, T-004
- Класс `AudioPlayer` (play/pause/seek/rate, rAF, бинарный поиск), подсветка без ре-рендера,
  click-to-seek, режим shadowing, клавиши (пробел, ←/→ по предложениям).
- Источник аудио на всех ОС — Blob URL из байтов команды `course_media` (ADR-12 после T-004.4,
  `01_ARCHITECTURE.md` §3.3); команду реализует эта задача; `convertFileSrc` для аудио не
  используется. Blob URL освобождается при уходе с урока.

Приёмка: unit-тесты поиска; тест с фейковыми часами: правильная последовательность активных
`tid`; Rust-тесты `course_media`: файл из манифеста отдаётся байтами, путь вне манифеста, с `..`,
не `.m4a` и файл > 32 МиБ — `app.invalid_argument`, неизвестный курс — `db.not_found`; Vitest:
`URL.revokeObjectURL` вызывается при уничтожении плеера; ручная проверка на Linux (`just build`)
и Windows — play, seek, 0.75×, подсветка совпадает со словом на слух.

### [ ] T-305 Озвучка слов из курса — `rust-core` · S
Зависит от: T-301, T-004
Пересмотр 2026-12-03 (ADR-29): клиент не синтезирует, системный TTS — Фаза 6 (T-604).
- `mpt-services::tts`: трейт `TtsProvider` и единственная реализация `CourseAudioProvider`
  (аудио элемента из пакета).
- Команда `entry_audio(uid)` → относительный путь `.m4a` в пакете (для `course_media`, ADR-12 после
  T-004.4) или `AppError tts.no_audio`; фронтенд держит LRU-кэш до 100 Blob URL.

Приёмка: слово с аудио в курсе отдаёт путь, по которому `course_media` возвращает байты; без
аудио — `tts.no_audio`, кнопка «Послушать» скрыта (T-303).

---

## Фаза 4. Словарь, SRS, квизы — закрытие MVP

### [x] T-400 Словарь ученика — `rust-core` · M (разбита на T-400.1–T-400.4)
Зависит от: T-201
Решение владельца 2026-12-05, ADR-32: словарь — собственность ученика (копия данных элемента,
источники, медиа в каталоге профиля), карточки ссылаются на запись ученика, курс не
приостанавливает карточки. Миграция 002, `03_DATA_MODEL.md` «Контракт словаря ученика».

#### [x] T-400.1 Контракт — `architect` · S
- ADR-32, `002_student_vocab.sql` (ещё не в `MIGRATION_LIST`), `mpt-core::model::vocab`,
  `LexiconEntry::{lang, display_headword}`, `mpt-storage::Vocab` и `Courses::active_entry` с
  `todo!()`,
  `StorageError::InvalidVocabEntry` → `app.invalid_argument`.

#### [x] T-400.2 Миграция 002 и репозиторий `Vocab` — `dsh` · M
Зависит от: T-400.1
- Подключить 002 (`.foreign_key_check()`, `SCHEMA_VERSION = 2`); `headword_key`,
  `is_valid_media_name`; `Vocab::{add_from_course, list, get, edit, remove,
  referenced_media}`; убрать из `Courses::install/remove` запись в `vocab`/`cards` и
  `suspended` (переименование источников по псевдонимам — T-400.4).

Приёмка: тест миграции 001 → 002 с данными (записи, источники, id карточек и `review_log`
сохранены, `foreign_key_check` пуст); дедупликация по ADR-32 п. 3 (слияние двух курсов,
омонимы одного курса, `pos`, два кандидата); изоляция профилей; удаление курса не меняет
словарь и карточки; `cargo test -p mpt-storage -p mpt-core` и clippy зелёные.

#### [x] T-400.3 Медиа профиля и добавление из курса — `dsh` · S
Зависит от: T-400.2
- `src-tauri/src/vocab_media.rs`: копирование с SHA-256 (временный файл → `rename`), чтение
  байтов по имени, очистка по `referenced_media`, очистка при запуске;
  `src-tauri/src/vocab.rs::add_from_course` (элемент установленного курса → медиа → `Vocab`).

Приёмка: тесты на временных каталогах: повторное копирование идемпотентно, файл переживает
удаление курса, очистка не трогает чужие имена и упомянутые файлы, чтение отвергает имя вне
формата.

#### [x] T-400.4 Синхронизация при обновлении курса — `dsh` · M
Зависит от: T-400.3
- `Vocab::{course_sync_targets, sync_from_course}` (ADR-32 п. 4), вызов из
  `library::import` после коммита установки (ошибка — `warn`, импорт успешен), очистка медиа.

Приёмка: обновление курса меняет неправленую запись (данные, заголовок, медиа) и не меняет
правленую; псевдоним переименовывает источник и `origin`; элемент, исчезнувший из курса,
остаётся; интеграционный тест импорта `sample-en.mpt` → добавление слова → удаление курса →
слово и аудио доступны; `just check` зелёный.

### [x] T-401 Проверка ответов — `rust-core` · M (разбита на T-401.1–T-401.4)
Зависит от: T-101
- `mpt-core::quiz::check_answer(&QuizItem, &Answer) -> Result<AnswerResult, QuizError>` для
  всех типов MVP, нормализация, `numeric` с допуском (число — текстом, `2,5` и `2.5`).
- `QuizItem → QuizItemView` с перемешиванием плиток и колонок по seed (ADR-25, п. 2); тест: в
  JSON вида нет `answer(s)`, `accept`, `targets`, `explain`, порядок `tokens` не совпадает с ответом.
- Заметка ревью T-101 (`Answer::MatchPairs` по индексам) рассмотрена: остаются тексты, проверка
  мультимножеств (ADR-33 п. 3).
- Генерация `QuizItem` из карточки (`mpt-core::cards`) для шаблонов `recognize`, `recall`,
  `listen`, `formula_meaning`, `meaning_formula` (дистракторы — из словаря ученика того же
  kind/lang, при нехватке — из курсов-источников; ADR-32, ADR-33 п. 5–6).

Приёмка: табличные тесты; детерминированность генерации при фиксированном seed.

#### [x] T-401.1 Контракт — `architect` · S
- ADR-33; `mpt_core::rng::SeededRng` (реализован, эталонный тест); `Answer::quiz_type`,
  `CardTemplate::as_str`, `QuizItemView.template`; модули `quiz` (`check_answer`, `view`,
  `normalize`, `parse_number`, `numbers_match`, `format_number`, `QuizError`) и `cards`
  (`default_templates`, `is_applicable`, `templates_for`, `generate`, `card_view`,
  `DistractorPool`, `CardContext`, `CardQuiz`, `CardError`) с `todo!()`; `02_COURSE_FORMAT.md`
  (наборы `cards`, `$…$` в упражнениях).

#### [x] T-401.2 Проверка ответов и вид упражнения — `dsh` · M
Зависит от: T-401.1
- `quiz::{normalize, parse_number, numbers_match, format_number, check_answer, view}` по
  ADR-33 п. 2–4.

Приёмка: табличные тесты на каждый тип и правило нормализации/разбора чисел; тест «в JSON вида
нет полей ответа» для всех семи типов; порядок плиток/правой колонки не совпадает с ответом для
seed 0..200; одинаковый seed — одинаковый вид; `cargo test -p mpt-core`, clippy `-D warnings`.

#### [x] T-401.3 Генерация упражнений из карточек — `dsh` · M
Зависит от: T-401.2
- `cards::{default_templates, is_applicable, templates_for, generate, card_view}` по ADR-33
  п. 5–6.

Приёмка: табличные тесты на каждую строку таблицы ADR-33 п. 5; ярусы дистракторов (второй —
только при нехватке первого), отсев омонимов/омофонов/дубликатов; `NotEnoughDistractors`;
детерминированность при фиксированном seed; `check_answer` на сгенерированном упражнении с
`expected` даёт `correct`.

#### [x] T-401.4 Числа `numeric`: дроби, экспоненты, несколько полей — `dsh` · M
Зависит от: T-401.3. Контракт (architect, 2026-12-05): ADR-33 п. 3–4 (пересмотр),
`02_COURSE_FORMAT.md` §1.4, `NumericItem.answers`/`NumericField`/`NumberLiteral`/`NumericForm`,
`Answer::Numeric { values }`, `AnswerResult.fields`, `QuizBodyView::Numeric { fields }`; заглушки
`todo!()` в `quiz/numeric.rs` и `quiz::check_numeric`.
- `quiz::{Rational, parse_number, numbers_match, form_matches, expected_style, format_number}`,
  `check_numeric` (поля, `ordered: false` — наибольшее паросочетание), проверка `answer`/
  `tolerance` в `validate::items::check_numeric` (`quiz.invalid_number`, `quiz.zero_denominator`,
  `quiz.negative_tolerance`); снять `#[ignore = "T-401.4…"]` и вернуть `bad-tolerance` в
  `mptc/tests/cli.rs`.

Приёмка: табличные тесты грамматики и форматирования из спецификации (в т. ч. `1 1/2`, `0,(3)`,
`2/4` с `reduced`, `1,5·10^-3 м`, `10 000 000`, неупорядоченные корни); точность без `f64`
(`0,1 + 0,2`-случаи, 1/3 ≠ 0,333…3 без допуска); переполнение и показатель > 38 — не число, без
паники; `mptc check` на фикстурах с новыми кодами; все тесты из `#[ignore = "T-401.4…"]` зелёные;
`cargo test -p mpt-core -p mptc`, clippy `-D warnings`, `just gen-check`. Эталонные `.mpt`
пересобрать (`just course-sample`): в пакете `numeric` теперь пишется как `answers`.

- *После T-401 (в T-104/`mptc check` или отдельной задачей):* ошибка `lexicon.card_not_applicable`
  для `cards`, неприменимых к `kind` (`cards::is_applicable`).

### [~] T-402 SRS-движок — `rust-core` · M (разбита на T-402.1–T-402.4)
Зависит от: T-003, T-401, T-400
- Обёртка над `fsrs`, `rating_from_outcome` (ADR-08), дневные лимиты, очередь сессии с повтором ошибок.
- Репозитории `cards`, `review_log` (словарь — `Vocab`, T-400); трейт `Clock`.
- Команды `vocab_add/remove/list`, `review_stats`, `review_next`, `review_answer`.

Приёмка: симуляция 30 дней (см. `05_TESTING.md`); изоляция профилей.

#### [x] T-402.1 Контракт — `architect` · S
- ADR-34; `fsrs = "=6.6.2"`; модуль `mpt_core::srs` (+ `queue`), `mpt_storage::{Cards,
  ReviewLog, CardRow, CardCounts, ReviewRecord, ReviewLogEntry}`, `Db::cards()/review_log()`, `Courses::active_entries`, `quiz::reveal`;
  команды `vocab_*`, `review_*` (+ `review_prompt_audio`), DTO `commands::{vocab, review,
  quiz_dto}`, `DbId`, `AppState::reviews`, код `review.session_expired` (i18n ru/en); всё с
  `todo!()`; `03_DATA_MODEL.md` «Контракт SRS», `01_ARCHITECTURE.md` §3.4.

#### [x] T-402.2 Ядро SRS — `dsh` · M
Зависит от: T-402.1
- `mpt_core::srs`: `rating_from_outcome`, `median_ms`, `Scheduler::review`, `elapsed_days`,
  `day_start_ms`, `mastery`, `SessionQueue` (ADR-34 п. 1–4); `quiz::reveal` («не знаю»).

Приёмка: табличный тест ADR-08 (все строки + граница медианы, < 5 образцов); симуляция 30 дней
с `FixedClock` (`05_TESTING.md`): при верных ответах интервалы не убывают и растут, ошибка
даёт `Again` и интервал меньше прежнего, `lapses + 1`; очередь: повтор через 3–5 карточек,
лимит повторов, соседство записей, лимиты новых/повторений, детерминированность при seed;
`day_start_ms` для ±840 и отрицательного времени; `cargo test -p mpt-core`, clippy `-D warnings`.

#### [x] T-402.3 Репозитории `cards`, `review_log` — `dsh` · M
Зависит от: T-402.2
- `Cards::{ensure_for_entry, get, due, new_cards, list, counts, record_review}`,
  `ReviewLog::{day_counts, recent_durations, for_card}`, `Courses::active_entries` по
  «Контракту SRS».

Приёмка: тесты на in-memory БД: изоляция профилей во всех методах (чужая карточка —
`NotFound`, чужие строки не считаются), идемпотентность `ensure_for_entry`, атомарность
`record_review`, `day_counts` на границе суток, `Corrupt` при одной `NULL`; интеграционная
симуляция 30 дней через `Scheduler` + `Cards`; `cargo test -p mpt-storage`, clippy.

#### [ ] T-402.4 Команды и сессии — `dsh` · M
Зависит от: T-402.3
- `src-tauri`: `review::{stats, next, answer, prompt_audio}`, `vocab::{add_with_cards,
  remove, list}`, преобразования `quiz_dto`.

Приёмка: тесты сессии на `AppState` с `FixedClock` и in-memory БД: в JSON `review_next` нет
ответа (правило 6) до последней попытки; повтор ошибки; `review.session_expired`; профиль B не
видит и не отвечает на карточки профиля A; `vocab_remove` убирает карточки из сессии; JSON
DTO = JSON типов ядра (`quiz_dto`); `just check` зелёный.

### [ ] T-403 Сессии квизов и экзамены — `rust-core` · M
Зависит от: T-401, T-201
- `quiz_start/answer/finish` для урока и экзамена (`ExamSpec`: пулы, seed, pass_ratio, таймер),
  запись `quiz_attempts`, `exam_results`, `lesson_progress.best_score`.
- Ответы клиенту до проверки не отдаются.
- Озвучка вопроса (`QuizItemView.hasPromptAudio`, ADR-25 п. 2): команда `quiz_play_prompt(session_id, item_id)` — Rust сам находит аудио/TTS по `prompt_audio`, id элемента во фронтенд не уходит.

### [ ] T-404 QuizRunner — `svelte-ui` · L
Зависит от: T-403, T-005
- Реестр типов: `type → компонент`; компоненты: SingleChoice, MultiChoice, TypeAnswer,
  Assemble (тап по плиткам, не только drag), MatchPairs, Numeric (крупная цифровая клавиатура
  с запятой, минусом, `/` и пробелом для смешанного числа; по полю на элемент
  `QuizBodyView::Numeric.fields` с `label` и `unit`; инструкция i18n по `form`/`reduced`;
  подсветка верных/неверных полей по `AnswerResult.fields`), ListenChoose.
- Подсказка, вторая попытка, обратная связь (звук + анимация), экран итогов.
- Добавление нового типа = новый компонент + строка в реестре (задокументировать в `src/lib/features/quiz/README.md`).

Приёмка: компонентный тест на каждый тип (Numeric — одно и два поля, ввод `1 1/2` с экранной
клавиатуры); полный квиз эталонного урока проходится мышью и клавиатурой.

### [ ] T-405 Словарь и повторение (UI) — `svelte-ui` · M
Зависит от: T-402, T-404, T-303
- Экран «Словарь»: фильтры по kind/курсу, поиск, уровни усвоения (визуальная метафора: росток → дерево).
- Экран «Тренировка»: сколько карточек на сегодня, сессия через QuizRunner, итоги.
- Кнопка «Изучать» из T-303 подключена к `vocab_add`.

### [ ] T-406 Профили: экспорт/импорт прогресса и настройки — `rust-core` + `svelte-ui` · M
Зависит от: T-402
- Экспорт/импорт JSON (`03_DATA_MODEL.md`), за ParentGate.
- Экран настроек: уровень UI, скорость речи, лимиты SRS, контраст, анимации, шрифт (Andika / OpenDyslexic, ADR-15), язык UI.
- Лимиты SRS (ADR-34 п. 3): рекомендация для возрастной группы профиля рядом с полями и кнопка
  «как рекомендовано»; изменение — за `ParentGate`.

### [ ] T-407 E2E MVP — `qa-tester` · M
Зависит от: T-202, T-304, T-305, T-405, T-406
- WebdriverIO + `tauri-driver`, сценарий E2E-01 из `05_TESTING.md`, запуск в CI (Linux, Windows).
- `docs/qa/manual-checklist.md` для macOS и для аудио/TTS на всех ОС.

Приёмка: E2E-01 зелёный в CI. **→ Релиз 0.1 (MVP).**

### [x] T-409 Предварительные сборки alpha/beta — `architect` · S
Зависит от: T-007
Ранняя часть T-408 по запросу владельца (ADR-26): установщики для тестировщиков до релиза 0.1.
- Workflow `.github/workflows/prerelease.yml`: тег `vX.Y.Z-alpha.N`/`vX.Y.Z-beta.N` → сборка
  на windows-latest (NSIS), ubuntu-24.04 (AppImage с `bundleMediaFramework` + `.deb`), macos-latest
  (universal `.dmg`, ad-hoc подпись, «экспериментальная») → черновик GitHub Release с
  `prerelease: true` и `SHA256SUMS.txt`. Права записи — только у job публикации.
- alpha = release + feature `spikes` + `VITE_MPT_SPIKES=1` (`pnpm check:alpha-bundle`); beta —
  обычная релизная сборка (`pnpm check:release-bundle`). Изменено ADR-30: после T-004.5 стенд
  во всех сборках за режимом автора, alpha = beta.
- `scripts/release-meta.mjs`: fail-fast сверка тега с версией (`Cargo.toml` = `package.json`),
  описание релиза из `.github/prerelease-notes.md`. Версия — `0.1.0-alpha.1`.
- Пробный прогон без публикации: `workflow_dispatch` и push в `task/**` с изменением конвейера.

Приёмка: actionlint чистый; `just check` зелёный; пробные прогоны alpha и beta зелёные на трёх
ОС, артефакты скачиваются (`gh run download`), AppImage содержит `avdec_aac` (`libgstlibav.so`),
`.deb` зависит от `gstreamer1.0-libav`; неверный тег останавливает workflow до сборок (Vitest).
Тег и публикацию черновика выполняет владелец (`docs/BUILDING.md` §6a).
Проверено: пробные прогоны alpha (run 46356769019) и beta (run 46356780116) зелёные на трёх ОС,
артефакты скачаны. Job `publish` впервые выполнится на теге `v0.1.0-alpha.1`.

### [x] T-409.1 Исходники GPL/LGPL-пакетов AppImage в pre-release — `architect` · S
Зависит от: T-409
Решение владельца 2026-12-02 (ADR-26, KI-028): к каждому pre-release — архив исходников пакетов
Ubuntu, чьи библиотеки вшиты в AppImage; предложения «по запросу в течение трёх лет» нет.
- Атрибуция `.so` → пакет только по путям `/usr/lib`, `/lib*`; пакеты `google-chrome*`/
  `microsoft-edge*` в `appimage-packages.tsv` роняют сборку.
- Job `sources`: deb-src, `apt-get source --download-only <src>=<ver>` (запасной путь — Launchpad),
  несжатый `MyPersonalTutor-<версия>-linux-appimage-sources.tar` с `README.txt`; недоступная
  версия или архив > 2 ГиБ роняют job. Ассет черновика + `SHA256SUMS.txt`, строка в описании релиза.

Приёмка: actionlint и `pnpm test` зелёные; пробный прогон Prerelease на ветке зелёный, в TSV нет
пакетов браузеров, артефакт `prerelease-<канал>-sources` скачивается, размер в логе job.

### [ ] T-408 Релизная сборка 0.1 — `architect` · S
Зависит от: T-407, T-409, T-004.6
- Подписанные сборки (по возможности), `tauri-plugin-updater` (выключен по умолчанию);
  workflow `prerelease.yml` (T-409, ADR-26) расширить на стабильные теги `vX.Y.Z` (обычный
  release, не pre-release; MSI — по необходимости); собственные иконки приложения вместо
  временного логотипа Tauri из шаблона (`src-tauri/icons/`, T-001.2); Linux — `.rpm` с
  `bundle > linux > rpm > depends`: `gstreamer1-plugins-good`, `gstreamer1-plugins-bad-free`
  (ADR-24 после T-004.4) и решение по glibc AppImage (сборка на 24.04 требует glibc 2.39+;
  AppImage с GStreamer и `.deb` уже собирает T-409, состав плагинов — T-004.6),
- в известные ограничения: перо на Linux без нажима (ADR-19, KI-022); Windows N без Media
  Feature Pack — воспроизведение AAC не проверено,
- ручной прогон спайков T-004 и смоук-чек-листа на macOS (ADR-24: до релиза нужно устройство
  или доступ к нему; без прогона macOS-сборка помечается «экспериментальная»),
  README для родителей, известные ограничения.

---

## После MVP: записанное аудио

### [ ] T-105 Выравнивание `mptc align` для записанного аудио — `content-pipeline` · M
Зависит от: T-108.3
Перенесена из Фазы 1 решением 2026-12-03 (ADR-29): до неё `reading` с `audio=` — ошибка
`reading.recorded_audio`; задача снимает это правило.
- Адаптер внешнего выравнивателя (WhisperX / stable-ts, команда — флаг или переменная окружения),
  парсинг его JSON.
- Сопоставление слов с токенами — `mpt-core::align` (T-108.3) по нормализованным словам,
  интерполяция, `timings.override.yaml`.
- Отчёт о покрытии; порог отказа.
- Тест с фиктивным выравнивателем (заранее записанный JSON с «чужой» токенизацией).

Приёмка: покрытие ≥ 95% на фикстуре с `don't`, числами и дефисами.

---

## Фаза 5. Планшет и распознавание

### [ ] T-501 StylusCanvas — `svelte-ui` · M
Зависит от: T-404
- PointerEvents (перо/мышь/палец), coalesced events, `pressure`, `perfect-freehand`,
  отмена штриха, очистка, `touch-action: none`, игнорирование ладони (`pointerType`).
- ADR-19 после T-004.4: нажим — только при `pointerType === 'pen'`; иначе (Linux WebKitGTK, где
  перо приходит как `mouse`, KI-022; Windows без Windows Ink) — `simulatePressure` у
  `perfect-freehand`.

Приёмка: Vitest — для `pen` толщина зависит от `pressure`, для `mouse` — нет (симуляция);
coalesced-точки попадают в штрих; ручная проверка с Ugee M808 на Windows (нажим) и Linux (штрих
без нажима рисуется и распознаётся).

### [ ] T-502 Распознаватель $Q — `rust-core` · M
Зависит от: T-101
- `mpt-core::recognize`: нормализация, $Q, `recognize(strokes, templates) → [(label, score)]`.
- Формат `templates/*.json` в курсе и в компиляторе; набор шаблонов фигур и цифр в эталонном курсе.

Приёмка: точность ≥ 90% на записанном наборе образцов (фикстуры от `qa-tester`).

### [ ] T-503 Новые типы заданий — `svelte-ui` + `rust-core` · M
Зависит от: T-501, T-502
- `draw_shape`, `trace` (прописи), `color_region` (Worker считает покрытие) — без изменений
  читалки и словаря, только регистрация в реестре QuizRunner и ветки в `check_answer`.

---

## Фаза 6. ИИ и облачный TTS (опционально, за ParentGate)

### [ ] T-601 SecretStore и настройки провайдеров — `rust-core` + `svelte-ui` · S
### [ ] T-602 LLM-клиенты — `rust-core` · M
OpenAI-совместимый (в том числе Ollama), Anthropic; таймауты, ретраи, лимиты, отмена.
### [ ] T-603 Генератор квизов — `rust-core` · M
Зависит от: T-602, T-402
Выбор слабых элементов, промпты по предмету и уровню, JSON Schema, валидация и пост-фильтры
(ADR-16), кэш, `ai_items`, жалоба родителя. Без ключа — только квизы курса.
Приёмка: тесты на записанных ответах модели (валидные, невалидные, частично валидные).
### [ ] T-604 Облачный и системный TTS + кэш — `rust-core` · S
Для контента без аудио курса (ИИ-упражнения): облачный провайдер и системный синтезатор (крейт
`tts`) за трейтом `TtsProvider` (ADR-13, изменён ADR-29).

---

## Фаза 7. Мини-игры

### [ ] T-701 Протокол GameBridge v1 и `mptgame://` — `architect` + `rust-core` · M
### [ ] T-702 GameSandbox и запись результатов — `svelte-ui` + `rust-core` · M
### [ ] T-703 Первая игра «Робот» (английский) — `svelte-ui` · M
- Игры с рисованием на слух (закрасить, нарисовать фигуру): ползунок размера пера в игре
  (ADR-19, решение владельца 2026-12-05); нажим не требуется.
Отдельный Vite-проект в `games/robot`, PixiJS, собирается в пакет курса.
### [ ] T-704 Тест безопасности песочницы — `qa-tester` + `code-reviewer` · S
Приёмка: из iframe недоступны parent DOM, `__TAURI_INTERNALS__`, сеть; невалидные сообщения отбрасываются.

---

## Фаза 8. Мобильные платформы

### [ ] T-801 Android: сборка, импорт через share-intent, аудио, перо — `rust-core` + `svelte-ui` · L
### [ ] T-802 iPadOS: сборка, Apple Pencil, импорт из «Файлов» — `rust-core` + `svelte-ui` · L
### [ ] T-803 SecretStore для mobile — `rust-core` · S

---

## Бэклог (не планировать без решения владельца)

Подпись пакетов курсов · синхронизация между устройствами · оптимизация параметров FSRS по
`review_log` · пословная подсветка для облачного TTS с таймкодами · редактор курсов с GUI ·
каталог курсов онлайн · вторая мини-игра «Пушка» (Matter.js) · отчёты для родителей.

**Внешние словари (идея владельца 2026-12-05, после MVP).** Отдельный репозиторий словарей,
подключаемых к приложению, — формат StarDict (`.ifo`/`.idx`/`.dict[.dz]`/`.syn`), для которого
в сети много готовых словарей и который авторы могут пополнять. Нужно: импорт словаря как
пакета данных (без исполняемого кода, ADR-17/18; проверка лицензии каждого словаря — у многих
StarDict-словарей она не указана или несвободна), поиск статьи по слову из текста курса,
форма добавления слова в словарь ученика с выбором значения и части речи по статье (ADR-32),
необязательная помощь ИИ по ключу пользователя (за `ParentGate`). Учесть разную доступность и
стоимость интернета: словари ставятся из файла, сеть не обязательна. Требует ADR.

## Граф зависимостей (критический путь MVP)

```
T-000 ─ T-001 (.1 → .2 → .3 → .4)
          ├─ T-002 ─┬─ T-004 (.1 → .5 → .2 → .3 → .4) ──────────────────────────┐
          │         ├─ T-007 ────────────────────────────────────┐               │
          │         └─ T-101 ─┬─ T-102 ─ T-103 ─┬─ T-104 ─ T-108 (.1 → .3 → .4) ─ T-106 ─ T-107
          │                   │                 └─ T-108.2 ─────────┘     │
          │                   │                                        T-201 ─┬─ T-202
          │                   └─ T-401 ─┬─ T-402 ─┐                           ├─ T-301 ─ T-302 ─┬─ T-303
          │                             └─ T-403 ─┴─ T-404 ─ T-405 ─┐         │                 └─ T-304
          │                                                         │         └─ T-305
          ├─ T-003 ─ T-006 (+T-002) ─┐                              │
          └─ T-005.1 ─ T-005.2 ─ T-005.3 (+T-006) ; T-005.4 (+T-007) ─ T-008 ─ T-004.5
                                     T-406 ─────────────────────────┴─ T-407 ─ T-408
          T-007 ─ T-409 (предварительные сборки) ─────────────────────────────────┘
```
T-304 и T-305 дополнительно зависят от T-004; T-202 и T-404 — от T-005; T-004.5 — от T-008 и
T-108.4. T-105 — после MVP (раздел «После MVP»).
T-402 дополнительно зависит от T-400 (словарь ученика, после T-201).

**Последовательность до MVP после пересмотра 2026-12-03:** {T-008, T-108.1, T-108.2}
→ T-108.3 → T-108.4 → {T-004.5 → T-004.2 → T-004.3 (человек) → T-004.4} ∥ {T-106 → T-107 →
T-201 → …}; ветки Фаз 3–4 (T-401…T-406) — как раньше.

Хорошие точки распараллеливания: после T-001 — {T-002, T-003, T-005.1}; после T-002 —
{T-004.1, T-006 (когда готов T-003), T-007, T-101}; {T-104, T-106…T-108} параллельно с {T-005, T-401, T-402};
{T-302…T-305} параллельно с {T-403, T-404}. T-004.3 ждёт человека — не блокируйте им Фазу 1.
