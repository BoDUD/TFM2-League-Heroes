"""Validate the complete Ragnarok delivery before importing it. See ragnarok_audio/README.md."""

import argparse
import csv
import hashlib
import json
import os
import re
import sys
import tempfile
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
OUT = HERE.parents[1] / "ragnarok/sound/sfx"
GAME = Path(os.environ.get("TFM2_GAME_DIR", r"D:\steam\steamapps\common\Teamfight Manager2"))
DEFAULT = GAME / "outputs/ragnarok_audio_rework/Ragnarok-24-MP3.zip"
SPARES = {"ragnarok_jack_sfx_glint", "ragnarok_zerofuku_sfx_ground", "ragnarok_zerofuku_sfx_ground_hit"}


def manifest():
    clips = {}
    with (HERE / "ragnarok_audio/clips.tsv").open(encoding="utf8", newline="") as f:
        for row in csv.DictReader(f, delimiter="\t"):
            name = row["clip"]
            if name in clips or not re.fullmatch(r"ragnarok_[a-z0-9]+_(vo|sfx)_[a-z0-9_]+", name):
                raise ValueError(f"Invalid or duplicate clip: {name}")
            if int(row["frames"]) <= 0 or not re.fullmatch("[0-9a-f]{64}", row["sha256"]):
                raise ValueError(f"Invalid timing or hash: {name}")
            clips[name] = row["sha256"]
    bound = set()
    for path in OUT.glob("*.sound_info"):
        event = json.loads(path.read_text(encoding="utf-8-sig"))
        for play in event["plays"]:
            name = play["clip"]
            if name not in clips:
                raise ValueError(f"{path.name}: missing clip {name}")
            bound.add(name)
    if clips.keys() - bound != SPARES:
        raise ValueError(f"Unexpected change in unused clips: {sorted((clips.keys() - bound) ^ SPARES)}")
    print(f"{len(bound)} bound clips, {len(SPARES)} spare clips")
    return clips


def collect(src, clips):
    def checked(read):
        result = {}
        for stem, expected in clips.items():
            name = stem + ".mp3"
            data = read(name)
            if hashlib.sha256(data).hexdigest() != expected:
                raise ValueError(f"{name}: SHA-256 differs from approved audio")
            result[name] = data
        return result

    if src.is_dir():
        return checked(lambda name: (src / name).read_bytes())
    with zipfile.ZipFile(src) as z:
        if len(set(z.namelist())) != len(z.namelist()):
            raise ValueError("Duplicate ZIP member")
        return checked(lambda name: z.read("ragnarok/sound/bgm/" + name))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--from", dest="source", type=Path, default=DEFAULT, help="delivery ZIP or flat MP3 directory"
    )
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument(
        "--check", action="store_true", help="check manifest and event bindings only, no audio needed"
    )
    modes.add_argument("--verify-only", action="store_true", help="also check the delivery, skip import")
    args = parser.parse_args()
    try:
        clips = manifest()
        if args.check:
            return
        files = collect(args.source, clips)
        print(f"Verified {len(files)} MP3s in {args.source}")
        if args.verify_only:
            return
        with tempfile.TemporaryDirectory(dir=OUT) as tmp:
            for name, data in files.items():
                (Path(tmp) / name).write_bytes(data)
            for name in files:
                (Path(tmp) / name).replace(OUT / name)
        print(f"Imported into {OUT}")
    except (ValueError, KeyError, OSError, zipfile.BadZipFile) as exc:
        sys.exit(str(exc))


if __name__ == "__main__":
    main()
