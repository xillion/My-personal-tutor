# Сырые результаты спайков T-004

JSON со стенда `/dev/spikes` (с T-004.5 — `/author/platform`) («Скопировать результат в JSON»). Пути обезличены стендом
(`$APPDATA/…`, `~`); перед коммитом проверено, что в файлах нет имён пользователей ОС.
Сводный отчёт — `docs/spikes/2026-12-platforms.md` (T-004.2).

| Файл | ОС | Сборка | Примечание |
|------|----|--------|------------|
| `2026-11-27-fedora44-dev.json` | Fedora 44, WebKitGTK 2.54 | `just dev` (CSP не действует) | первый прогон |
| `2026-11-27-fedora44-spikes-build.json` | Fedora 44 | `just build-spikes` (CSP действует) | первый прогон |
| `2026-11-27-fedora44-dev-2.json` | Fedora 44 | `just dev` | после исправлений джиттера (blob) и ползунка TTS |
| `2026-12-04-fedora44-e2e-build.json` | Fedora 44, WebKitGTK 2.54.3 | `just build-e2e`, стенд `/author/platform` (T-004.5), со звуком | T-004.2, строка L1 |
| `2026-12-04-fedora44-noaac-appimage.json` | Fedora 44 в контейнере без плагинов GStreamer | release AppImage со встроенным GStreamer | T-004.2, строка L2 |
| `2026-11-27-win10-vm-ci-spikes.json` | Windows 10 (VM), WebView2 | CI-артефакт стенда `/dev/spikes` (`--debug`, CSP действует), мышь | T-004.3, ранний прогон |
| `2026-11-29-fedora44-dev-ugee.json` | Fedora 44 KDE, Wayland, WebKitGTK 2.54.3 | `just dev`, Ugee M808 | T-004.3: перо приходит как `mouse` (KI-022) |
| `2026-11-29-win10-vm-ugee.json` | Windows 10 (VM), WebView2 | CI-артефакт стенда `/dev/spikes`, Ugee M808, Windows Ink вкл. | T-004.3, ранний прогон |
| `2026-12-05-win10-ink-on.json` | Windows 10, WebView2 / Edge 158, DPR 1.25 | release-сборка, стенд `/author/platform` (T-004.5), Ugee M808, Windows Ink вкл. | T-004.3, строка W10 |
| `2026-12-05-ubuntu2404-appimage-1.json`, `-2.json` | Ubuntu 24.04 в контейнере без плагинов GStreamer | AppImage 85 МБ из пробного Prerelease (белый список, T-004.6) | T-004.6, строка L3 |

Предварительные выводы (решения — T-004.4):
- `<audio src=asset://…>` (`convertFileSrc`) на WebKitGTK не играет ни AAC (`.m4a`), ни Opus (`.ogg`):
  MediaError 4 `NotSupportedError` — и в dev, и в сборке с CSP.
- Blob URL из байтов IPC (`spike_media_bytes`) играет оба формата: play, seek, `ended`, 0.75×.
- `fetch` к asset-URL в сборке с CSP блокируется `connect-src` (ожидаемо).
- Джиттер `currentTime` (blob, m4a, 10 с): ошибка кадра p50 0.25 мс, p95 0.84 мс, max 17 мс;
  интервал обновления p50 16 мс — достаточно для караоке.
- CSP: inline-скрипт и `eval` заблокированы. KaTeX: `\htmlData` работает, 6 запрещённых
  команд не дают утечек, шрифты загружаются локально.
- TTS (speech-dispatcher + espeak-ng): голоса en/ru выбираются, ползунок скорости работает;
  качество голоса неприемлемо для детей (KI-021).
- Перо: см. отчёт `../2026-12-platforms.md` (Ugee M808 на Windows и Linux).
