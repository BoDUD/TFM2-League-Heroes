#!/usr/bin/env python3
"""铁男大招领域的漩涡（league_mordekaiser_big 的 r_realm / r_realm_loop，1x 和 hd_ 一共四个标签）按 WIDTH 从 Codex 原图
重新取样。

用户 2026-12-09 看单挑预览时说：「特效的圈太小了吧？你不得调整一下吗」。原来的漩涡 46 游戏像素宽，0.2.0 的单挑把两人的样子
画在漩涡左右（附加包 league_mordekaiser 的 GAP），漩涡只垫在两人中间脚下一小块。现在做成 WIDTH 宽，两人都站在圈里。

做法和 import_mordekaiser.py 一样：同一张原图（codex_fx/mordekaiser_fx_sheet10.png）、同样的切法、取色、左右对称，只是尺寸换了：
  * 1x 帧：原图按 WIDTH 缩（每个游戏像素取它底下原图最多的颜色，贴到提示词的色阶上）；
  * hd_ 帧：同一张原图按 PPU x WIDTH 缩（每个游戏像素 2 x 2 个点），和别的高清特效一样清楚，不是 1x 放大出来的；
  * 圈中间那一行放在脚底（SOLES：中心往下 11 个游戏像素），帧以落点为中心。
别的标签一个像素不动，整张图按原来的标签顺序重新排一遍（strips.write_sheet）。大地图版（league_bigmap）里有这张图的副本：
改完要用 D:/TFM2-Workshop/rift_skill/fx_big.py 重做那份，再重建大地图 mod（漩涡不是技能范围，那边不放大，只换成新的）。

这两个标签的高清帧原来是 fx_handmade.py 照 46 宽的 1x 手画的（11-14 第 2 批圆环），2026-12-09 用 --drop 从手画存档里拿掉了：
现在由这里从原图取样，fx_handmade.py --check 不再管它们。CI 只装了 pillow 和 numpy（导入要 scipy），这里的 --check 不在 CI
里：改了铁男的特效、重跑 import_mordekaiser.py 或 densify_fx.py 以后，在本地跑一遍。

    python tools/art/morde_realm_ring.py [--width N] [--out STEM]   # 写 league/effects/league_mordekaiser_big（或 STEM）
    python tools/art/morde_realm_ring.py --check                    # 图集里这四个标签和这样做出来的一样（不写）
"""
import argparse
import io
import json
import os
import subprocess
import sys

import numpy as np
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
import import_mordekaiser as IM  # noqa: E402

G, J = IM.G, IM.J
WIDTH = 112                      # 圈的宽度（游戏像素）：两人站在中心左右各 GAP，身子都在圈里
PPU = 2                          # league_mordekaiser_big 的高清倍数（addons/league_main/src/fx_ppu.rs）
STEM = os.path.join(ROOT, "league", "effects", "league_mordekaiser_big")
TAGS = ("r_realm", "r_realm_loop")


def source():
    """Codex 的第 10 张原图；稀疏检出的工作区里没有这个文件时从 git 里读（规则不动）。"""
    path = os.path.join(IM.SRC, IM.SHEETS[10])
    if os.path.exists(path):
        return IM.load(10)
    rel = os.path.relpath(path, ROOT).replace(os.sep, "/")
    raw = subprocess.run(["git", "-C", ROOT, "show", f"HEAD:{rel}"], capture_output=True, check=True).stdout
    return np.asarray(Image.open(io.BytesIO(raw)).convert("RGBA")).astype(np.int16)


SHEET10 = []


def cells(width):
    """漩涡 8 帧，width 宽，左右对称，同一个格子（import_mordekaiser.build_cells 的那一套）。"""
    if not SHEET10:
        SHEET10.append(source())
    IM.SIZE["r_realm"] = ("w", width)
    frames, s, _ = IM.frames_of("r_realm", {10: SHEET10[0]})
    cs = IM.common_cell(frames, "lr", None, s, None, bottom=True)
    cs, _ = IM.trim_rows(cs)
    IM.check("r_realm", cs, "lr")
    return cs


def fit(a, w, h):
    """透明边补齐到 w x h（两边一样多，补不匀的那一格放右边 / 下边）。"""
    out = np.zeros((h, w, 4), np.uint8)
    y, x = (h - a.shape[0]) // 2, (w - a.shape[1]) // 2
    out[y:y + a.shape[0], x:x + a.shape[1]] = a
    return out


