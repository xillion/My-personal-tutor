# mptc-tts — помощник озвучки Piper (T-108.1)

Синтез речи для компилятора `mptc` на машине автора курса (ADR-29): WAV и пословные
фонемные выравнивания по протоколу v1. В приложение и пакет курса не входит.

## Лицензия

`piper-tts` и `espeak-ng` распространяются под GPL-3.0-or-later. Они используются только на
машине автора (в отдельном venv) и никогда не поставляются с приложением и пакетами курсов.
Голоса скачиваются отдельно; их лицензии — в `mpt_core::model::TTS_VOICES`: у
`en_GB-alba-medium` CC-BY-4.0 (атрибуция обязательна), у `ru_RU-dmitri-medium` CC0-1.0.

## Установка

```sh
python3 -m venv .venv-tts
.venv-tts/bin/pip install -r tools/mptc-tts/requirements.txt
.venv-tts/bin/python tools/mptc-tts/fetch_voices.py --dir .mptc-voices
```

`fetch_voices.py` качает только голоса из `voices.lock` и сверяет SHA-256 (`.part` + rename).
Без id скачиваются все голоса.

## Переменные окружения

- `MPTC_PYTHON` — интерпретатор с `piper-tts` 1.8.0 (иначе `python3`, затем `python` из `PATH`).
- `MPTC_TTS_VOICES` — каталог с `<voice-id>.onnx` и `<voice-id>.onnx.json` (обязателен).

Протокол, кэш и пауза между предложениями: `docs/02_COURSE_FORMAT.md` §2.3.
Версия `piper-tts` закреплена в `requirements.txt` и проверяется помощником при старте.
