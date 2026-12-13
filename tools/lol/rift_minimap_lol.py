"""league_rift 的小地图用英雄联盟自己的建筑图标（用户 2026-12-13：「小地图也可以更新一下 参考一下工坊最热门的小地图的美术
还原出来一个小版本的召唤师峡谷地图 还可以加上高地塔和水晶 还有塔皮镀层」，看过效果图后「按照你推荐的来」）。

图是 Riot 的：只从这台机器装的英雄联盟里取、写进游戏里装好的 league_rift，不进仓库、不上创意工坊。游戏里 league_rift 的
aseprite_resources/ingame/ 下有这两张（src/minimap.rs 的 LOL_BG、LOL_SHEET）就画它们，没有就画仓库里自己画的
（paint_rift.py 的 minimap_5v5_bg.png、mm_own#sheet.png）：

- 5v5/lol_map.png：小地图底图，和仓库里那张同一个画法，只是底图上的高地塔、召唤水晶用英雄联盟的图标；
- mm_lol#sheet.png：塔、基地水晶的图标图，排法和 mm_own#sheet.png 一样（带镀层格子的塔也在上面）。

取的图：英雄联盟小地图上的建筑图标 assets/ux/minimap/icons/tower.tex、inhibitor.tex、nexus.tex（灰白的，游戏里按队伍
上色）：裁掉空白、缩到一比一的大小（塔 12 x 18、基地水晶 18 x 18、召唤水晶 14 x 14），按亮度上蓝 / 红两种颜色，暗的
地方是黑描边。

    python -I tools/lol/rift_minimap_lol.py "<游戏目录>/mods/league_rift/aseprite_resources/ingame" [--league "D:/Riot Games/League of Legends"] [--preview PNG]

OUT_DIR 是装好的 league_rift 的 aseprite_resources/ingame。不往仓库的 addons/league_rift 里写（main() 拦着）：assemble.py 打包时
把那里的 aseprite_resources/ 整个拷走，Riot 的图会跟着进包。
"""
import argparse
import os
import sys

import numpy as np
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
RIFT = os.path.join(ROOT, "addons", "league_rift")
sys.path.insert(0, HERE)
sys.path.insert(0, RIFT)
from dragons_lol_skin import read, wads  # noqa: E402
import paint_rift  # noqa: E402

BG_FILE = os.path.join("5v5", "lol_map.png")
SHEET_FILE = "mm_lol#sheet.png"
TEX = {"tower": "assets/ux/minimap/icons/tower.tex", "inhib": "assets/ux/minimap/icons/inhibitor.tex",
       "nexus": "assets/ux/minimap/icons/nexus.tex"}
SIZE = {"tower": (12, 18), "inhib": (14, 14), "nexus": (18, 18)}
# 蓝 / 红：暗端、亮端
TINT = [((18, 52, 110), (120, 190, 255)), ((110, 20, 24), (255, 120, 112))]
OUTLINE = (12, 14, 18)


def tinted(src, size, team):
    """灰白的图标：裁掉空白，先乘透明度再缩（边上不发黑），按亮度上队伍色，暗处是黑描边。"""
    src = src.convert("RGBA")
    src = src.crop(src.getbbox())
    small = src.convert("RGBa").resize(size, Image.LANCZOS).convert("RGBA")
    a = np.asarray(small).astype(np.float32)
    v = a[..., :3].mean(axis=2) / 255.0
    lo, hi = (np.array(c, np.float32) for c in TINT[team])
    k = np.clip((v - 0.25) / 0.7, 0, 1)[..., None]
    rgb = lo + (hi - lo) * k
    rgb[v < 0.2] = OUTLINE
    return Image.fromarray(np.dstack([rgb, a[..., 3]]).clip(0, 255).astype(np.uint8), "RGBA")


def lol_icons(league):
    ws = wads(league)
    return {k: [tinted(read(ws, TEX[k]), SIZE[k], t) for t in (0, 1)] for k in TEX}


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("out")
    ap.add_argument("--league", default="D:/Riot Games/League of Legends")
    ap.add_argument("--preview", help="the minimap with the icons on it, 3x")
    a = ap.parse_args()
    out, repo = (os.path.normcase(os.path.realpath(d)) for d in (a.out, RIFT))
    if out == repo or out.startswith(repo + os.sep):
        sys.exit("rift_minimap_lol: not into the repo's addons/league_rift - assemble.py ships everything under it; "
                 "write into the installed mod (<game>/mods/league_rift/aseprite_resources/ingame)")
    icons = lol_icons(a.league)
    bg = paint_rift.paint_minimap(icons)
    sheet = paint_rift.icon_sheet(icons)
    os.makedirs(os.path.join(a.out, "5v5"), exist_ok=True)
    for name, arr in ((BG_FILE, bg), (SHEET_FILE, np.asarray(sheet))):
        p = os.path.join(a.out, name)
        Image.fromarray(np.ascontiguousarray(arr), "RGBA").save(p, optimize=True)
        print(p, arr.shape[1], "x", arr.shape[0])
    if a.preview:
        im = Image.fromarray(bg, "RGBA")
        im.resize((im.width * 3, im.height * 3), Image.NEAREST).convert("RGB").save(a.preview)


if __name__ == "__main__":
    main()
