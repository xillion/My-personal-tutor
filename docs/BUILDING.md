# Сборка и запуск для тестирования

Как подготовить машину на Windows, Linux или macOS, собрать приложение и запустить его для ручной
проверки. Версии инструментов закреплены в ADR-23 (`rust-toolchain.toml`, `.nvmrc`,
`package.json` → `packageManager`). Последний источник истины по системным пакетам —
`.github/workflows/ci.yml` и официальный список Tauri: <https://v2.tauri.app/start/prerequisites/>.

## 1. Что нужно на любой ОС

| Инструмент | Версия | Зачем |
|------------|--------|-------|
| Rust | 1.100.0 (`rust-toolchain.toml`; через rustup подхватится сам) | ядро и оболочка Tauri |
| Node.js | 24 LTS (`.nvmrc`, `.node-version`) | фронтенд |
| pnpm | 12.x (`packageManager` в `package.json`) | зависимости фронтенда |
| just | ≥ 1.59 | единая точка входа: `just dev`, `just check` и т. д. |
| cargo-deny | 0.22+ | проверка лицензий в `just check` (для простого запуска не нужен) |
| git | любая свежая | клонирование |

Установка общих инструментов (после установки Node):

```bash
npm i -g pnpm@12          # или corepack, если он есть в вашей версии Node
cargo install --locked just cargo-deny   # либо пакетом ОС / готовым бинарём
```

Если Node ставится через nvm, в корне проекта выполните `nvm use` (прочитает `.nvmrc`). pnpm
устанавливается отдельно для каждой версии Node.

## 2. Системные зависимости по ОС

### Windows 10/11

1. **Microsoft C++ Build Tools** (Visual Studio Build Tools) с нагрузкой «Desktop development with C++».
2. **WebView2 Runtime** — в Windows 10 (1803+) и 11 обычно уже установлен.
3. **Rust** через rustup (`rustup-init.exe`), toolchain `stable-msvc`.
4. **PowerShell 7+** (`pwsh`): `justfile` выполняет рецепты в нём. `winget install Microsoft.PowerShell`.
5. Node 24, pnpm, just: например, `winget install OpenJS.NodeJS.LTS`, затем `npm i -g pnpm@12`,
   `winget install Casey.Just`.

Декодер AAC встроен в Windows, дополнительных пакетов не нужно.

### Linux — Ubuntu 24.04 / Debian

```bash
sudo apt-get update
sudo apt-get install -y libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev \
  libssl-dev libayatana-appindicator3-dev librsvg2-dev \
  gstreamer1.0-plugins-good gstreamer1.0-libav
```

### Linux — Fedora

```bash
sudo dnf install webkit2gtk4.1-devel openssl-devel curl wget file libappindicator-gtk3-devel \
  librsvg2-devel libxdo-devel \
  gstreamer1-plugins-good gstreamer1-plugin-libav
sudo dnf group install c-development
```

Пояснения для Linux:
- Плагины GStreamer нужны WebKitGTK для воспроизведения аудио, в том числе AAC (`.m4a`).
  В AppImage поставляется сокращённый набор плагинов с декодером `faad` (ADR-24, T-004.6).

### macOS 13+

1. **Xcode Command Line Tools**: `xcode-select --install`.
2. Rust через rustup, Node 24, pnpm, just (например, `brew install node@24 just`, затем
   `npm i -g pnpm@12`).

Декодер AAC встроен в macOS.

## 3. Получить код и зависимости

```bash
git clone https://github.com/xillion/My-personal-tutor.git
cd My-personal-tutor
pnpm install --frozen-lockfile
```

## 4. Варианты сборки

| Команда | Что получается | Когда использовать |
|---------|----------------|--------------------|
| `just dev` | Приложение в режиме разработки с горячей перезагрузкой. **CSP не действует** | разработка, быстрая проверка UI |
| `just build-e2e` | Debug-бинарь для E2E без установщика: CSP действует, `/dev` открыт (`VITE_MPT_E2E=1`) | E2E (`just e2e`), ручной смоук на macOS |
| `just e2e` | `build-e2e` + E2E-тесты WebdriverIO + `tauri-driver` (Linux, Windows) | сквозные сценарии; драйверы — `tests/e2e/README.md` |
| `just build` | Релизная сборка и установщики в `target/release/bundle/`; стенд «Проверка платформы» входит в неё | проверка установки и релизного поведения |
| `just check` | Все проверки, как в CI | перед коммитом |

Что создаёт `just build` (`bundle.targets = "all"`):
- **Windows:** `bundle/msi/*.msi` и `bundle/nsis/*-setup.exe`.
- **Linux:** `bundle/deb/*.deb`, `bundle/rpm/*.rpm`, `bundle/appimage/*.AppImage`.
- **macOS:** `bundle/macos/*.app` и `bundle/dmg/*.dmg`.

