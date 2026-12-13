"""大小龙面板（league_dragons 左上角的 HUD）换成英雄联盟自己的小龙图标（用户 2026-12-13：「小龙最好是那种精致的图标
而不是这种直接显示小龙 参考英雄联盟对应的小龙的UI图标」）。

图是 Riot 的：只从这台机器装的英雄联盟里取、写到本机，不进仓库、不上创意工坊。仓库里同名的那张（league_dragons 的
effects/league_dragons_hud_lol#sheet.png，0.6.7 起随包发）是照这个排法重画的一套，原稿在 assets/source/dragons_hud/，不是
Riot 的图；这个工具不往那里写（会盖掉它，main() 拦着）。游戏里 league_dragons 的 effects/ 下有这张图就画它，画不出来才画
小头像（effects/league_dragons_hud#sheet.png）。

取的图：
- 记分板的元素菱形：UI.wad.client 的 assets/ux/srx/dragonuiprototype.tex（彩色、灰色两套；海克斯科技的在图的下半边）；
- 小地图上的徽记：assets/ux/minimap/icons/dragon_<元素>.tex、baron.tex。

    python -I tools/lol/dragons_lol_skin.py OUT_DIR [--league "D:/Riot Games/League of Legends"] [--preview PNG]

写 OUT_DIR/league_dragons_hud_lol#sheet.png。排法和 addons/league_dragons/src/hud.rs 的 LOL_* 一样：每种大小
（hud_atlas::SCALES）一行，一行 29 格，每格 CELL 见方，东西放在格子正中：

    0-7   徽记（KEYS 的次序）          8-15  暗的徽记（还没刷出来的下一条）
    16-21 彩色菱形（拿下的龙）         22    空菱形（还没拿的槽）
    23-28 发光的菱形（龙魂）
"""
import argparse
import os
import sys

import numpy as np
from PIL import Image, ImageFilter

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from riot import Wad  # noqa: E402
import pose_ref  # noqa: E402

FILE = "league_dragons_hud_lol#sheet.png"
# 和 hud_atlas::KEYS 一样的次序
KEYS = ["infernal", "mountain", "ocean", "cloud", "hextech", "chemtech", "elder", "baron"]
DRAKES = KEYS[:6]
# 每种大小一格多大、徽记多大、菱形多大（1080 高的界面用第二种）；都是偶数，放在格子正中是整像素
CELL = [32, 42, 52, 64, 84]
EMBLEM = [18, 24, 30, 36, 48]
DIAMOND = [24, 32, 40, 48, 64]
CELLS = 29
# 面板的深青黑（游戏界面 ui/ingame/stack_bg 的底色）
INK = np.array([0x06, 0x14, 0x1b], np.float64)

ATLAS = "assets/ux/srx/dragonuiprototype.tex"
# 图上每种元素的（彩色, 灰色）菱形：x, y, 宽, 高（2026-12 的客户端量的，对不上就停）
DIAMONDS = {
    "cloud": ((4, 114, 68, 68), (4, 189, 68, 68)),
    "mountain": ((79, 114, 68, 68), (79, 189, 68, 68)),
    "infernal": ((154, 114, 68, 68), (154, 189, 68, 68)),
    "ocean": ((229, 114, 68, 68), (229, 189, 68, 68)),
    "chemtech": ((381, 114, 68, 68), (381, 189, 68, 68)),
    "hextech": ((13, 318, 69, 68), (12, 393, 69, 69)),
}
EMBLEMS = {k: f"assets/ux/minimap/icons/dragon_{k}.tex" for k in KEYS[:7]}
EMBLEMS["baron"] = "assets/ux/minimap/icons/baron.tex"


