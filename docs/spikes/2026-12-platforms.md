# Платформенные спайки T-004: сводный отчёт

Задачи: T-004.2 (Linux, шаблон), T-004.3 (Windows), решения — T-004.4 (`architect`).
Стенд — `/dev/spikes` (T-004.1). Сырые JSON — `docs/spikes/raw/` (описание файлов — `raw/README.md`).
Состояние на 2026-11-30: отчёт собран из имеющихся прогонов; незакрытые клетки помечены
«не проверено» с указанием, кто и как проверит.

Обозначения: **да** — работает; **нет** — провал (шаги воспроизведения — §9); **частично** —
работает с оговоркой; **н/п** — не проверено.

## 1. Окружения

| Строка | ОС / WebView | Сборка | JSON |
|--------|--------------|--------|------|
| Fedora 44 | Fedora 44 KDE Plasma, Wayland; WebKitGTK `webkit2gtk4.1-2.54.3-2.fc44`; GStreamer 1.28.9; DPR 2 | `just dev` (CSP не действует) и `just build-spikes` (CSP действует) | `2026-11-27-fedora44-dev.json`, `…-dev-2.json`, `…-spikes-build.json`, `2026-11-29-fedora44-dev-ugee.json` |
| Ubuntu 24.04 | WebKitGTK `libwebkit2gtk-4.1-0 2.52.6-0ubuntu0.24.04.1`; GStreamer 1.24.2 (по packages.ubuntu.com, noble) | — | н/п (§7) |
| AppImage без AAC | AppImage с `bundleMediaFramework` на чистой системе без декодера AAC | — | н/п: ожидает чистую VM (§8) |
| Windows 10 (Ink вкл.) | Windows 10 VM, WebView2 / Edge 152 и 158; DPR 1.25 | CI-артефакт spikes (`--debug`, CSP действует) | `2026-11-27-win10-vm-ci-spikes.json` (мышь), `2026-11-29-win10-vm-ugee.json` (Ugee M808, Windows Ink вкл.) |
| Windows 10 (Ink выкл.) | то же | то же | н/п: владелец, повтор раздела (4) с выключенным Windows Ink в драйвере Ugee |
| Windows 11 | — | CI-артефакт spikes | н/п: владелец, полный прогон (нужна машина/VM с Windows 11) |
| macOS | — | — | не проверено: нет устройства (ADR-24); перенос в чек-лист T-408 |

Версии GStreamer на Fedora 44 (`rpm -q`, все пакеты — официальные репозитории Fedora, не RPM Fusion):
`gstreamer1-1.28.9`, `gstreamer1-plugins-base-1.28.9`, `gstreamer1-plugins-good-1.28.9`,
`gstreamer1-plugin-libav-1.28.9` (+ `libavcodec-free-8.1.3`), `gstreamer1-plugins-bad-free-1.28.9`
(+ `faad2-libs`, `fdk-aac-free`), `gstreamer1-plugins-ugly-free-1.28.9`. `dnf` указывает причину
установки `libav`, `good`, `bad-free` — «Group» (поставлены группой рабочего стола, вручную не
ставились).

## 2. Аудио (раздел 1): asset (`convertFileSrc`) и Blob URL по формату

Файлы: `speech.m4a` (AAC-LC, моно, 64 kbps, 334 КБ) и `speech.ogg` (Opus, 205 КБ), 36.1 с.
Проверки: `canplay`, play, seek на 50 %, `ended`, `playbackRate = 0.75` с `preservesPitch`.

| Строка | m4a · asset | m4a · blob | ogg · asset | ogg · blob |
|--------|-------------|------------|-------------|------------|
| Fedora 44 (dev и build) | **нет**: MediaError 4, `NotSupportedError` (§9.1) | **да**: canplay 99–118 мс, seek 18.05 с за 4–11 мс, `ended`, 0.75× + `preservesPitch` | **нет**: то же (§9.1) | **да**: canplay 96–105 мс, seek 9–36 мс, `ended`, 0.75× |
| Ubuntu 24.04 | н/п | н/п | н/п | н/п |
| AppImage без AAC | н/п | н/п | н/п | н/п |
| Windows 10 | **да**: canplay 29–39 мс, seek 12 мс, `ended`, 0.75× + `preservesPitch` (прогон 11-27); в прогоне 11-29 после play проба оборвалась, seek-поля пустые | **да**: canplay 28–30 мс, seek 10–12 мс, `ended`; 0.75× не записано | **частично**: 11-27 — только canplay/длительность; 11-29 — полный цикл, seek 21 мс, 0.75× | **да** (11-29): seek 28.5 мс, `ended`, 0.75× |
| Windows 11 | н/п | н/п | н/п | н/п |
| macOS | не проверено: нет устройства (T-408) | | | |