Сборки пока не подписаны (подпись — T-408; готовые установщики CI — §6a):
- Windows SmartScreen может предупредить: «Подробнее» → «Выполнить в любом случае».
- macOS Gatekeeper: открыть через контекстное меню «Открыть» или
  `xattr -dr com.apple.quarantine "My Personal Tutor.app"`.

### Сборка AppImage на Fedora (GStreamer, T-004.6)

С `bundleMediaFramework` AppImage несёт внутри GStreamer, но хук `linuxdeploy-plugin-gstreamer`
ищет плагины в раскладке Debian (`/usr/lib/gstreamer-1.0`). На Fedora подготовьте каталог-витрину
из белого списка ADR-24 и передайте его сборке:

```bash
sudo dnf install gstreamer1-plugins-base gstreamer1-plugins-good gstreamer1-plugins-bad-free
eval "$(scripts/stage-gst-plugins.sh /tmp/mpt-gst | sed 's/^/export /')"
pnpm tauri build --bundles appimage --config src-tauri/tauri.dist.conf.json
```

Скрипт копирует в `/tmp/mpt-gst/plugins` только нужные плагины (AAC — `faad` из
`gstreamer1-plugins-bad-free`, MP4 — `qtdemux` из `gstreamer1-plugins-good`), а
`GSTREAMER_HELPERS_DIR` указывает на каталог `gst-plugin-scanner`. Пакеты
`gstreamer1-plugins-base`, `-good` и `-bad-free` обязательны: по ним `gst-inspect-1.0` находит
все элементы списка. `gstreamer1-plugin-libav` для AppImage не нужен — FFmpeg в неё не входит.

### Озвучка курсов (для авторов)

```bash
just tts-setup
export MPTC_PYTHON="$PWD/.venv-tts/bin/python"
export MPTC_TTS_VOICES="$PWD/.mptc-voices"
cargo run -p mptc -- tts courses/sample-en
cargo run -p mptc -- tts --say "Mr. Brown has a garden." --voice en_GB-alba-medium -o /tmp/speech
```

`just tts-setup` создаёт `.venv-tts`, ставит `piper-tts[alignment]` и скачивает голоса в
`.mptc-voices` (около 120 МБ). `mptc tts <dir>` пишет аудио и таймкоды в `.mptc-cache/`;
`--say` — отладочная фраза (`<база>.m4a` и `<база>.json`). Версии Python и голосов можно задать
через `MPTC_SETUP_PYTHON`, `MPTC_PYTHON` и `MPTC_TTS_VOICES`; скрипт печатает готовые строки
`export` для sh и `$env:` для PowerShell.

`piper-tts` и `espeak-ng` распространяются под GPL-3.0: они нужны только на машине автора и
не входят ни в приложение, ни в пакет курса.

## 5. Запуск для тестирования

- **Стенд «Проверка платформы»:** запустить `just dev` или любую собранную версию
  (`target/debug/my-personal-tutor`, `target/release/my-personal-tutor`). В «Настройках» включить
  режим автора, затем «Для авторов» → «Проверка платформы». Внизу страницы — «Скопировать
  результат в JSON». Стенд есть во всех сборках (ADR-30) и открывается только ролью автора.