def wads(league):
    final = os.path.join(league, "Game", "DATA", "FINAL")
    names = ["UI.wad.client", os.path.join("Maps", "Shipping", "Map11.wad.client"),
             os.path.join("Maps", "Shipping", "Common.wad.client")]
    out = [Wad(os.path.join(final, n)) for n in names if os.path.isfile(os.path.join(final, n))]
    if not out:
        raise SystemExit(f"{final} 下没有英雄联盟的 wad：用 --league 指到英雄联盟装的地方")
    return out


def read(ws, path):
    for w in ws:
        if w.has(path):
            return pose_ref.read_tex(w.read_path(path)).convert("RGBA")
    raise SystemExit(f"英雄联盟里找不到 {path}（客户端更新换了名字？）")


def bbox(im, cut=8):
    return im.getchannel("A").point(lambda v: 255 if v > cut else 0).getbbox()


def fit(im, side):
    """裁到不透明的部分、补成正方形（居中），先乘透明度再缩到 side 见方（边上不发黑）。"""
    im = im.crop(bbox(im))
    n = max(im.size)
    sq = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    sq.paste(im, ((n - im.width) // 2, (n - im.height) // 2))
    return sq.convert("RGBa").resize((side, side), Image.LANCZOS).convert("RGBA")


def crop_checked(atlas, rect, what):
    x, y, w, h = rect
    piece = atlas.crop((x - 2, y - 2, x + w + 2, y + h + 2))
    b = bbox(piece)
    if b is None or abs((b[2] - b[0]) - w) > 2 or abs((b[3] - b[1]) - h) > 2:
        raise SystemExit(f"{ATLAS} 里 {what} 不在 {rect}（客户端更新挪了图？）：找到 {b}")
    return piece.crop(b)


def dim(im):
    """暗的那份：去色、压暗，往面板的深青黑靠（下一条还没刷出来）。"""
    a = np.array(im, np.float64)
    lum = a[..., :3] @ np.array([0.299, 0.587, 0.114])
    grey = lum[..., None] * 0.62
    a[..., :3] = grey * 0.7 + INK * 0.3
    return Image.fromarray(np.clip(a, 0, 255).round().astype(np.uint8), "RGBA")


def no_glyph(grey):
    """灰菱形去掉中间的纹样：里面是一圈从边往里变淡的暗色（按到中心的菱形距离），纹样那块照同一距离的颜色补上。"""
    a = np.array(grey, np.float64)
    h, w = a.shape[:2]
    yy, xx = np.mgrid[0:h, 0:w]
    d = np.abs(xx - (w - 1) / 2) / (w / 2) + np.abs(yy - (h - 1) / 2) / (h / 2)
    inner = d < 0.9
    plain = inner & (a[..., :3].max(-1) < 95)
    bins = np.minimum((d * 40).astype(int), 39)
    model = np.zeros((40, 4))
    last = None
    for b in range(39, -1, -1):
        sel = plain & (bins == b)
        if sel.sum() >= 3:
            last = np.median(a[sel], axis=0)
        if last is not None:
            model[b] = last
    a[inner] = model[bins[inner]]
    # 外框提亮一点：空槽在深底上看得出是个格子
    edge = ~inner
    a[edge, :3] *= 1.3
    return Image.fromarray(np.clip(a, 0, 255).round().astype(np.uint8), "RGBA")


def tint_of(diamond):
    """菱形自己的元素色：下面那道亮边（最下面四分之一里不透明、最亮的那些）。"""
    a = np.array(diamond, np.float64)
    h = a.shape[0]
    low = a[int(h * 0.75):].reshape(-1, 4)
    low = low[low[:, 3] > 220]
    bright = low[low[:, :3].max(-1) >= np.percentile(low[:, :3].max(-1), 60)]
    return tuple(int(v) for v in np.median(bright[:, :3], axis=0))


def glowing(d_img, colour, cell, k):
    """龙魂：菱形外面一圈元素色的光。菱形里面是半透明的，先垫一块不透明的深青黑，光只在外面，纹样不被冲淡。"""
    canvas = Image.new("RGBA", (cell, cell), (0, 0, 0, 0))
    o = (cell - d_img.width) // 2
    canvas.alpha_composite(d_img, (o, o))
    # 按菱形的形状算里面（海克斯科技的里面有一圈几乎全透明，按透明度找会漏）
    yy, xx = np.mgrid[0:cell, 0:cell]
    c = (cell - 1) / 2
    inside = Image.fromarray(((np.abs(xx - c) + np.abs(yy - c)) <= d_img.width / 2 - 0.5).astype(np.uint8) * 255, "L")
    r = max(1.0, 2.2 * k)
    halo = inside.filter(ImageFilter.MaxFilter(3)).filter(ImageFilter.GaussianBlur(r))
    halo = halo.point(lambda v: min(255, int(v * 1.3)))
    out = Image.new("RGBA", (cell, cell), colour + (0,))
    out.putalpha(halo)
    back = Image.new("RGBA", (cell, cell), tuple(int(v) for v in INK) + (0,))
    back.putalpha(inside)
    out.alpha_composite(back)
    out.alpha_composite(canvas)
    return out


def build(league):
    ws = wads(league)
    atlas = read(ws, ATLAS)
    if atlas.size != (512, 512):
        raise SystemExit(f"{ATLAS} 是 {atlas.size}，不是 512x512（客户端更新换了图？）")
    big = {k: (crop_checked(atlas, DIAMONDS[k][0], f"{k} 彩色"), crop_checked(atlas, DIAMONDS[k][1], f"{k} 灰色"))
           for k in DRAKES}
    emblems = {k: read(ws, p) for k, p in EMBLEMS.items()}
    empty_src = no_glyph(big["infernal"][1])
    sheet = Image.new("RGBA", (CELLS * CELL[-1], sum(CELL)), (0, 0, 0, 0))
    scales = [0.75, 1.0, 1.25, 1.5, 2.0]
    y = 0
    for size, cell in enumerate(CELL):
        k = scales[size]

        def put(j, im):
            ox = j * cell + (cell - im.width) // 2
            oy = y + (cell - im.height) // 2
            sheet.alpha_composite(im, (ox, oy))

        for i, key in enumerate(KEYS):
            e = fit(emblems[key], EMBLEM[size])
            put(i, e)
            put(8 + i, dim(e))
        for i, key in enumerate(DRAKES):
            d = fit(big[key][0], DIAMOND[size])
            put(16 + i, d)
            put(23 + i, glowing(d, tint_of(big[key][0]), cell, k))
        put(22, fit(empty_src, DIAMOND[size]))
        y += cell
    return sheet


def preview(sheet, path):
    """1080 那一行（第二种大小）放大 4 倍，深青黑的底。"""
    y = CELL[0]
    row = sheet.crop((0, y, CELLS * CELL[1], y + CELL[1]))
    bg = Image.new("RGBA", row.size, tuple(int(v) for v in INK) + (255,))
    bg.alpha_composite(row)
    bg.resize((row.width * 4, row.height * 4), Image.NEAREST).convert("RGB").save(path)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--league", default="D:/Riot Games/League of Legends")
    ap.add_argument("--preview")
    a = ap.parse_args()
    repo_fx = os.path.join(HERE, "..", "..", "addons", "league_dragons", "effects")
    if os.path.normcase(os.path.realpath(a.out)) == os.path.normcase(os.path.realpath(repo_fx)):
        sys.exit("dragons_lol_skin: not into the repo's addons/league_dragons/effects - the sheet there is the redrawn set "
                 "(assets/source/dragons_hud/) that ships since 0.6.7; Riot's stays on this machine")
    sheet = build(a.league)
    os.makedirs(a.out, exist_ok=True)
    p = os.path.join(a.out, FILE)
    sheet.save(p)
    print(p, sheet.size)
    if a.preview:
        preview(sheet, a.preview)


if __name__ == "__main__":
    main()
