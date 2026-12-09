#!/usr/bin/env python3
"""莫德凯撒领域里他自己的傀儡：他图集里的待机、普攻、技能左右翻过来（朝左），单独一张特效图。

    python tools/art/morde_realm_self.py           # 写 league/effects/league_mordekaiser_realm_self#sheet.png / #anim.fanim
    python tools/art/morde_realm_self.py --check   # 和他现在的图集对不上就 exit 1（他的图集重画以后要重跑）

用户 2026-12-09：「看得见的单挑……在漩涡那里把两人的样子画出来互相出手」。领域里两人都被放逐（别人碰不到、也看不见），
附加包在漩涡两边播他们的样子：对手站左边朝右，播他自己图集里的动作（引擎按他的大小在点上画，league_main hd.rs
puppet_sheets）；莫德凯撒站右边朝左，特效不会跟着单位翻面，所以要一份翻过来的。不往他自己的图集里加动作：那张图集
会整个重画（ppu_restyle / ppu_hd / hero_reels），加进去的动作会被换成放大的 1x。

每组动作 1x 和 hd_ 两份：hd_ 是他图集里的高清帧翻过来，1x 是他的 1x 帧翻过来。这张特效图按 PPU 2.0 / 1.10（他的 PPU
和局内 110%，hd.rs EFFECTS）画，引擎要 hd_idle 正好是 idle 的 PPU 倍宽（hd_engine lookup.rs），而他的高清帧是 1x 的 2 倍
以上宽：每一帧的 1x 画布补宽、补高到高清帧放得下，高清画布 = 1x 画布 × PPU（取整），两份都以画布中心为准（中心就是
他站的点）。
"""
import argparse
import json
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
import ppu_hd as P  # noqa: E402

HERO = "mordekaiser"
OUT = os.path.join(ROOT, "league", "effects", "league_mordekaiser_realm_self")
# 他的 PPU 和局内大小（hd.rs HEROES / SIZES）：特效图按 PPU / 大小 画
SIZE = 1.10
# 傀儡要的动作：特效图里的名字 <- 他图集里的动作
TAGS = {"idle": "idle_base", "attack": "attack", "skill": "skill"}


def centred(a, w, h):
    """a 放在 w x h 的透明画布正中（多出来的单数那一格放右边、下边）。"""
    out = np.zeros((h, w, 4), np.uint8)
    y, x = (h - a.shape[0]) // 2, (w - a.shape[1]) // 2
    out[y:y + a.shape[0], x:x + a.shape[1]] = a
    return out


def build():
    sheet = P.read_sheet(P.stem_of(HERO))
    k = P.PPU[HERO] / SIZE
    tags = {}
    for name, src in TAGS.items():
        ones, dense = sheet[src], sheet["hd_" + src]
        if len(ones) != len(dense):
            sys.exit(f"{src}: {len(ones)} 1x frames, {len(dense)} dense")
        lo, hi = [], []
        for (a, ms), (b, _) in zip(ones, dense):
            # 1x 画布：自己的大小，和高清帧缩回来要的大小，取大的；宽高都取偶数差，中心不偏
            w1 = max(a.shape[1], int(np.ceil(b.shape[1] / k)))
            h1 = max(a.shape[0], int(np.ceil(b.shape[0] / k)))
            w1 += (w1 - a.shape[1]) % 2
            h1 += (h1 - a.shape[0]) % 2
            wd, hd = round(w1 * k), round(h1 * k)
            if wd < b.shape[1] or hd < b.shape[0]:
                wd, hd = max(wd, b.shape[1]), max(hd, b.shape[0])
            lo.append((centred(a[:, ::-1], w1, h1), ms))
            hi.append((centred(b[:, ::-1], wd, hd), ms))
        tags[name] = lo
        tags["hd_" + name] = hi
    return tags, k


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    a = ap.parse_args()
    tags, k = build()
    idle, hd_idle = tags["idle"][0][0], tags["hd_idle"][0][0]
    if abs(hd_idle.shape[1] - idle.shape[1] * k) > 0.5:
        sys.exit(f"hd_idle {hd_idle.shape[1]} wide, idle {idle.shape[1]} x {k:.4f} = {idle.shape[1] * k:.2f}")
    if a.check:
        have = P.read_sheet(OUT)
        bad = [t for t in tags if t not in have or len(have[t]) != len(tags[t])
               or any(not np.array_equal(x, y) for (x, _), (y, _) in zip(have[t], tags[t]))]
        if bad:
            print(f"{os.path.basename(OUT)}: not what this writes from his sheet now: {', '.join(bad)} - run it again")
            sys.exit(1)
        print(f"{os.path.basename(OUT)}: up to date ({len(tags)} tags)")
        return
    w, h = P.G.write_sheet(OUT, tags)
    print(f"{os.path.basename(OUT)}#sheet.png {w}x{h}: {', '.join(f'{t} {len(v)}' for t, v in tags.items())}; PPU {k:.4f}")


if __name__ == "__main__":
    main()
