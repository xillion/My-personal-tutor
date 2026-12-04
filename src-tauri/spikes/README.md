# Тестовое аудио стенда проверок

- `speech.m4a` + `speech.json` — озвучка ~27 с английского текста голосом Piper
  `en_GB-alba-medium` и таймкоды слов в формате `mptc tts --say` (`docs/02_COURSE_FORMAT.md`
  §2.3). Собрано прототипом конвейера ADR-29 (помощник `tools/mptc-tts/mptc_tts.py`, `piper-tts`
  1.8.0, рецепт аудио T-104); после T-108.4 пересоздаётся командой
  `mptc tts --say "<текст из speech.json>" --voice en_GB-alba-medium -o src-tauri/spikes/speech`.
- Атрибуция голоса (CC BY 4.0): Synthesized speech: Piper voice en_GB-alba-medium (alba dataset,
  University of Edinburgh DataShare, handle 10283/3270; base model hifi_tts_92, Hi-Fi TTS),
  CC BY 4.0.
- `speech.ogg` — прежняя озвучка `espeak-ng` для сравнения Opus; удаляется в T-004.5.
