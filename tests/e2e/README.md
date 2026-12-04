# E2E-тесты (T-007)

Сквозные тесты на собранном приложении: **WebdriverIO** (standalone-клиент `webdriverio`) →
**`tauri-driver`** → нативный WebDriver ОС → debug-бинарь. Раннер — встроенный `node:test`.

```
tests/e2e/
├─ support/app.mjs      запуск tauri-driver и сессии WebDriver, песочница данных (Linux)
├─ helpers/profile.mjs  вход в оболочку: создать профиль или выбрать существующий (KI-024)
├─ helpers/touch.mjs    проверка зон нажатия ≥ 48×48 px (getBoundingClientRect, допуск 0.5 px)
└─ specs/*.e2e.mjs      сценарии: smoke.e2e.mjs (окно, /dev, app_ping),
                        touch-targets.e2e.mjs (зоны нажатия, навигация, ParentGate, режим автора)
```

| ОС | Нативный драйвер | Статус |
|----|------------------|--------|
| Linux | `WebKitWebDriver` (WebKitGTK) | CI (`xvfb-run`) и локально |
| Windows | `msedgedriver` **той же версии, что WebView2 Runtime** | CI; E2E-сборка открывает порт отладки WebView2 оверлеем `src-tauri/tauri.e2e.conf.json` (KI-025) |
| macOS | — | `tauri-driver` macOS не поддерживает: ручной чек-лист `docs/qa/manual-checklist.md` |

## Сборка для E2E

`just e2e` = `just build-e2e` (`tauri build --debug --no-bundle` с `VITE_MPT_E2E=1`) +
`pnpm test:e2e`. Флаг открывает страницу `/dev` вне `vite dev`, чтобы смоук проверял IPC под
настоящей CSP. Витрина `/author/ui` есть во всех сборках: touch-targets включает режим автора
через `settings_set`, открывает стенд «Проверка платформы» `/author/platform` и меряет кнопки
витрины (`docs/01_ARCHITECTURE.md` §4a, ADR-30). Стенд есть во всех сборках, но в обычном
`pnpm build` `/dev` отвечает 404, а её разметки нет в `build/` (`pnpm check:release-bundle`).

Бинарь — `target/debug/my-personal-tutor[.exe]`; `just build` собирает release-бинарь, поэтому
`just e2e` всегда пересобирает debug-бинарь. Прогон уже собранного бинаря: `pnpm test:e2e`.

## Установка драйверов

Общее: подготовка машины по `docs/BUILDING.md`, затем

```bash
cargo install tauri-driver --version 2.2.0 --locked   # в ~/.cargo/bin; версия — как в CI
```

### Linux (Fedora)

```bash
sudo dnf install webkitgtk6.0           # /usr/bin/WebKitWebDriver (в webkit2gtk4.1 его нет)
sudo dnf install xorg-x11-server-Xvfb   # только для запуска без дисплея (xvfb-run)
rpm -q webkitgtk6.0 webkit2gtk4.1       # версии WebKit должны совпадать (обе 2.54.x на Fedora 44)
```

На Fedora драйвер поставляется только с GTK4-сборкой WebKit, а приложение использует
`webkit2gtk4.1`; при одинаковой версии WebKit протокол автоматизации совпадает. Связка не
проверялась прогоном (первый локальный прогон — у владельца, T-007).

### Linux (Ubuntu/Debian)

```bash
sudo apt install webkit2gtk-driver xvfb
```

### Windows

1. Узнать версию WebView2 Runtime (PowerShell):
   ```powershell
   (Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}').pv
   ```
2. Скачать `msedgedriver` **ровно этой версии**:
   `https://msedgedriver.microsoft.com/<версия>/edgedriver_win64.zip`, распаковать.
3. Указать путь: `$env:MPT_E2E_NATIVE_DRIVER = 'C:\...\msedgedriver.exe'` (или положить
   `msedgedriver.exe` в `PATH`).

WebView2 обновляется сам — после обновления скачайте драйвер заново (иначе сессия не создаётся
с ошибкой о несовпадении версий). CI вычисляет версию на раннере тем же способом.

## Запуск

```bash
just e2e                      # рабочий стол Linux (X11/Wayland) или Windows: откроется окно
xvfb-run --auto-servernum just e2e   # Linux без дисплея — как в CI
```

Окно приложения появляется на экране на время прогона (на Wayland — через XWayland или
нативно, как решит WebKitGTK); не трогайте его мышью и клавиатурой.

Переменные окружения (`support/app.mjs`):

| Переменная | По умолчанию | Назначение |
|------------|--------------|------------|
| `MPT_E2E_APP` | `target/debug/my-personal-tutor[.exe]` | путь к бинарю |
| `MPT_E2E_NATIVE_DRIVER` | драйвер из `PATH` | `--native-driver` для tauri-driver (msedgedriver на Windows) |
| `MPT_E2E_TAURI_DRIVER` | `tauri-driver` | путь к tauri-driver |
| `MPT_E2E_DRIVER_PORT` | `4444` | порт tauri-driver; нативный драйвер — следующий |

**Данные:** на Linux каталоги `XDG_DATA_HOME`/`XDG_CONFIG_HOME`/`XDG_CACHE_HOME` приложения
указывают во временный каталог, который удаляется после прогона, — реальные профили не
затрагиваются (это проверяет тест). На Windows каталог данных переопределить нельзя
(`%APPDATA%\dev.rnd-center.mpt`, KI-024) — пока приложение ничего не пишет при старте, это
безопасно.

## Правила для новых сценариев

- Шаг «войти в оболочку» — `enterShell()` из `helpers/profile.mjs`: на Windows профиль может
  остаться от прошлого прогона (KI-024).
- Синхронизация только ожиданием условий (`waitForDisplayed`, `waitUntil`), без `sleep`.
- Селекторы — `href`, роли, `data-testid`; не текст UI (он зависит от локали).
- Поле ввода с `bind:value` заполнять через `browser.execute` с событием `input` (см.
  `ping()` в `smoke.e2e.mjs`): WebDriver Element Clear событие `input` не шлёт, а msedgedriver не
  вводит символы вне BMP (эмодзи).
- Одна сессия на файл; файлы выполняются последовательно (`--test-concurrency=1`): у tauri-driver
  один порт.

## Лицензии dev-зависимостей

`webdriverio` и его дерево — только dev, в приложение не входят и не распространяются
(ADR-24 проверяет prod). Вне allowlist в дереве: `@promptbook/utils` (CC-BY-4.0) и
`css-value` (без поля `license`, MIT по README). Порты `tauri-driver` по умолчанию 4444/4445 —
параллельные прогоны переопределяют их через переменные окружения из `support/app.mjs`.
