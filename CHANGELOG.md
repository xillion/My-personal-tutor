# Changelog

Формат — [Keep a Changelog](https://keepachangelog.com/ru/1.1.0/), версии — [SemVer](https://semver.org/lang/ru/).

## [Unreleased]

### Added
- Инициализация репозитория: `.gitignore`, `.editorconfig`, `CHANGELOG.md`, `LICENSE`
  (GPL-3.0-or-later, ADR-24). (T-000)
- План Фазы 0 пересмотрен: задачи T-000, T-006, T-007; T-001, T-004, T-005 разбиты на подзадачи;
  ADR-23 (toolchain и версии), ADR-24 (публикация, identifier, лицензия, GStreamer);
  OpenDyslexic как опциональный шрифт (ADR-15).
- Cargo workspace (edition 2024, resolver 3, Rust 1.100.0): крейты `mpt-core`, `mpt-storage`,
  `mpt-importer`, `mpt-services`, `mptc` (`--version`); линты `unsafe_code = forbid`,
  clippy `unwrap_used`/`expect_used`/`panic`/`dbg_macro`/`todo`. (T-001.1)
- Оболочка Tauri 2 (`src-tauri`, пакет `mpt-app`) + SvelteKit 3 SPA (adapter-static, `ssr = false`,
  TS strict + `noUncheckedIndexedAccess`); identifier `dev.rnd-center.mpt`, CSP и asset scope по
  `01_ARCHITECTURE.md §4a`, capabilities только `core:default`; Node 24 (`.nvmrc`, `.node-version`),
  pnpm 12. (T-001.2)
- Фронтенд-инструменты: Tailwind v4 (`@theme`), Bits UI, Paraglide 3 (ru/en), шрифты Andika 7.000
  и OpenDyslexic 0.990 локально (OFL-1.1, `static/fonts/SOURCE.md`), ESLint (граница IPC:
  `@tauri-apps/*` только в `src/lib/ipc/`) + Prettier, Vitest + Testing Library, проверка
  офлайн-сборки `pnpm check:offline` (в `just check` — с T-001.4). (T-001.3)
- Журнал известных проблем `docs/KNOWN_ISSUES.md` (уровни S1–S4).
- `justfile` (`just check` = fmt + clippy + lint + svelte-check + тесты + gen-check + офлайн-сборка +
  лицензии), `deny.toml` и `pnpm check:licenses` (ADR-24), CI GitHub Actions на ubuntu-24.04 /
  windows-latest / macos-latest + actionlint; actions закреплены по SHA. CI зелёный на трёх ОС. (T-001.4)

- Типизированный IPC (T-002): `tauri-specta`/`specta` (ADR-23), `AppError`/`AppErrorCode`
  (`app.internal`, `app.invalid_argument`), команды `app_ping`, `app_info`; `just gen` →
  `src/lib/ipc/bindings.ts`, `gen-check` ловит и неотслеживаемые файлы; `src/lib/ipc/client.ts`
  (`call()`, `errorMessage()` с исчерпывающим switch); страница `/dev` (только DEV); проверка
  полноты переводов в `pnpm check` (KI-005); ESLint запрещает импорт `bindings` вне `src/lib/ipc`.

- Стенд платформенных спайков `/dev/spikes` (T-004.1): тестовое аудио AAC/Opus, spike-команды за
  feature `spikes` (медиа, байты медиа по IPC, TTS через крейт `tts`) в отдельном
  `bindings.spikes.ts`; разделы аудио, джиттер, TTS, перо, KaTeX, CSP; отчёт JSON с обезличенными
  путями; `katex-trust.ts` (только `\htmlData`, fallback без исключений); Windows-артефакт CI со
  спайками; `docs/BUILDING.md` (сборка на Windows/Linux/macOS); `docs/06_PROJECT_STRUCTURE.md`.
  Первые результаты на Fedora 44 — `docs/spikes/raw/`.

- Доменные модели формата курса (T-101, ADR-25): `mpt-core::model` — `CourseSource`,
  `LessonFrontmatter`, `Manifest`, `LexiconEntry` (7 `kind`), `Rule`, `CompiledLexicon`,
  `CompiledLesson` (`Block`/`Inline`), `Timing`, `TimingsOverride`, `QuizItem` (7 типов MVP) и
  `QuizItemView` без ответов, `Answer`, `AnswerResult`, `ExamSpec`/`CompiledExam`; все строгие
  (`deny_unknown_fields`). `mptc schema --out schemas/` (schemars 1.2) в `just gen`;
  11 схем в `schemas/`. Тест разбирает все примеры `02_COURSE_FORMAT.md` (serde-saphyr 2.2 для
  YAML). Формат уточнён: без `block` в `timings.override.yaml`, без блока `game` в v1,
  `multi_choice.answers`, примеры `lexicon.json`, `exams/<id>.json`, всех `kind` и типов упражнений.
- Хранилище `mpt-storage`: `Db::open`/`open_in_memory` (прагмы, встроенная миграция `001_init.sql`, отказ `SchemaTooNew` без изменения файла), репозитории профилей и настроек; `mpt-core::clock` (`Clock`, `FixedClock`) и модель профиля с проверкой имени. Реализацию и тесты написал DeepSeek (dsh) по контракту `architect`. (T-003)
- Команды профилей и настроек (`profile_list/create/update/archive`, `settings_get/set`), `AppState` с БД `app_data_dir/mpt.sqlite3` (ошибка открытия сохраняется и возвращается командами), коды `db.*` и `profile.invalid_name`, `tracing`; панели профилей и настроек на `/dev`. (T-006)
- Дизайн-система `src/lib/ui`: `tokens.css` (Andika/OpenDyslexic через `data-font`, текст 18–22 px,
  зоны 48 px, цвета с контрастом ≥ 4.5:1 включая hover-токены `--color-accent-hover`/
  `--color-danger-hover`, рамки ≥ 3:1, палитра подсветки `--hl-*` обычная и Okabe–Ito,
  повышенный контраст, «без анимаций» через `data-motion` и `prefers-reduced-motion`), синглтон
  `motion`; компоненты Button, IconButton (rest-props на `<button>`), Card, ProgressBar,
  EmptyState, Toast, Dialog/Sheet/Popover (Bits UI); витрина `/dev/ui` (только DEV). Основной код
  и тесты написал DeepSeek (dsh) по спецификации, правки ревью — `svelte-ui`. (T-005.1)
- Оболочка и навигация (T-005.2): маршруты `/courses`, `/vocab`, `/review`, `/settings` с EmptyState;
  боковая панель при ширине ≥ 900 px, нижняя — уже (`matchMedia`, `LayoutState`); активный пункт —
  `aria-current="page"`; свои SVG-иконки с подписями; `/dev` и `/dev/*` остаются без оболочки. (T-005.2)
- Профили и сессия (T-005.3): `SessionState` в context (активный профиль, уровень UI,
  `data-ui-level` на `<html>`); маршруты с оболочкой закрыты экраном выбора профиля, последний
  профиль (`global`/`session.last_profile_id`) предвыбран; форма создания (имя, аватар, возраст)
  с дружелюбными ошибками `profile.invalid_name`; свой набор из 10 SVG-аватаров (`fox` по
  умолчанию); переключатель профиля в навигации. Смоук E2E создаёт профиль перед `/dev`. (T-005.3)
- ParentGate и E2E-проверка размеров (T-005.4): родительский шлюз на `/settings` — пример на
  умножение двузначного на однозначное, клавиатура 12 клавиш, разблокировка на 10 минут
  (инжектируемые часы), после 3 ошибок пауза 30 с; UX-барьер, команды Rust им не закрываются.
  Код и Vitest-тесты шлюза написал DeepSeek (dsh) по спецификации, ревью — Claude. E2E
  `tests/e2e/specs/touch-targets.e2e.mjs`: `getBoundingClientRect()` ≥ 48×48 (допуск 0.5 px) в
  реальном WebView для аватарок и кнопок экранов выбора и создания профиля, пунктов навигации,
  переключателя профиля, 12 клавиш ParentGate, кнопок Button/IconButton на `/dev/ui`; клик по
  `a[href="/vocab"]` → `/vocab` и `aria-current="page"` только на нём. Витрина `/dev/ui` открыта
  в E2E-сборке (`VITE_MPT_E2E=1`), её разметку в релизе ловит `check:release-bundle`; общий
  хелпер входа в оболочку `tests/e2e/helpers/profile.mjs`; шаги E2E в CI ограничены 20 мин.
  Все элементы ≥ 48 px. Особенности WebKitGTK 2.52 в CI — KI-031, KI-032; ручной пункт E-03. (T-005.4)
- Парсер разметки урока и токенизатор (T-102, ADR-27): `mpt-core::markup::parse_lesson` —
  frontmatter, контейнеры `:::` (theory, callout, practice, reading), Markdown-подмножество (заголовки,
  абзацы, списки, таблицы, картинки, формулы), спаны `[…]{w|p|t|f|rule|hl|style|lang|say|note}`,
  `\htmlData{t=…}`; `reading` — предложения, сквозные `tid`, поиск слов в словаре с предупреждениями;
  `mpt-core::tokenize` по UAX #29. Ошибки с `line:col`, без паники на любом вводе (proptest),
  линейное время (50 000 спанов в абзаце). Golden-снапшоты `insta`. Зависимости: `pulldown-cmark`
  0.13.6 (MIT, без default features), `unicode-segmentation` 1.13.3; dev: `insta`, `proptest`. (T-102)
- Валидатор курса и `mptc check <dir> [--json]` (T-103, ADR-28): `mpt-core::validate::check_course`
  без IO — уникальность ID, ссылки `w/p/t/f/rule`, `\htmlData`, `targets`, `prompt_audio`, медиа
  (наличие и формат), диапазоны ответов квизов и экзаменов, `.nan`/`.inf`, BCP-47, переводы на
  `ui_lang`, таймкоды; предупреждение `lexicon.unused_entry`. Вывод `file:line:col: severity: code:
  message` или JSON (§2.2), код выхода 1 при ошибках. Каталог читается без перехода по симлинкам,
  с лимитами глубины, числа и размера файлов. 24 фикстуры `crates/mptc/tests/fixtures/`. (T-103)
- Медиа-конвейер `mptc media <dir>` (T-104, ADR-12): ffmpeg — аудио в AAC `.m4a` моно 64 kbps с
  нормализацией EBU R128 (−16 LUFS) и длительностью через ffprobe; jpg/webp → webp, png → png
  (до 1600 px), svg копируется. Кэш `.mptc-cache/media` по SHA-256 исходника и рецепта: повторная
  сборка не вызывает ffmpeg и работает без него; имена в пакете — `<sha256[0..16]>.<ext>`
  результата. `MPTC_FFMPEG`/`MPTC_FFPROBE`, понятная ошибка без ffmpeg. Зависимость `sha2` 0.10
  (MIT/Apache-2.0, уже была в дереве транзитивно). (T-104)
- Режим «Автор курсов» (T-008, ADR-30): настройка `app.role`, включение за `ParentGate`, пункт меню
  «Для авторов» (`/author`), витрина UI перенесена на `/author/ui` и доступна во всех сборках.
- Помощник Piper `tools/mptc-tts/` (T-108.1, ADR-29): `piper-tts[alignment]==1.8.0`, голоса по
  `voices.lock` с проверкой SHA-256 (`fetch_voices.py`), адаптер `mptc` с кэшем синтеза по голосу,
  версии и тексту; фикстуры фонемных выравниваний настоящего Piper для en/ru.
- Правила озвучки в `mptc check` (T-108.2, ADR-29): `tts.unknown_voice`, `tts.voice_lang_mismatch`,
  `tts.invalid_rate`, `tts.prompt_audio_silent`, `reading.recorded_audio` (ошибки) и одно
  предупреждение `tts.no_voice` на язык; фикстуры курсов переведены на голоса Piper.
- `mpt-core::align` (T-108.3): интервалы слов по фонемам Piper — LCS фонем слов и потока,
  запасное сопоставление по группам фонем между паузами; покрытие на фикстурах en 20/20,
  ru 10/10, стенд 67/68, длинный ru 34/34.
- `mptc tts <курс>` и `mptc tts --say <файл>` (T-108.4, ADR-29): озвучка уроков и словаря Piper
  с выравниванием слов, кэшем и порогом покрытия 95%; `just tts-setup` готовит venv и голоса.
- Стенд «Проверка платформы» на Piper (T-004.5, ADR-30): `/author/platform` во всех сборках,
  открывается ролью автора; секция системного TTS заменена караоке по `speech.m4a`/`speech.json`.
- `mptc build <курс> [-o <файл>]` (T-106): пакет `.mpt` — словарь, уроки с упражнениями,
  развёрнутые экзамены, медиа `media/<sha256>`, манифест с SHA-256 файлов и `content_hash`;
  детерминированный zip (время 1980-01-01, `SOURCE_DATE_EPOCH` для `built_at`). Зависимость
  `zip` 9 только с Deflate на чистом Rust (`flate2` + `miniz_oxide`).
- Эталонные курсы (T-107): `courses/sample-en` (2 урока, 36 слов, 3 фразы, 4 правила чтения, все
  7 типов вопросов, minor-экзамен; озвучка Piper alba, покрытие таймкодами 100%) и
  `courses/sample-math` (дроби: 4 термина, 2 формулы с `\htmlData`, `numeric`/`single_choice`).
  `just course-sample` собирает их в `dist/courses/` и в закоммиченные пакеты E2E
  `tests/e2e/fixtures/courses/*.mpt`; `just check` сверяет хеш исходников (`*.mpt.sources`).
- Отчёт платформенных спайков на Linux (T-004.2): `docs/spikes/2026-12-platforms.md` — Fedora 44
  (со звуком) и AppImage со встроенным GStreamer на системе без плагинов GStreamer; караоке
  отстаёт от звука в пределах кадра (p95 15 мс). Караоке стенда играет через Blob URL: `<audio>`
  по asset-протоколу на WebKitGTK не работает (MediaError 4).
- Импорт курсов (T-201, ADR-31): `mpt-importer` — проверка пакета (лимиты против zip-бомб по
  заголовкам и фактическим байтам, белый список путей, SHA-256 файлов и `content_hash`),
  атомарная установка с откатом и уборкой при запуске; `mpt-storage::Courses`; команды
  `library_import` (ход импорта — `Channel`), `library_list`, `library_remove` (прогресс
  сохраняется). Понижение версии курса запрещено. Импорт эталонного курса < 2 с.
- Словарь ученика (T-400, ADR-32): записи — собственность профиля (миграция 002), источник —
  курс без каскадов; медиа слов копируются в `profiles/<id>/media/`; удаление курса словарь и
  карточки не трогает; обновление курса обновляет записи, которые ученик не правил.
- Решения по итогам платформенных спайков (T-004.4): единый путь аудио — Blob URL из байтов IPC
  (ADR-12); перо на Linux — режим мыши с имитацией нажима (ADR-19); состав GStreamer в AppImage —
  белый список, AAC через `faad`, без libav и fdk-aac (ADR-24). Прогон Windows 10 с Ugee M808.
- AppImage 85 МБ вместо 200 (T-004.6): GStreamer по белому списку ADR-24, проверки состава и
  размера в Prerelease; CSP `connect-src 'self'`, SvelteKit не опрашивает `version.json` (KI-026).
- Экран библиотеки (T-202, ADR-35): импорт курса за ParentGate через диалог выбора файла с ходом
  импорта, список курсов и уроков с прогрессом, удаление с подтверждением.
- Проверка ответов (T-401, ADR-33): все типы упражнений MVP; вид упражнения без правильных
  ответов с перемешиванием по seed; числа — точные дроби (`1/2`, `1 1/2`, `0,(3)`), экспоненты
  (`1,5·10^-3`), разряды через пробел, несколько полей ответа; упражнения из карточек словаря.
- Каркас E2E (T-007): WebdriverIO (standalone `webdriverio`, dev) + `tauri-driver` + `node:test`
  в `tests/e2e/`; смоук — окно, переход на `/dev`, ответ `app_ping` (Unicode, повтор, пустое
  сообщение), песочница XDG-каталогов на Linux. `just build-e2e` (debug, `--no-bundle`,
  `VITE_MPT_E2E=1` открывает только `/dev`) и `just e2e`; `check:release-bundle` ловит разметку
  `/dev` в релизе. CI-job `e2e` на ubuntu-24.04 (`xvfb-run`, WebKitWebDriver) и windows-latest
  (msedgedriver по версии WebView2 раннера). macOS — ручной чек-лист `docs/qa/manual-checklist.md`.
  CI: `e2e` зелёный на ubuntu и windows (порт отладки WebView2 — оверлей
  `src-tauri/tauri.e2e.conf.json`, KI-025 закрыт). Локальный прогон
  `just e2e` на Linux ожидает владельца.
- Предварительные сборки alpha/beta (T-409, ADR-26): workflow `prerelease.yml` — тег
  `vX.Y.Z-alpha.N`/`-beta.N` собирает NSIS (Windows), AppImage со встроенным GStreamer и `.deb`
  (Ubuntu 24.04), universal `.dmg` (macOS, ad-hoc подпись) и создаёт черновик pre-release с
  `SHA256SUMS.txt` и инструкцией для тестировщиков; пробный прогон — `workflow_dispatch`.
  `scripts/release-meta.mjs` (тег = версия), `pnpm check:alpha-bundle`, оверлеи
  `src-tauri/tauri.{dist,alpha}.conf.json`. Версия — `0.1.0-alpha.1`. К релизу прикладывается
  `THIRD_PARTY_NOTICES.txt` (пакеты Ubuntu в AppImage с версиями и ссылками на исходники,
  Rust через `cargo-about`, npm, шрифты); `.deb` получает версию `X.Y.Z~alpha.N`; тег вне `main`
  отвергается.
- Исходники пакетов Ubuntu из AppImage в каждом pre-release (T-409.1, ADR-26, KI-028): job
  `sources` скачивает точные версии (`apt-get source`, запасной путь — Launchpad со сверкой
  SHA-256 по `.dsc`) в `MyPersonalTutor-<версия>-linux-appimage-sources.tar` с `README.txt`;
  архив — ассет черновика и строка `SHA256SUMS.txt`. Атрибуция библиотек — только по путям
  `/usr/lib`, `/lib*` (раньше в список попадали `google-chrome-stable`/`microsoft-edge-stable`
  раннера), страховочная проверка на пакеты браузеров.

### Changed
- Озвучка уроков и слов — синтез Piper в `mptc` при сборке курса, таймкоды караоке — из фонемных
  выравниваний Piper (ADR-29; изменены ADR-05, ADR-12, ADR-13, ADR-22). `course.yaml`: поле `tts`
  (голоса по языку, `rate_percent`), белый список голосов `TTS_VOICES` с лицензиями;
  `manifest.json`: `tts_voices` (атрибуция голоса). Выравнивание записанного аудио (T-105) — после
  MVP; системный TTS на клиенте — Фаза 6.
- Роли «Ученик» и «Автор курсов» (режим приложения за ParentGate, `global`/`app.role`), меню «Для
  авторов» со стендом проверок и витриной UI во всех сборках (ADR-30; изменён ADR-26).
- Роадмап: новые T-008, T-004.5, T-108.1–T-108.4; T-105 — после MVP; T-106 зависит от T-108;
  T-305 упрощена.

### Fixed
- Windows: тестовые бинари `mpt-app` падали с STATUS_ENTRYPOINT_NOT_FOUND — манифест приложения
  (Common-Controls v6) теперь встраивается во все цели, а не только в bin. (T-002)
- `prepare` больше не глотает ошибки `svelte-kit sync`/Paraglide (KI-008). (T-001.4)
- `tauri dev`: scoped-стили не применялись до первого HMR — обход в `vite.config.ts` (KI-001). (T-001.3)

### Known issues
- См. `docs/KNOWN_ISSUES.md`.