def ring_tags(width=WIDTH):
    """{标签: [(帧, 毫秒)]}：1x 两个、hd_ 两个；hd 帧正好是 1x 的 PPU 倍大（引擎按 PPU 缩回来，中心对得上）。"""
    out = {}
    for prefix, k in (("", 1), ("hd_", PPU)):
        cs = cells(width * k)
        anc = IM.ring_anchor(cs)
        spots = [(IM.SOLES[0] * k, IM.SOLES[1] * k)]
        placed = [J.place(c, anc, spots) for c in cs]
        for name in TAGS:
            _, frames, _ = IM.FX[name]
            out[prefix + name] = [(placed[i], ms) for i, ms in frames]
    # 帧的大小按内容来，1x 和 hd 各自取样，hd 的边上可能多出一两个点：都补成同一个大小，hd 正好是 1x 的 PPU 倍
    # （1x 补的格数保持奇偶，中心还在落点上）
    w1 = max(f.shape[1] for f, _ in out["r_realm"])
    h1 = max(f.shape[0] for f, _ in out["r_realm"])
    w2 = max(f.shape[1] for f, _ in out["hd_r_realm"])
    h2 = max(f.shape[0] for f, _ in out["hd_r_realm"])
    W, H = max(w1, -(-w2 // PPU)), max(h1, -(-h2 // PPU))
    W += (W - w1) % 2
    H += (H - h1) % 2
    for name in TAGS:
        out[name] = [(fit(f, W, H), ms) for f, ms in out[name]]
        out["hd_" + name] = [(fit(f, PPU * W, PPU * H), ms) for f, ms in out["hd_" + name]]
    return out


def read_sheet(stem):
    """图集里每个标签的帧：{标签: [(帧, 毫秒)]}，按 fanim 里的顺序。"""
    anims = json.load(open(stem + "#anim.fanim", encoding="utf-8-sig"))["anims"]
    sheet = np.asarray(Image.open(stem + "#sheet.png").convert("RGBA"))
    out = {}
    for tag, an in anims.items():
        fr = []
        for f in an["frames"]:
            d = f["data"]
            x, y, w, h = (int(round(d[q])) for q in "xywh")
            fr.append((sheet[y:y + h, x:x + w].copy(), round(f["duration"] * 1000, 3)))
        out[tag] = fr
    return out


def same(a, b):
    return len(a) == len(b) and all(x.shape == y.shape and (x == y).all() and abs(m - n) < 1e-6
                                    for (x, m), (y, n) in zip(a, b))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--width", type=int, default=WIDTH)
    ap.add_argument("--out", help="写到这里（STEM#sheet.png + STEM#anim.fanim），不写仓库里的图集")
    ap.add_argument("--check", action="store_true")
    a = ap.parse_args()
    now = read_sheet(STEM)
    new = ring_tags(a.width)
    if a.check:
        bad = [t for t in new if t not in now or not same(now[t], new[t])]
        if bad:
            sys.exit("league_mordekaiser_big 的漩涡和 morde_realm_ring.py 做出来的不一样：" + ", ".join(bad)
                     + "（python tools/art/morde_realm_ring.py 重写）")
        print(f"ok: {', '.join(new)} = morde_realm_ring.py（{a.width} 宽）")
        return
    tags = {t: (new[t] if t in new else fr) for t, fr in now.items()}
    for t in new:
        tags.setdefault(t, new[t])
    stem = a.out or STEM
    w, h = G.write_sheet(stem, tags, share=True)
    back = read_sheet(stem)
    moved = [t for t in tags if not same(back[t], tags[t])]
    if moved:
        sys.exit("重排以后这些标签变了：" + ", ".join(moved))
    f1, fh = new["r_realm_loop"][0][0], new["hd_r_realm_loop"][0][0]
    print(f"{stem}#sheet.png {w}x{h}: r_realm_loop {f1.shape[1]}x{f1.shape[0]}, hd {fh.shape[1]}x{fh.shape[0]}; "
          f"别的 {len(tags) - len(new)} 个标签一个像素没动")


if __name__ == "__main__":
    main()
