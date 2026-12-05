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
| L3 | Ubuntu 24.04, контейнер без пакетов GStreamer-плагинов (в системе только `libgstcoreelements`, `libgstcoretracers` из `libgstreamer1.0-0`) | WebKitGTK 2.52.6 (из AppImage, сборка CI на ubuntu-24.04) | 1.24 из AppImage: 16 плагинов белого списка ADR-24 (T-004.6) | release AppImage 85 МБ из пробного Prerelease, `xvfb-run` + tauri-driver (`podman run --init`) | нет (нет аудиосервера) | `raw/2026-12-05-ubuntu2404-appimage-{1,2}.json` (два прогона) |
| W10 | Windows 10 в VM (KVM, USB-проброс планшета, драйверы virtio от Red Hat) | WebView2 / Edge 158; DPR 1.25 | — | release-сборка (CSP действует) | да, на слух подсветка не отстаёт и не опережает | `raw/2026-12-05-win10-ink-on.json` (Ugee M808, Windows Ink вкл.); ранние прогоны в VM — `raw/2026-11-2*-win10-vm-*.json` |
| W11 | Windows 11 | — | — | — | — | не проверено (T-004.3, владелец) |
| M | macOS | — | — | — | — | не проверено: нет устройства → T-408 |

## Результаты

| Проверка | L1 Fedora 44 (debug) | L2 AppImage без системного GStreamer | W10 Windows 10 |
|----------|----------------------|--------------------------------------|----------------|
| (1) `<audio src=asset://…>` (`convertFileSrc`), AAC | **провал**: MediaError 4 `NotSupportedError`, `play()` отклонён | **провал**: то же | ok: `canplay` 24 мс, seek 13.5 за 10 мс, `ended`, 0.75× (0.74×) |
| (1) `fetch` к asset-URL | заблокирован CSP `connect-src` (ожидаемо) | то же | то же |
| (1) Blob URL из байтов IPC, AAC | ok: `canplay` 512 мс, длительность 27 с, play, seek 13.5 → 13.5 за 12 мс, `ended`, 0.75× (измерено 0.72×, `preservesPitch`) | ok: `canplay` 34 мс, seek 13.502, `ended`, 0.75× (измерено 0.75×) | ok: `canplay` 19 мс, seek 8.5 мс, `ended`, 0.75× (0.74×) |
| (2) Джиттер `currentTime`, Blob, 10 с | ошибка кадра p50 0.33 / p95 0.77 / max 17 мс; интервал обновления p50 17 мс | p50 0.18 / p95 0.86 / max 0.99 мс | p50 0.51 / p95 1.57 / max 15.7 мс; интервал p50 15.6 мс |
| (2) Джиттер, asset | провал: `canplay timeout, error code 4` | то же | ok: p50 0.53 / p95 1.57 / max 15.7 мс |
| (3) Караоке, 68 слов (покрытие таймкодами 67/68), Blob | 68 смен подсветки, порядок верный; отставание подсветки p50 7.6 / p95 15.1 / max 16.1 мс | 68 смен, порядок верный; p50 8.6 / p95 15.2 / max 41.0 мс | 68 смен, порядок верный; p50 8.7 / p95 15.0 / max 15.8 мс |
| (4) Указатель | мышь: `pointerType=mouse`, pressure 0–0.5, coalesced/predicted API есть; пера нет | то же | перо Ugee M808 (Ink вкл.): `pointerType=pen`, pressure 0–1, tiltX −6…13, tiltY 0…17, coalesced до 8 за событие |
| (5) KaTeX | `\htmlData` кликабелен (`t1`), 6 запрещённых команд без утечек, шрифты локальные | то же | запрещённые команды без утечек, шрифты локальные; `\htmlData` кликабелен (17 кликов, последний `t3`; повтор раздела владельцем) |
| (6) CSP | inline-скрипт и `eval` заблокированы (3 нарушения) | то же | inline и `eval` заблокированы; лишнее нарушение `connect-src` к `/_app/version.json` (KI-026) |

## Перо (Ugee M808)

| Строка | Драйвер / режим | `pointerType` | `pressure` | Наклон | Coalesced |
|--------|-----------------|---------------|------------|--------|-----------|
| W10 | драйвер Ugee, Windows Ink вкл. | `pen` | 0…1 | `tiltX` −6…13, `tiltY` 0…17 | до 8 за событие (2006 на 909 move) |
| W10 (VM, 2026-11-29) | Windows Ink вкл. | `pen` | 0…0.77 | `tiltX` 0…31 | до 6 |
| W10 | Windows Ink выкл. | не проверено: в настройках установленного драйвера Ugee переключателя Windows Ink не нашлось | | | |
| Fedora 44 (Wayland, 2026-11-29) | без драйвера производителя | **`mouse`** | 0…0.5 (значение мыши) | нет | до 7 |

