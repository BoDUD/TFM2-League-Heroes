#!/usr/bin/env python3
"""局内真实大小对比图：一个英雄按几档 SIZES 画出来，旁边是参照英雄按他们现在局内的大小，脚底对齐，
每格标出宽、高、身子高和实心面积（游戏像素）。给「模型在局内偏大 / 偏小」挑档用。

    python tools/art/review_scale.py --hero yorick --scales 1.0,0.9,0.85,0.8 \
        --with garen,darius,aatrox,mordekaiser --out DIR [--scale 4] [--body-w 5]

战场上的帧：有高清帧的取 hd_idle 第 0 帧再除以 PPU（tools/art/ppu_hd.py 的 PPU 表），没有的取 1x 的 idle 第 0 帧；
再乘 SIZES（addons/league_main/src/hd.rs）。参照英雄按他们现在的 SIZES。
「身子高」：从脚往上，最上面一行实心宽度够 `--body-w` 游戏像素的那一行到脚底（不算细的武器尖）。
写出 <out>/<hero>_scale_review.png，表格打在终端。
"""
import argparse
import json
import os
import re

import numpy as np
from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
CHAMPS = os.path.join(ROOT, "league", "champions")
BG = (196, 200, 190, 255)


def ppu_table():
    # ppu_hd.py 一导入就要 scipy，这里只读它的 PPU 表（值可以是 77 / 37 这种）
    text = open(os.path.join(HERE, "ppu_hd.py"), encoding="utf-8").read()
    line = next(ln for ln in text.splitlines() if ln.startswith("PPU = {"))
    out = {}
    for name, a, b in re.findall(r'"(\w+)": ([0-9.]+)(?: / ([0-9.]+))?', line):
        out[name] = float(a) / float(b) if b else float(a)
    return out


def sizes_table():
    text = open(os.path.join(ROOT, "addons", "league_main", "src", "hd.rs"), encoding="utf-8").read()
    i = text.index("pub const SIZES")
    j = text.index("];", i)
    return {n: float(v) for n, v in re.findall(r'\("league_(\w+)", ([0-9.]+)\)', text[i:j])}


def frame0(hero, ppu):
    stem = os.path.join(CHAMPS, f"league_{hero}")
    anims = json.load(open(stem + "#anim.fanim", encoding="utf-8-sig"))["anims"]
    tag = "hd_idle" if ppu and "hd_idle" in anims else "idle"
    f = anims[tag]["frames"][0]["data"]
    sheet = Image.open(stem + "#sheet.png").convert("RGBA")
    im = sheet.crop((int(f["x"]), int(f["y"]), int(f["x"] + f["w"]), int(f["y"] + f["h"])))
    return im.crop(im.getbbox()), (ppu if tag == "hd_idle" else 1.0)


def measure(im, ppu, size, body_w):
    """宽、高、身子高（游戏像素）和实心面积（平方游戏像素）。"""
    a = np.array(im)[:, :, 3] > 0
    k = size / ppu
    rows = a.sum(axis=1) * k
    wide = np.nonzero(rows >= body_w)[0]
    body = (a.shape[0] - wide[0]) * k if len(wide) else 0.0
    return im.width * k, im.height * k, body, a.sum() * k * k


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--hero", required=True)
    ap.add_argument("--scales", default="1.0,0.9,0.85,0.8")
    ap.add_argument("--with", dest="others", default="")
    ap.add_argument("--out", required=True)
    ap.add_argument("--scale", type=int, default=4)
    ap.add_argument("--body-w", type=float, default=5.0)
    args = ap.parse_args()
    ppus, sizes = ppu_table(), sizes_table()

    cells = []
    im, ppu = frame0(args.hero, ppus.get(args.hero))
    now = sizes.get(args.hero, 1.0)
    for s in [float(x) for x in args.scales.split(",")]:
        mark = " (now)" if abs(s - now) < 1e-6 else ""
        cells.append((f"{args.hero} {s:.0%}{mark}", im, ppu, s))
    for hero in [h for h in args.others.split(",") if h]:
        im2, ppu2 = frame0(hero, ppus.get(hero))
        s2 = sizes.get(hero, 1.0)
        cells.append((f"{hero} {s2:.0%}", im2, ppu2, s2))

    print(f"{'':28} {'width':>6} {'height':>6} {'body':>6} {'area':>7}   (game px; body = rows at least {args.body_w} wide)")
    drawn = []
    for label, img, p, s in cells:
        w, h, body, area = measure(img, p, s, args.body_w)
        print(f"{label:28} {w:6.1f} {h:6.1f} {body:6.1f} {area:7.0f}")
        k = args.scale * s / p
        drawn.append((label, img.resize((max(1, round(img.width * k)), max(1, round(img.height * k))), Image.NEAREST),
                      f"{w:.0f}x{h:.0f} body {body:.0f}", f"area {area:.0f}"))

    pad, text_h = 10 * args.scale // 4 + 6, 46
    width = sum(d[1].width for d in drawn) + pad * (len(drawn) + 1)
    tallest = max(d[1].height for d in drawn)
    sheet = Image.new("RGBA", (width, tallest + text_h + pad * 2), BG)
    dr = ImageDraw.Draw(sheet)
    x, ground = pad, pad + tallest
    for label, img, l2, l3 in drawn:
        sheet.alpha_composite(img, (x, ground - img.height))
        for i, line in enumerate((label, l2, l3)):
            dr.text((x, ground + 4 + i * 14), line, fill=(20, 20, 20, 255))
        x += img.width + pad
    # 盖伦的头顶画一条线：大家拿他比
    os.makedirs(args.out, exist_ok=True)
    out = os.path.join(args.out, f"{args.hero}_scale_review.png")
    sheet.save(out)
    print("wrote", out)


if __name__ == "__main__":
    main()
