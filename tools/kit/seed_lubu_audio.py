"""Import Lu Bu's 14 approved v3 clips alongside the six unchanged countdown lines.

The two deliveries stay outside Git. Validate everything before replacing any clip.
See assets/source/lubu/README.md for sources and packaging.
"""
import argparse
import hashlib
import json
import os
import sys
from pathlib import Path

from setup_lubu import MOD, SOUNDS, lp

GAME = Path(os.environ.get("TFM2_GAME_DIR", r"D:\steam\steamapps\common\Teamfight Manager2"))
DEFAULT = GAME / "TeamFightMange2-mod-ragnarok-lubu/mods/ragnarok_lubu/sound/sfx"
V3 = GAME / "outputs/lubu_audio_v3/mp3"
MANIFEST = Path(__file__).resolve().parents[2] / "assets/source/lubu/audio/v3.json"


def collect(base, updated):
    approved = json.loads(MANIFEST.read_text(encoding="utf-8"))["clips"]
    names = {c + ".mp3" for plays in SOUNDS.values() for c, _, _ in plays}
    if len(approved) != 14 or not approved.keys() <= names:
        raise ValueError("v3 manifest does not match Lu Bu's sound events")
    clips = {}
    for name in sorted(names):
        path = (updated if name in approved else base) / name
        data = Path(lp(path)).read_bytes()
        if len(data) < 1000 or not (data.startswith(b"ID3") or data[0] == 0xFF):
            raise ValueError(f"{path}: not an MP3")
        if name in approved and hashlib.sha256(data).hexdigest() != approved[name]["sha256"]:
            raise ValueError(f"{path}: SHA-256 differs from the approved v3 clip")
        clips[name] = data
    return clips


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--from", dest="src", type=Path, help="complete v3 folder or base delivery with --v3")
    ap.add_argument("--v3", type=Path, help="folder with the 14 replacement MP3s")
    args = ap.parse_args()
    try:
        clips = collect(args.src or DEFAULT, args.v3 or args.src or V3)
    except (ValueError, OSError) as exc:
        sys.exit(f"{exc}\nSupply --from <base> --v3 <replacement MP3 folder> or --from <complete v3 folder>.")
    out = Path(lp(os.path.join(MOD, "sound", "sfx")))
    out.mkdir(parents=True, exist_ok=True)
    for name, data in clips.items():
        (out / name).write_bytes(data)
    print(f"{len(clips)} Lu Bu clips (14 v3 replacements) -> {out}")


if __name__ == "__main__":
    main()
