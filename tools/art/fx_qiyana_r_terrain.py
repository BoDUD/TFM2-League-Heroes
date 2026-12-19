#!/usr/bin/env python3
"""Pack Qiyana's LoL-accurate R terrain VFX tags into league/effects/league_qiyana_big.

    python -I tools/art/fx_qiyana_r_terrain.py [--check]

Adds four dedicated terrain-detonation tags (each with both 1x and PPU 2.0 `hd_` twins) from
`assets/source/qiyana/r_terrain_fx/` while leaving every existing tag (`idle`, `r_wave`, `q_*`,
`r_swing`, `r_burst` and their `hd_` twins) pixel-for-pixel intact:
  - r_wall_wave  (5f, 270ms): Stage 1 Ixtali turquoise-gold shockwave racing along the wall perimeter
  - r_wall_boom  (6f, 420ms): Stage 2 towering crystalline jade-gold seismic wall detonation
  - r_river_boom (6f, 410ms): Glacial river freeze-and-shatter ice crown burst
  - r_brush_boom (6f, 410ms): Luminous emerald-gold verdant cyclone & razor-leaf burst
"""
import argparse
import json
import os
import sys

import numpy as np
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT, ".claude", "skills", "tfm2-hero-mod", "scripts"))
import strips as G  # noqa: E402

SRC = os.path.join(ROOT, "assets", "source", "qiyana", "r_terrain_fx")
BIG = os.path.join(ROOT, "league", "effects", "league_qiyana_big")
NEW_TAGS = ("r_wall_wave", "r_wall_boom", "r_river_boom", "r_brush_boom")


def read_sheet(stem):
    """Read an existing #sheet.png + #anim.fanim into {tag: [(rgba_u8, ms), ...]} preserving tag order."""
    atlas = np.asarray(Image.open(G.lp(stem + "#sheet.png")).convert("RGBA"))
    doc = json.load(open(G.lp(stem + "#anim.fanim"), encoding="utf-8-sig"))
    out = {}
    for tag, track in doc["anims"].items():
        frames = []
        for fr in track["frames"]:
            d = fr["data"]
            x, y, w, h = int(round(d["x"])), int(round(d["y"])), int(round(d["w"])), int(round(d["h"]))
            frames.append((atlas[y:y + h, x:x + w].copy(), round(fr["duration"] * 1000.0, 3)))
        out[tag] = frames
    return out


def load_new_tags():
    man = json.load(open(G.lp(os.path.join(SRC, "manifest.json")), encoding="utf-8-sig"))
    lo_tags = {}
    hd_tags = {}
    for tag in NEW_TAGS:
        m = man[tag]
        n = m["frames"]
        w1, h1 = m["size_1x"]
        wh, hh = m["size_hd"]
        durs = m["durations_ms"]
        assert wh == w1 * 2 and hh == h1 * 2, f"{tag}: HD size must be exact 2x 1x size"
        assert len(durs) == n, f"{tag}: duration count mismatch"
        lo_img = np.asarray(Image.open(G.lp(os.path.join(SRC, f"{tag}_1x.png"))).convert("RGBA"))
        hd_img = np.asarray(Image.open(G.lp(os.path.join(SRC, f"{tag}_hd.png"))).convert("RGBA"))
        assert lo_img.shape == (h1, w1 * n, 4), f"{tag}_1x shape {lo_img.shape}"
        assert hd_img.shape == (hh, wh * n, 4), f"{tag}_hd shape {hd_img.shape}"
        lo_frames, hd_frames = [], []
        for i in range(n):
            f1 = lo_img[:, i * w1:(i + 1) * w1].copy()
            fh = hd_img[:, i * wh:(i + 1) * wh].copy()
            assert (f1 == f1[:, ::-1]).all(), f"{tag} 1x F{i} not left-right symmetric"
            assert (fh == fh[:, ::-1]).all(), f"{tag} hd F{i} not left-right symmetric"
            lo_frames.append((f1, durs[i]))
            hd_frames.append((fh, durs[i]))
        lo_tags[tag] = lo_frames
        hd_tags["hd_" + tag] = hd_frames
    return lo_tags, hd_tags


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    a = ap.parse_args()

    cur = read_sheet(BIG)
    lo_tags, hd_tags = load_new_tags()

    if a.check:
        bad = []
        for tbl in (lo_tags, hd_tags):
            for tag, want in tbl.items():
                got = cur.get(tag)
                if got is None or len(got) != len(want):
                    bad.append(f"{tag}: missing or frame count mismatch")
                    continue
                for i, ((ga, gm), (wa, wm)) in enumerate(zip(got, want)):
                    if ga.shape != wa.shape or not (ga == wa).all() or abs(gm - wm) > 0.05:
                        bad.append(f"{tag} F{i}: pixel or timing mismatch")
                        break
        if bad:
            sys.exit("fx_qiyana_r_terrain --check failed:\n  " + "\n  ".join(bad))
        print("league_qiyana_big: all 4 R terrain tags + hd_ twins match stored art")
        return

    # Rebuild sheet cleanly: keep idle + hd_idle + all existing 1x tags + new 1x tags + existing hd_ tags + new hd_ tags
    merged = {}
    for tag, frames in cur.items():
        if not tag.startswith("hd_") and tag not in lo_tags:
            merged[tag] = frames
    for tag, frames in lo_tags.items():
        merged[tag] = frames
    for tag, frames in cur.items():
        if tag.startswith("hd_") and tag not in hd_tags:
            merged[tag] = frames
    for tag, frames in hd_tags.items():
        merged[tag] = frames

    # Ensure idle / hd_idle stay at the front as expected by hd_engine
    ordered = {}
    for k in ("idle", "hd_idle"):
        if k in merged:
            ordered[k] = merged.pop(k)
    ordered.update(merged)

    W, H = G.write_sheet(BIG, ordered, share=True)
    print(f"wrote league_qiyana_big: {W}x{H}, {len(ordered)} tags ({', '.join(NEW_TAGS)} + hd_ twins)")


if __name__ == "__main__":
    main()