На Windows с Windows Ink перо даёт нажим и наклон — достаточно для T-501. На Linux WebKitGTK
отдаёт перо как мышь (KI-022): нажима нет, решение — T-004.4 (ADR-19).

## L3: AppImage с белым списком плагинов (T-004.6)

| Проверка | Прогон 1 | Прогон 2 |
|----------|----------|----------|
| (1) asset | провал: MediaError 4 (ожидаемо, WebKitGTK) | то же |
| (1) Blob, AAC | ok: `canplay` 58 мс, seek 13.5 за 6 мс, `ended`, 0.75× | ok: `canplay` 46 мс, seek 5 мс, `ended`, 0.75× |
| (2) Джиттер, Blob | p50 0.18 / p95 0.86 / max 0.97 мс; интервал p50 16 мс | p50 0.17 / p95 0.81 / max 1.03 мс |
| (3) Караоке, Blob | 68 смен, порядок верный; p50 7.9 / **p95 18.5** / max 20 мс | p50 7.9 / **p95 21.0** / max 28 мс |
| (6) CSP после blur/focus/visibilitychange | `version.json` не запрашивается (KI-026 закрыт); остались ожидаемые: `connect-src` к asset (проба), inline, `eval` | то же |

Караоке выше порога приёмки (p95 ≤ 17 мс) на 1.5–4 мс: медиана как на L1/L2/W10, хвост толще.
Окружение — контейнер под Xvfb без GPU и аудиоустройства, WebKitGTK 2.52 (L2 — 2.54). Отставание
меньше 1.3 кадра, на слух не различимо (порог заметности рассинхрона звука и картинки — десятки
мс). Та же AppImage на Fedora 44 с экраном, GPU и звуком (владелец, 2026-12-05): 68 смен, порядок
верный, p50 8.0 / p95 15.6 / max 16.1 мс — в пределах приёмки; превышение — окружение
контейнера (KI-039 закрыт).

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

## Решения (T-004.4, 2026-12-05)

Приняты по строкам L1, L2, W10; W11 ещё не прогнан (T-004.3, владелец) — при расхождении
решения дополняются; L3 — T-004.6; macOS — T-408.

| Провал / открытый вопрос | Решение |
|--------------------------|---------|
| 1. `asset://` в `<audio>` на WebKitGTK | Единый путь на всех ОС — Blob URL из байтов команды `course_media` (ADR-12, T-304); лимит 32 МиБ на файл |
| 2. Локальная сборка AppImage на Fedora | Скрипт-витрина плагинов задаёт `GSTREAMER_PLUGINS_DIR`/`GSTREAMER_HELPERS_DIR` (ADR-24, T-004.6) |
| 3. `External plugin loader failed` (KI-034) | Безвредно; проверка на AppImage из CI — T-004.6 |
| Состав GStreamer в AppImage, 200 МБ | Белый список плагинов, AAC — `faad`, без FFmpeg и fdk-aac; цель ≤ 100 МБ (ADR-24, T-004.6) |
| Перо на Linux как `mouse` (KI-022) | Ограничение WebKitGTK; режим мыши с `simulatePressure` (ADR-19, T-501) |
| Windows Ink выкл. | Не проверено; тот же режим мыши (ADR-19) |
| CSP и `/_app/version.json` (KI-026) | `version.pollInterval: 0` + `connect-src 'self'` (`01_ARCHITECTURE.md` §4a, T-004.6) |
| Караоке | В пределах кадра на всех строках — ADR-29 без изменений |

## Как повторить

`just build-e2e`, затем под `xvfb-run -a` скрипт WebdriverIO, который включает роль автора
(`settings_set app.role=author`), открывает `/author/platform`, жмёт кнопки секций и читает
`[data-testid="spike-*-result"]` (тот же `startApp` из `tests/e2e/support/app.mjs`). Для L2 —
`--appimage-extract`, `MPT_E2E_APP=<AppDir>/AppRun`, контейнер `fedora:44` с
`webkitgtk6.0` (WebKitWebDriver) и `xorg-x11-server-Xvfb`, затем
`rpm -e --nodeps` всех пакетов `gstreamer1-plugin*`, `fdk-aac-free`, `libavcodec-free`.