Наблюдения:
- `canPlayType` везде `maybe` — по нему нельзя судить о поддержке.
- `fetch` к asset-URL в сборке с CSP блокируется `connect-src` (ожидаемо, см. §6); в `just dev`
  `fetch` проходит (`assetFetch: ok`).
- Поле `measuredRate` (оценка фактической скорости по `currentTime`) нестабильно: 0.41–0.76 при
  заданных 0.75 — оценка стенда за короткое окно, на решение не влияет; для T-304 мерить точнее.
- **Причина провала asset на Linux — не кодек.** На Fedora установлены `avdec_aac`, `faad`,
  `fdkaacdec`, `opusdec`, `qtdemux`, и те же файлы через Blob URL играют. Падают *оба* формата,
  т. е. проблема в источнике `asset://`: WebKitGTK отдаёт медиа в GStreamer, у которого нет
  обработчика схемы `asset://` (tauri-apps/tauri#3725, #14402). В Tauri **2.13.0**
  (2026-11-28, PR #15965) это исправлено GStreamer-плагином `libgsttauriasset.so`: в `.deb`/`.rpm`
  он кладётся в `/usr/lib/<productName>/gstreamer-1.0`, в AppImage — только при
  `bundleMediaFramework`, `tauri dev` скачивает его в каталог инструментов. По release notes:
  плагин скачивается при сборке и **читает файл напрямую, не применяя `assetProtocol.scope`**.
  Проект сейчас на `tauri 2.12.7` — в прогонах плагина не было. Вопрос для T-004.4 (§10).

### AAC на Linux: пакеты и «из коробки»

| Дистрибутив | Декодер AAC | Opus | «Из коробки» |
|-------------|-------------|------|--------------|
| Fedora 44 KDE (машина разработчика) | `avdec_aac` (`gstreamer1-plugin-libav`, официальный репозиторий Fedora), также `faad`/`fdkaacdec` (`gstreamer1-plugins-bad-free`) | `opusdec` (`gstreamer1-plugins-base`) | да: `gst-inspect-1.0 avdec_aac` находит декодер; пакеты стоят как часть группы рабочего стола. На чистой установке не перепроверялось |
| Ubuntu 24.04 desktop | `avdec_aac` в `gstreamer1.0-libav 1.24.1-1build1` (universe); `faad` в `gstreamer1.0-plugins-bad 1.24.2-1ubuntu4` (universe, зависит от `libfaad2`) | `opusdec` в `gstreamer1.0-plugins-base 1.24.2` (main) | **не гарантирован**: `libwebkit2gtk-4.1-0` зависит только от `gstreamer1.0-plugins-base` и `-good`; `ubuntu-desktop`/`ubuntu-desktop-minimal 1.539` не тянут `libav`/`bad`. `gstreamer1.0-libav` рекомендуется метапакетом `ubuntu-restricted-addons` (его ставит `ubuntu-restricted-extras`, multiverse). Фактическое наличие на свежей установке — н/п (§7) |

Вывод: Opus декодируется на обоих дистрибутивах базовыми плагинами, которые WebKitGTK тянет
сам; для AAC на Ubuntu нужен `gstreamer1.0-libav` (или `gstreamer1.0-plugins-bad`), на Fedora —
`gstreamer1-plugin-libav` (или `gstreamer1-plugins-bad-free`).

### Что класть в AppImage

Опция Tauri v2 — `bundle > linux > appimage > bundleMediaFramework: true`
(`tauri-utils` `AppImageConfig::bundle_media_framework`, сверено по исходнику 2.10.4: «Include
additional gstreamer dependencies… increases the bundle size by ~15-35MB»). Как работает
(`tauri-bundler`, `linuxdeploy-plugin-gstreamer.sh`): копирует **все** плагины из каталога
GStreamer машины сборки (`/usr/lib/<arch>-linux-gnu/gstreamer-1.0` или `GSTREAMER_PLUGINS_DIR`)
и helpers; плагины из `-bad` — только при `GSTREAMER_INCLUDE_BAD_PLUGINS=1`. Значит, состав
AppImage определяется пакетами на CI-раннере: для AAC на `ubuntu-24.04` перед сборкой нужно
установить `gstreamer1.0-plugins-base`, `gstreamer1.0-plugins-good` (`qtdemux`) и
`gstreamer1.0-libav` (`avdec_aac`). Лицензии (LGPL, у `libav` — сборка FFmpeg из дистрибутива) и
реальный прирост размера — T-004.4.

## 3. Джиттер `currentTime` (раздел 2, rAF, 10 с)

Ошибка кадра — отклонение `currentTime` от ожидаемого, мс; интервал — между обновлениями.

| Строка | Источник | Ошибка кадра p50 / p95 / max | Интервал p50 / p95 / max |
|--------|----------|------------------------------|--------------------------|
| Fedora 44 | blob, m4a | 0.25 / 0.84 / 17 (dev-2); 0.35 / 0.79 / 19 (ugee) | 16 / 17 / 65; 17 / 17 / 36 |
| Fedora 44 | blob, ogg | 0.35 / 0.80 / 20.85 | 17 / 17 / 23 |
| Fedora 44 | asset | **нет**: `canplay timeout, error code 4` (как §9.1) | — |
| Windows 10 | asset, m4a | 0.59–0.60 / 1.99–2.05 / 15.7 | 15.6 / 15.7 / 31.3 |
| Windows 10 | blob, m4a | 0.55–0.61 / 2.02–2.9 / 15.6–21.97 | 15.6 / 15.7 / 46.9 |
| Windows 10 | asset, ogg | 0.58–0.61 / 2.54–4.21 / 15.6 | 15.6 / 15.7 / 31.3–62.5 |
| Windows 10 | blob, ogg | 0.55–0.56 / 4.79–4.99 / 15.7–16.41 | 15.6 / 15.7 / 46.7–46.9 |
| Ubuntu 24.04, Windows 11 | — | н/п | н/п |
| macOS | — | не проверено: нет устройства (T-408) | |

Вывод: p95 ≤ 5 мс, max ≤ 22 мс на всех проверенных строках — для караоке (подсветка слов) хватает.
Первые прогоны Fedora (11-27, dev и build) джиттер не дали: стенд мерил только asset; после
исправления стенда (dev-2) мерится и blob.

## 4. TTS (раздел 3, крейт `tts`)

| Строка | Бэкенд | Голоса en / ru | Речь | Скорость | Качество |
|--------|--------|----------------|------|----------|----------|
| Fedora 44 | SpeechDispatcher (espeak-ng) | 8 / 3 (всего 14595 записей) | да: en-US «English (America)», ru «Russian», задержка 438–501 мс | да: шкала −100…100, проверены 0.75–1.75× | **неприемлемо** для детей (KI-021) |
| Windows 10 | WinRT | 0 / 2 (Irina, Pavel) | ru — да (51–300 мс); en-US — **нет**: `no system voice for language "en-US"` (§9.3) | да: шкала 0.5…6, 1.0–1.25× | **неприемлемо** (оценка владельца, KI-021) |
| Ubuntu 24.04, Windows 11 | — | н/п | н/п | н/п | н/п |
| macOS | — | не проверено: нет устройства (T-408) | | | |

Направление, одобренное владельцем (KI-021): Piper (`piper1-gpl`). Первая проба
(`docs/PIPER.md` §7, `ru_RU-dmitri-medium`, i5-8300H): загрузка 0.66 с, RTF 0.053–0.072,
≈ 380 МБ RAM, тайминги слов из выравнивания работают; нужна нормализация чисел. ADR — T-004.4.

## 5. Перо (раздел 4, Pointer Events)

| Строка | Устройство | `pointerType` | `pressure` | Наклон | Coalesced | Ластик |
|--------|------------|---------------|------------|--------|-----------|--------|
| Fedora 44 | мышь | `mouse` | 0…0.5 | нет | до 3 за кадр | — |
| Fedora 44 | Ugee M808 | **`mouse`** (§9.2, KI-022) | 0…0.5 (значение мыши) | нет | да, до 7 за кадр (6691 на 6010 move) | нет |
| Windows 10 (Ink вкл.) | Ugee M808 | `pen` | 0…0.77 | `tiltX` 0…31, `tiltY` −8…17 | да, до 6 за кадр (6083 на 2467 move) | да |
| Windows 10 (Ink выкл.) | Ugee M808 | н/п: владелец | | | | |
| Windows 10 | мышь | `mouse` | 0…0.5 | нет | до 2 | — |
| Windows 11 | Ugee M808 | н/п: владелец | | | | |
| Ubuntu 24.04 | — | н/п (без планшета проверка бессмысленна; при наличии — владелец) | | | | |
| macOS | — | не проверено: нет устройства (T-408) | | | | |

API: `getCoalescedEvents` и `getPredictedEvents` есть на обеих платформах; `maxTouchPoints` 0.

## 6. KaTeX (раздел 5) и CSP (раздел 6)

| Строка | KaTeX `\htmlData` (клик → `data-t`) | Запрещённые команды (6) | Шрифты локально | inline-скрипт | `eval` | Нарушения CSP |
|--------|-------------------------------------|--------------------------|-----------------|---------------|--------|---------------|
| Fedora 44, `just dev` | да (3 части, `t1`) | утечек нет | да | не блокируется (CSP в dev не действует — ожидаемо) | не блокируется | 0 |
| Fedora 44, `just build-spikes` | да | утечек нет | да | заблокирован | заблокирован | `connect-src asset://…` (fetch стенда), `script-src-elem inline`, `script-src eval` — все ожидаемые |
| Windows 10 | да | утечек нет | да | заблокирован | заблокирован | inline, eval, `connect-src http://asset.localhost/…` (fetch стенда) — ожидаемые; плюс `connect-src http://tauri.localhost/_app/version.json` (§9.4) |
| Ubuntu 24.04 | н/п (кандидат на CI-job, §7) | | | | | |
| Windows 11 | н/п | | | | | |
| macOS | не проверено: нет устройства (T-408) | | | | | |

## 7. Ubuntu 24.04 — следующий шаг (CI, без звука)

В этой задаче не запускалось. Предложение для отдельного шага (job `spikes-ubuntu` в
`.github/workflows/ci.yml`, `runs-on: ubuntu-24.04`, по `workflow_dispatch`):
1. Записать версии: `dpkg-query -W libwebkit2gtk-4.1-0 'gstreamer1.0-*'` и
   `gst-inspect-1.0 avdec_aac; gst-inspect-1.0 faad` — **до** установки кодеков (наличие AAC на
   образе раннера; образ раннера ≠ desktop-установка, это оговорить в отчёте).
2. `just build-spikes`, запуск под `xvfb-run` через имеющуюся связку WebdriverIO + `tauri-driver`
   (T-007): открыть `/dev/spikes`, прогнать разделы 1, 2, 5, 6, забрать JSON артефактом.
   Звук не нужен: вывод в `GST_AUDIO_SINK`-заглушку/без аудиоустройства (проверить, что
   `canplay`/seek/`ended` отрабатывают без звуковой карты; если нет — записать как ограничение).
3. Повторить шаг 2 после `apt-get install gstreamer1.0-libav` — сравнить m4a.
Разделы 3 (TTS) и 4 (перо) на CI не проверяются — только вручную на VM владельцем.

## 8. AppImage без AAC — ожидает: чистая VM без кодеков

Инструкция владельцу:
1. Сборка (CI или Ubuntu 24.04 с `gstreamer1.0-libav` и `-plugins-good`): в конфиг сборки
   спайков добавить `"bundle": {"linux": {"appimage": {"bundleMediaFramework": true}}}` и собрать
   AppImage с feature `spikes` (`pnpm tauri build --debug --bundles appimage --features spikes`).
   Записать размер AppImage с опцией и без.
2. Чистая VM Ubuntu 24.04 desktop **без** галочки «сторонние кодеки» в установщике. Проверить
   отсутствие декодера: `gst-inspect-1.0 avdec_aac` и `gst-inspect-1.0 faad` → «No such element».
3. Запустить AppImage, `/dev/spikes`, раздел (1) и (2): m4a и ogg, asset и blob. Скопировать JSON
   в `docs/spikes/raw/<дата>-ubuntu2404-appimage.json`.
4. Ожидание: blob играет оба формата (декодер из AppImage); asset — зависит от версии Tauri
   (до 2.13 — MediaError 4, как §9.1).

## 9. Провалы и воспроизведение

### 9.1 Linux: `<audio>` с `asset://` не играет (m4a и ogg)
1. Fedora 44, WebKitGTK 2.54.3, `tauri 2.12.7`; `just dev` или `just build-spikes`.
2. Открыть `/dev/spikes`, раздел «Аудио», «Подготовить файлы», запустить пробу asset для
   `speech.m4a` и `speech.ogg`.
3. Факт: `error.code = 4` (`MEDIA_ERR_SRC_NOT_SUPPORTED`), `play()` → `NotSupportedError`,
   `canplay` не приходит; джиттер — `canplay timeout, error code 4`.
   Ожидание: воспроизведение, как через Blob URL из тех же байтов (работает).
4. Дополнительно: `gst-inspect-1.0 avdec_aac` и `opusdec` находят декодеры — кодек ни при чём.
Обход: Blob URL из байтов IPC (`spike_media_bytes`) — проверен. Альтернатива: Tauri ≥ 2.13 с
плагином `libgsttauriasset.so` (не проверено; см. оговорку про scope в §2).

### 9.2 Linux: перо Ugee M808 приходит как `mouse` (KI-022)
1. Fedora 44 KDE, Wayland, WebKitGTK 2.54.3; Ugee M808 по USB; `just dev`.
2. `/dev/spikes`, раздел «Перо»: рисовать пером с разным нажимом и наклоном.
3. Факт: `pointerType: "mouse"`, `pressure` 0…0.5, `tiltX/Y` 0. Ожидание: `pen`, давление 0…1.
4. Контроль: в GIMP на той же системе давление и наклон есть.
Не проверено: X11-сессия / `GDK_BACKEND=x11`, `libinput list-devices`, другие версии WebKitGTK.

### 9.3 Windows 10: нет английского голоса WinRT
1. Windows 10 (русская), CI-артефакт spikes; `/dev/spikes`, раздел «TTS», язык en-US.
2. Факт: `{"code":"app.invalid_argument","message":"no system voice for language \"en-US\""}`;
   голосов всего 2 (ru). Ожидание: голос en-US. Обход в ОС: «Параметры → Время и язык → Речь →
   добавить голос» (не проверено). Решение по направлению — Piper (KI-021).

### 9.4 Windows 10: CSP блокирует `_app/version.json` (наблюдение)
1. Прогон 2026-11-29 (`2026-11-29-win10-vm-ugee.json`): нарушение
   `connect-src http://tauri.localhost/_app/version.json`.
2. Причина вероятна: проверка версии SvelteKit (`updated`), `connect-src` не содержит `'self'`.
   Функционально не мешает; в прогонах Fedora не появлялось. Решить в T-004.4: убрать проверку
   версии в SPA или разрешить; при отказе — запись в `KNOWN_ISSUES.md`.

### Неполные пробы (не провалы, повторить)
- Windows 10: m4a · asset в прогоне 11-29 — проба оборвалась после play (seek-поля `null`);
  ogg в прогоне 11-27 — только canplay. В совокупности двух прогонов полный цикл есть для всех
  комбинаций, но `playbackRate`/`preservesPitch` для m4a · blob не записаны ни в одном прогоне,
  а ogg · asset полностью прошёл только 11-29. Повторить при прогоне Windows 11.

## 10. Вопросы к T-004.4

1. Источник аудио: Blob URL по умолчанию на Linux (проверен), asset — на Windows (работает и
   так). Или обновление до Tauri ≥ 2.13 и asset везде — тогда учесть, что плагин скачивается при
   сборке (сетевой артефакт, сверка SHA-256) и **не применяет `assetProtocol.scope`** (ADR-17).
2. GStreamer в AppImage: `bundleMediaFramework: true`, состав пакетов на раннере (`-base`, `-good`,
   `-libav`), лицензии, размер; зависимости `.deb` (`gstreamer1.0-libav`) и `.rpm`
   (`gstreamer1-plugin-libav`). Альтернатива — Opus как основной формат курсов (декодер в
   `-base` на обоих дистрибутивах, Windows — играет).
3. TTS: ADR по Piper (KI-021, `docs/PIPER.md`).
4. Перо на Linux (KI-022): постоянная толщина или нативный источник событий (ADR-19).
5. CSP `version.json` (§9.4).
