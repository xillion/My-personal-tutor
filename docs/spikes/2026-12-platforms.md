# Платформенные спайки T-004: отчёт

Стенд «Проверка платформы» (`/author/platform`, ADR-30, T-004.5): (1) аудио, (2) джиттер
`currentTime`, (3) караоке по Piper `speech.m4a`/`speech.json`, (4) указатель/перо, (5) KaTeX,
(6) CSP. Сырые JSON — `docs/spikes/raw/` (пути обезличены, имён пользователей ОС нет).
Решения по провалам — T-004.4.

## Окружения

| Строка | ОС | WebKit / WebView | GStreamer | Сборка | Звук | JSON |
|--------|----|------------------|-----------|--------|------|------|
| L1 | Fedora 44 (машина разработчика) | WebKitGTK 2.54.3 (`webkit2gtk4.1`) | 1.28.9, системные плагины: good, bad-free (`fdkaacdec`, `faad`), libav (`avdec_aac`) | `just build-e2e` (debug, CSP действует) под `xvfb-run` + tauri-driver | да, PipeWire | `raw/2026-12-04-fedora44-e2e-build.json` |
| L2 | Fedora 44, контейнер **без единого системного плагина GStreamer** (удалены все `gstreamer1-plugin*`, `fdk-aac-free`, `libavcodec-free`) | WebKitGTK 2.54.3 из AppImage | 1.28.9 из AppImage (`bundleMediaFramework`, оверлей `tauri.dist.conf.json`) | release AppImage, `xvfb-run` + tauri-driver | нет (нет аудиосервера) | `raw/2026-12-04-fedora44-noaac-appimage.json` |
| L3 | Ubuntu 24.04 | — | — | — | — | **не проверено**: AppImage, собранный на Fedora 44 (glibc 2.43), на Ubuntu 24.04 (glibc 2.39) не запустится; строку заполняет прогон alpha-сборки CI (`prerelease.yml`, ubuntu-24.04) |
| W10, W11 | Windows | WebView2 | — | alpha | — | T-004.3 (человек) |
| M | macOS | — | — | — | — | не проверено: нет устройства → T-408 |

## Результаты

| Проверка | L1 Fedora 44 (debug) | L2 AppImage без системного GStreamer |
|----------|----------------------|--------------------------------------|
| (1) `<audio src=asset://…>` (`convertFileSrc`), AAC | **провал**: MediaError 4 `NotSupportedError`, `play()` отклонён | **провал**: то же |
| (1) `fetch` к asset-URL | заблокирован CSP `connect-src` (ожидаемо) | то же |
| (1) Blob URL из байтов IPC, AAC | ok: `canplay` 512 мс, длительность 27 с, play, seek 13.5 → 13.5 за 12 мс, `ended`, 0.75× (измерено 0.72×, `preservesPitch`) | ok: `canplay` 34 мс, seek 13.502, `ended`, 0.75× (измерено 0.75×) |
| (2) Джиттер `currentTime`, Blob, 10 с | ошибка кадра p50 0.33 / p95 0.77 / max 17 мс; интервал обновления p50 17 мс | p50 0.18 / p95 0.86 / max 0.99 мс |
| (2) Джиттер, asset | провал: `canplay timeout, error code 4` | то же |
| (3) Караоке, 68 слов (покрытие таймкодами 67/68), Blob | 68 смен подсветки, порядок верный; отставание подсветки p50 7.6 / p95 15.1 / max 16.1 мс | 68 смен, порядок верный; p50 8.6 / p95 15.2 / max 41.0 мс |
| (4) Указатель | мышь: `pointerType=mouse`, pressure 0–0.5, coalesced/predicted API есть; пера нет | то же |
| (5) KaTeX | `\htmlData` кликабелен (`t1`), 6 запрещённых команд без утечек, шрифты локальные | то же |
| (6) CSP | inline-скрипт и `eval` заблокированы (3 нарушения) | то же |

## Караоке

Подсветка отстаёт от звука в пределах одного кадра (60 Гц ≈ 16.7 мс): p95 15 мс на обеих
строках. Единичный выброс 41 мс в контейнере (L2) — без аудиосервера и под нагрузкой сборки.
На слух L1 проверено со звуком; L2 — без звука (часы `currentTime` идут и без вывода).

## AAC и GStreamer на Linux

- Декодеры AAC в Fedora 44: `fdkaacdec` и `faad` — `gstreamer1-plugins-bad-free` (+
  `fdk-aac-free`), `avdec_aac` — `gstreamer1-plugin-libav`; демультиплексор MP4 `qtdemux` —
  `gstreamer1-plugins-good`.
- «Из коробки» на чистой Fedora 44: `dnf install webkit2gtk4.1` со слабыми зависимостями ставит
  `plugins-good` и `plugins-bad-free` с `fdk-aac-free` → AAC декодируется (`faad`, `fdkaacdec`
  есть, `avdec_aac` нет).
- Ubuntu: зависимости `.deb` — `gstreamer1.0-plugins-good`, `gstreamer1.0-libav` (ADR-26,
  `tauri.dist.conf.json`); проверка на Ubuntu 24.04 — строка L3.
- AppImage со встроенным GStreamer (L2) играет AAC на системе вовсе без плагинов GStreamer:
  хук `linuxdeploy-plugin-gstreamer` направляет `GST_PLUGIN_SYSTEM_PATH` в AppImage. Состав,
  собранный на Fedora: все плагины хоста, включая `libgstlibav`, `libgstfdkaac`, `libgstfaad`;
  размер AppImage 200 МБ. Лицензии и сокращение состава — T-004.4.

## Провалы и воспроизведение

1. **`<audio>` по asset-протоколу на WebKitGTK** (L1, L2; так же 2026-11-27 для AAC и Opus).
   Воспроизведение: стенд → (1) «Аудио», строка `asset` → MediaError 4; или (2) «Джиттер» →
   источник `asset`. Обход, проверенный здесь же: Blob URL из байтов IPC
   (`platform_media_bytes`) — play, seek, `ended`, темп работают. Караоке стенда переведено на
   Blob (T-004.2). Решение для читалки (T-304) — T-004.4.
2. **Локальная сборка AppImage на Fedora с `bundleMediaFramework`** падает:
   `linuxdeploy-plugin-gstreamer` ищет плагины в `/usr/lib/gstreamer-1.0` (раскладка Debian).
   Воспроизведение: `pnpm tauri build --bundles appimage --config src-tauri/tauri.dist.conf.json`
   → `could not find plugins directory`. Обход:
   `GSTREAMER_PLUGINS_DIR=/usr/lib64/gstreamer-1.0 GSTREAMER_HELPERS_DIR=/usr/libexec/gstreamer-1.0`.
   CI (Ubuntu) не затронут.
3. В L2 WebKit пишет `External plugin loader failed` (не найден `gst-plugin-scanner` по пути
   хука AppImage); на воспроизведение не влияет — KI-034.

## Как повторить

`just build-e2e`, затем под `xvfb-run -a` скрипт WebdriverIO, который включает роль автора
(`settings_set app.role=author`), открывает `/author/platform`, жмёт кнопки секций и читает
`[data-testid="spike-*-result"]` (тот же `startApp` из `tests/e2e/support/app.mjs`). Для L2 —
`--appimage-extract`, `MPT_E2E_APP=<AppDir>/AppRun`, контейнер `fedora:44` с
`webkitgtk6.0` (WebKitWebDriver) и `xorg-x11-server-Xvfb`, затем
`rpm -e --nodeps` всех пакетов `gstreamer1-plugin*`, `fdk-aac-free`, `libavcodec-free`.