- **Данные приложения** (`app_data_dir`, identifier `dev.rnd-center.mpt`):
  - Windows: `%APPDATA%\dev.rnd-center.mpt\`
  - Linux: `~/.local/share/dev.rnd-center.mpt/`
  - macOS: `~/Library/Application Support/dev.rnd-center.mpt/`

  Чтобы начать «с чистого листа», закройте приложение и удалите этот каталог.

- **E2E:** нужны `tauri-driver` и нативный WebDriver (Linux — `WebKitWebDriver`, Windows —
  `msedgedriver` той же версии, что WebView2). Установка и запуск без дисплея
  (`xvfb-run --auto-servernum just e2e`) — `tests/e2e/README.md`; macOS — ручной чек-лист
  `docs/qa/manual-checklist.md` (E-01).

## 6. Готовая сборка из CI (без установки инструментов)

Каждый push в `main` и в ветки `task/**` собирает на Windows debug-бинарь и прикладывает его к
запуску CI как артефакт `mpt-windows-debug-<sha>` (хранится 14 дней). Стенд «Проверка
платформы» в нём доступен через режим автора.

- Через сайт: GitHub → **Actions** → нужный запуск CI → блок **Artifacts** → скачать zip,
  распаковать, запустить `my-personal-tutor.exe` (нужен WebView2).
- Через `gh`:
  ```bash
  gh run list -R xillion/My-personal-tutor --limit 5
  gh run download <run-id> -R xillion/My-personal-tutor -n mpt-windows-debug-<sha>
  ```

Установщики для всех трёх ОС собирает workflow предварительных сборок (§6a).

## 6a. Предварительные сборки alpha и beta (ADR-26)

Workflow `.github/workflows/prerelease.yml` собирает установщики для тестировщиков:

| Канал | Тег | Что внутри |
|-------|-----|------------|
| alpha | `vX.Y.Z-alpha.N` | обычная релизная сборка: стенд «Проверка платформы» открывается ролью автора, `/dev` закрыт |
| beta | `vX.Y.Z-beta.N` | то же, что alpha (ADR-30 п. 4): без dev-страниц, стенд — через роль автора |

| ОС (раннер) | Файл |
|-------------|------|
| Windows (`windows-latest`) | `MyPersonalTutor-<версия>-windows-x64-setup.exe` (NSIS; MSI не принимает pre-release версии) |
| Linux (`ubuntu-24.04`) | `…-linux-x86_64.AppImage` (GStreamer с декодером AAC внутри, glibc 2.39+) и `…-linux-amd64.deb` |
| macOS (`macos-latest`) | `…-macos-universal.dmg` (ad-hoc подпись, без нотаризации; экспериментально) |

Сборка на теге создаёт **черновик** GitHub Release с пометкой pre-release, установщиками,
`SHA256SUMS.txt`, `THIRD_PARTY_NOTICES.txt` (лицензии сторонних компонентов, ADR-26) и описанием
из `.github/prerelease-notes.md`. Версия `.deb` — `X.Y.Z~alpha.N` (порядок версий Debian). Пока черновик не опубликован,
его видят только участники репозитория.

### Как выпустить предварительную версию (владелец)

1. Поднять версию в двух местах одним коммитом в `main`: `[workspace.package] version` в
   `Cargo.toml` и `version` в `package.json` (например, `0.1.0-alpha.2`), затем
   `cargo update --workspace` (обновит `Cargo.lock`) и `just check`.
   По желанию — пробный прогон из `main` (заодно прогревает кэш cargo для сборки тега):
   `gh workflow run prerelease.yml --ref main -f channel=alpha`.
2. Поставить тег на этот коммит `main` (тег вне `main` workflow отвергнет) и отправить его:
   ```bash
   git switch main && git pull --ff-only
   git tag -a v0.1.0-alpha.1 -m "My Personal Tutor 0.1.0-alpha.1"
   git push origin v0.1.0-alpha.1
   ```
   Тег должен в точности равняться `v` + версия, иначе job `version and channel` остановит
   workflow до сборок.
3. Дождаться workflow **Prerelease** (GitHub → Actions; ~30–60 мин) или `gh run watch`.
4. GitHub → **Releases** → черновик `v0.1.0-alpha.1` → проверить файлы и описание →
   **Publish release** (галочка «Set as a pre-release» уже стоит). Или:
   `gh release edit v0.1.0-alpha.1 --draft=false -R xillion/My-personal-tutor`.
5. Отправить тестировщикам ссылку на страницу релиза.

Повторная сборка того же тега: удалить черновик (`gh release delete v0.1.0-alpha.1`), затем
**Re-run all jobs** в запуске workflow. Неудачный тег удаляется так:
`git push origin :refs/tags/v0.1.0-alpha.1 && git tag -d v0.1.0-alpha.1`.

### Пробный прогон без публикации

`gh workflow run prerelease.yml --ref <ветка> -f channel=alpha` (или `beta`; `auto` — канал из
версии) либо Actions → Prerelease → **Run workflow**. Push в `task/**`, меняющий файлы конвейера,
запускает пробный прогон сам. Установщики — артефакты запуска `prerelease-<канал>-<ОС>`
(14 дней), Release не создаётся:

```bash
gh run download <run-id> -R xillion/My-personal-tutor -p 'prerelease-*'
```

## 7. Частые проблемы

| Симптом | Причина и решение |
|---------|-------------------|
| `pnpm: command not found` | pnpm установлен под другую версию Node: `nvm use` в корне проекта или `nvm alias default 24` |
| `just` падает на `[env(...)]` | старая версия just — нужна ≥ 1.59 |
| На Windows `just` не находит `pwsh` | установите PowerShell 7+ |
| Нет звука в стенде на Linux | проверьте плагины GStreamer (`gst-inspect-1.0 avdec_aac`) |
| `gen-check` падает после изменения команд | выполните `just gen` и закоммитьте `src/lib/ipc/bindings*.ts` |
