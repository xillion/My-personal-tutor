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

# Запустить приложение в режиме разработки (tauri dev) со спайк-командами (feature `spikes`)
dev:
    pnpm tauri dev --features spikes

# Собрать приложение и установщики (tauri build, без feature `spikes`)
build:
    pnpm tauri build

# Debug-сборка со спайк-командами без установщиков — для ручных прогонов T-004 (CSP действует).
# VITE_MPT_SPIKES=1 открывает страницу /dev/spikes вне `vite dev` (src/lib/features/dev/gate.ts);
# атрибут `[env]` задаёт переменную одинаково для sh и pwsh.
[env("VITE_MPT_SPIKES", "1")]
build-spikes:
    pnpm tauri build --debug --no-bundle --features spikes

# Debug-сборка для E2E без установщиков и без спайк-команд (T-007): CSP действует, страница
# /dev открыта (VITE_MPT_E2E=1, src/lib/features/dev/gate.ts); в `pnpm build` её нет.
[env("VITE_MPT_E2E", "1")]
build-e2e:
    pnpm tauri build --debug --no-bundle --config src-tauri/tauri.e2e.conf.json

# Пересоздать тестовое аудио src-tauri/spikes/ (espeak-ng/say + ffmpeg; только Linux/macOS)
spike-audio:
    bash scripts/make-spike-audio.sh

# Все проверки, как в CI; останавливается на первой ошибке
check: lint typecheck test gen-check offline licenses

# Отформатировать Rust и фронтенд
fmt:
    cargo fmt --all
    pnpm format

# Проверить форматирование Rust
fmt-check:
    cargo fmt --all --check

# Clippy по всему workspace, предупреждения — ошибки; затем mpt-app со спайк-командами и
# бинарём `gen_bindings` (он за feature `gen-bindings`, ADR-26)
clippy:
    cargo clippy --workspace --all-targets --locked '--' -D warnings
    cargo clippy -p mpt-app --all-targets --locked --features spikes,gen-bindings '--' -D warnings

# Линтеры: rustfmt --check, clippy, Prettier --check, ESLint
lint: fmt-check clippy
    pnpm lint

# Проверка типов фронтенда (svelte-check)
typecheck:
    pnpm check

# Все тесты: cargo test и Vitest
test: test-rust test-js

# Тесты Rust; затем mpt-app со спайк-командами (feature `spikes`)
test-rust:
    cargo test --workspace --locked
    cargo test -p mpt-app --locked --features spikes

# Тесты фронтенда и скриптов (Vitest)
test-js:
    pnpm test

# Сгенерировать src/lib/ipc/bindings.ts и bindings.spikes.ts (tauri-specta; второй — спайк-команды
# с feature `spikes`, bindings.ts он не трогает) и schemas/*.schema.json (schemars, `mptc schema`)
gen:
    cargo run --locked -p mpt-app --features gen-bindings --bin gen_bindings
    cargo run --locked -p mpt-app --features spikes,gen-bindings --bin gen_bindings
    cargo run --locked -p mptc '--' schema --out schemas

# Проверить, что сгенерированные файлы актуальны: после `just gen` в bindings*.ts и schemas/
# нет изменений и новых неотслеживаемых файлов (`git status --porcelain`)
gen-check: gen
    node scripts/check-generated.mjs

# Собрать фронтенд и проверить, что в build/ нет внешних URL (ADR-21) и стенда спайков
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

# Собрать эталонные курсы в dist/courses (заглушка до T-107)
course-sample:
    @echo 'course-sample: появится в T-107'
