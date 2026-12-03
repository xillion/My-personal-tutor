#!/usr/bin/env python3
"""Помощник `mptc`: синтез Piper по протоколу v1 (`docs/02_COURSE_FORMAT.md` §2.3).

Запрос — JSON в stdin, ответ — JSON в stdout, диагностика — только в stderr.
WAV пишутся в `--out-dir/<i>.wav`. Запускается только компилятором на машине автора.
"""

from __future__ import annotations

import argparse
import importlib.metadata
import json
import os
import sys
import wave
from typing import Any

PIPER_VERSION = "1.8.0"
PROTOCOL = 1


class HelperError(Exception):
    """Отказ помощника с кодом выхода."""

    def __init__(self, code: int, message: str) -> None:
        super().__init__(message)
        self.code = code


def check_piper() -> Any:
    """Проверить закреплённую версию `piper-tts` и импортировать `piper`."""
    hint = "pip install -r tools/mptc-tts/requirements.txt"
    try:
        found = importlib.metadata.version("piper-tts")
    except importlib.metadata.PackageNotFoundError:
        raise HelperError(3, f"piper-tts is not installed\n{hint}") from None
    if found != PIPER_VERSION:
        raise HelperError(3, f"piper-tts {found} installed, {PIPER_VERSION} required")
    try:
        import piper
    except ImportError as exc:
        raise HelperError(3, f"cannot import piper: {exc}\n{hint}") from exc
    return piper


def word_phonemes(voice: Any, word: str) -> list[str]:
    """Фонемы одного слова: группы `phonemize` склеены пробелом."""
    if not word:
        return []
    out: list[str] = []
    for group in voice.phonemize(word):
        if not group:
            continue
        if out:
            out.append(" ")
        out.extend(group)
    return out


def synthesize_job(
    voice: Any,
    config: Any,
    job: dict[str, Any],
    sentence_silence_ms: int,
    out_dir: str,
    index: int,
) -> dict[str, Any]:
    """Синтезировать один job в `<out_dir>/<index>.wav`."""
    sample_rate = voice.config.sample_rate
    silence = b"\x00\x00" * round(sample_rate * sentence_silence_ms / 1000)
    frames = bytearray()
    sentences = []
    for position, sentence in enumerate(job["sentences"]):
        start = len(frames) // 2
        audio = bytearray()
        phonemes: list[list[Any]] = []
        for chunk in voice.synthesize(
            sentence["text"], config, include_alignments=True
        ):
            alignments = chunk.phoneme_alignments
            if alignments is None:
                raise HelperError(4, "voice has no phoneme alignments")
            audio.extend(chunk.audio_int16_bytes)
            phonemes.extend([a.phoneme, int(a.num_samples)] for a in alignments)
        samples = len(audio) // 2
        total = sum(num for _, num in phonemes)
        if total != samples:
            raise HelperError(
                4,
                f"sentence {position}: phoneme alignments sum {total} "
                f"!= audio samples {samples}",
            )
        sentences.append({
            "start": start,
            "samples": samples,
            "phonemes": phonemes,
            "words": [word_phonemes(voice, word) for word in sentence["words"]],
        })
        frames.extend(audio)
        if position + 1 < len(job["sentences"]):
            frames.extend(silence)

    path = os.path.join(out_dir, f"{index}.wav")
    with wave.open(path, "wb") as wav:
        wav.setnchannels(1)
        wav.setsampwidth(2)
        wav.setframerate(sample_rate)
        wav.writeframes(bytes(frames))
    return {"samples": len(frames) // 2, "sentences": sentences}


def main() -> int:
    parser = argparse.ArgumentParser(description="Piper TTS helper for mptc")
    parser.add_argument("--model", required=True, help="путь к <voice>.onnx")
    parser.add_argument("--out-dir", required=True, help="каталог для <i>.wav")
    args = parser.parse_args()
    sys.stdin.reconfigure(encoding="utf-8")
    sys.stdout.reconfigure(encoding="utf-8")
    try:
        piper = check_piper()
        request = json.load(sys.stdin)
        if request.get("protocol") != PROTOCOL:
            raise HelperError(2, f"unsupported protocol {request.get('protocol')}")
        os.makedirs(args.out_dir, exist_ok=True)
        voice = piper.PiperVoice.load(args.model, include_alignments=True)
        config = piper.SynthesisConfig(length_scale=float(request["length_scale"]))
        silence_ms = int(request["sentence_silence_ms"])
        jobs = [
            synthesize_job(voice, config, job, silence_ms, args.out_dir, index)
            for index, job in enumerate(request["jobs"])
        ]
        response = {
            "protocol": PROTOCOL,
            "piper_version": PIPER_VERSION,
            "onnxruntime_version": importlib.metadata.version("onnxruntime"),
            "sample_rate": voice.config.sample_rate,
            "jobs": jobs,
        }
        json.dump(response, sys.stdout, ensure_ascii=False)
        sys.stdout.write("\n")
        return 0
    except HelperError as err:
        print(f"mptc-tts: {err}", file=sys.stderr)
        return err.code
    except Exception as exc:  # noqa: BLE001 — протокол: любая ошибка → код 1
        print(f"mptc-tts: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
