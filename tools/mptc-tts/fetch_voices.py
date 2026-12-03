#!/usr/bin/env python3
"""Скачать голоса Piper из `rhasspy/piper-voices` с проверкой SHA-256 по `voices.lock`.

`python3 -I fetch_voices.py --dir <dir> [voice-id ...]`; без id — все голоса из замка.
"""

from __future__ import annotations

import argparse
import hashlib
import shutil
import sys
import urllib.request
from pathlib import Path

LOCK = Path(__file__).with_name("voices.lock")
CHUNK = 64 * 1024


def sha256(path: Path) -> str:
    hasher = hashlib.sha256()
    with path.open("rb") as file:
        for chunk in iter(lambda: file.read(CHUNK), b""):
            hasher.update(chunk)
    return hasher.hexdigest()


def read_lock() -> dict[str, list[tuple[str, str, str]]]:
    """id голоса → [(имя файла, sha256, base URL)]."""
    voices: dict[str, list[tuple[str, str, str]]] = {}
    for raw in LOCK.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        fields = line.split()
        if len(fields) != 4:
            raise SystemExit(f"mptc-tts: bad voices.lock line: {raw!r}")
        voice, onnx, config, base = fields
        voices[voice] = [
            (f"{voice}.onnx", onnx, base),
            (f"{voice}.onnx.json", config, base),
        ]
    return voices


def fetch(url: str, target: Path, expected: str) -> bool:
    """Скачать `url` в `target`, если файла с нужным хешем ещё нет."""
    if target.is_file() and sha256(target) == expected:
        print(f"{target.name}: ok")
        return True
    part = target.with_name(f"{target.name}.part")
    try:
        with urllib.request.urlopen(url, timeout=120) as response, part.open(
            "wb"
        ) as out:
            shutil.copyfileobj(response, out)
    except OSError as exc:
        part.unlink(missing_ok=True)
        print(f"mptc-tts: {target.name}: {exc}", file=sys.stderr)
        return False
    actual = sha256(part)
    if actual != expected:
        part.unlink(missing_ok=True)
        print(
            f"mptc-tts: {target.name}: SHA-256 {actual} != {expected}",
            file=sys.stderr,
        )
        return False
    part.replace(target)
    print(f"{target.name}: downloaded")
    return True


def main() -> int:
    parser = argparse.ArgumentParser(description="Download Piper voices")
    parser.add_argument("--dir", required=True, help="каталог для голосов")
    parser.add_argument("voices", nargs="*", help="id голосов; пусто — все")
    args = parser.parse_args()
    voices = read_lock()
    wanted = args.voices or list(voices)
    unknown = [voice for voice in wanted if voice not in voices]
    if unknown:
        print(f"mptc-tts: unknown voice: {', '.join(unknown)}", file=sys.stderr)
        return 1
    root = Path(args.dir)
    root.mkdir(parents=True, exist_ok=True)
    for voice in wanted:
        for name, expected, base in voices[voice]:
            if not fetch(base + name, root / name, expected):
                return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
