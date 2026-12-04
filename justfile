# Рецепты проекта (T-001.4). Список: `just` или `just --list`.
#
# Кроссплатформенность: каждая строка рецепта — одна команда без bash-специфики (без `&&`,
# `$(...)`, `export`, перенаправлений), поэтому одинаково работает в `sh` (Linux/macOS) и в
# PowerShell 7 (Windows). Логика сложнее одной команды — в `scripts/*.mjs` (Node).
# На Windows нужен PowerShell 7+ (`pwsh`); Windows PowerShell 5.1 не поддерживается.
# Аргумент `--` записан как `'--'` для страховки: в кавычках он передаётся как есть во всех оболочках.

set windows-shell := ["pwsh", "-NoLogo", "-NoProfile", "-NonInteractive", "-Command"]

# Показать список рецептов
default:
    @just --list --unsorted

# Запустить приложение в режиме разработки (tauri dev)
dev:
    pnpm tauri dev

# Собрать приложение и установщики (tauri build); стенд проверки платформы входит во все сборки
build:
    pnpm tauri build

# Debug-сборка для E2E без установщиков (T-007): CSP действует, страница /dev открыта
# (VITE_MPT_E2E=1, src/lib/features/dev/gate.ts); в `pnpm build` её нет.
[env("VITE_MPT_E2E", "1")]
build-e2e:
    pnpm tauri build --debug --no-bundle --config src-tauri/tauri.e2e.conf.json

# Подготовить озвучку для авторов: venv .venv-tts и голоса Piper в .mptc-voices (ADR-29)
tts-setup:
    node scripts/tts-setup.mjs

# Все проверки, как в CI; останавливается на первой ошибке
check: lint typecheck test gen-check course-sample-check offline licenses

# Отформатировать Rust и фронтенд
fmt:
    cargo fmt --all
    pnpm format

# Проверить форматирование Rust
fmt-check:
    cargo fmt --all --check

# Clippy по всему workspace, предупреждения — ошибки; затем mpt-app с бинарём `gen_bindings`
# (он за feature `gen-bindings`, ADR-26)
clippy:
    cargo clippy --workspace --all-targets --locked '--' -D warnings
    cargo clippy -p mpt-app --all-targets --locked --features gen-bindings '--' -D warnings

# Линтеры: rustfmt --check, clippy, Prettier --check, ESLint
lint: fmt-check clippy
    pnpm lint

# Проверка типов фронтенда (svelte-check)
typecheck:
    pnpm check

# Все тесты: cargo test и Vitest
test: test-rust test-js

# Тесты Rust
test-rust:
    cargo test --workspace --locked

# Тесты фронтенда и скриптов (Vitest)
test-js:
    pnpm test

# Сгенерировать src/lib/ipc/bindings.ts (tauri-specta) и schemas/*.schema.json (schemars)
gen:
    cargo run --locked -p mpt-app --features gen-bindings --bin gen_bindings
    cargo run --locked -p mptc '--' schema --out schemas

# Проверить, что сгенерированные файлы актуальны: после `just gen` в bindings.ts и schemas/
# нет изменений и новых неотслеживаемых файлов (`git status --porcelain`)
gen-check: gen
    node scripts/check-generated.mjs

# Собрать фронтенд и проверить, что в build/ нет внешних URL (ADR-21) и страницы /dev
offline:
    pnpm build
    pnpm check:offline
    pnpm check:release-bundle

# Проверить лицензии зависимостей Rust и npm (ADR-24)
licenses:
    cargo deny --locked check licenses
    pnpm check:licenses

# E2E: собрать `build-e2e` и прогнать tests/e2e/specs (WebdriverIO + tauri-driver; Linux и
# Windows, драйверы и запуск без дисплея — tests/e2e/README.md)
e2e: build-e2e
    pnpm test:e2e

# Собрать эталонные курсы в dist/courses и пакеты для E2E (T-107; нужен `just tts-setup`)
course-sample:
    node scripts/course-sample.mjs

# Закоммиченные пакеты эталонных курсов собраны из текущих исходников (T-107)
course-sample-check:
    node scripts/course-sample.mjs --check
