"""大小龙面板（league_dragons 的左上角 HUD）上的小头像（0.6.6，用户 2026-12-13：「元素龙更新一下UI图标吧 现在左上角显示太诡异了」
「这美术也太丑了吧」——先画的扁平图标不要，用战场上那几条龙自己的像素图缩成小头像）。

从 addons/league_dragons/effects/ 里六种元素亚龙、远古巨龙的待机第一帧（正面）和纳什男爵待机第一帧的头，缩成几种大小
（界面 1080 高时一格 30x26，别的高度挑最近的一种），每种还有一份「暗的」（往面板的深青黑混一半，画下一条还没刷出来的龙）。

缩法全是整数：按面积加权（先乘透明度）求每个小格的颜色，再换成原图里最近的颜色，透明度过半算不透明——换机器、换库的版本
结果都一样，CI 能逐像素核对。

写 addons/league_dragons/effects/league_dragons_hud#sheet.png 和 addons/league_dragons/src/hud_atlas.rs（每个头像在图上的位置）。

    python tools/art/dragons_hud_icons.py            # 写这两个文件
    python tools/art/dragons_hud_icons.py --check    # 只核对（CI）
    python tools/art/dragons_hud_icons.py --preview out.png   # 另写一张放大的预览
"""
import argparse
import json
import os
import sys

import numpy as np
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
ADDON = os.path.join(ROOT, "addons", "league_dragons")
EFFECTS = os.path.join(ADDON, "effects")
SHEET_FILE = "league_dragons_hud#sheet.png"
SHEET = os.path.join(EFFECTS, SHEET_FILE)
ATLAS_RS = os.path.join(ADDON, "src", "hud_atlas.rs")

# 次序和 rules::Element 的编号一致（炼狱 1 … 炼金科技 6、远古 7），男爵最后
KEYS = ["infernal", "mountain", "ocean", "cloud", "hextech", "chemtech", "elder", "baron"]
# 1080 高时一格多大；别的大小按这几种倍数
BOX = (30, 26)
SCALES = [(3, 4), (1, 1), (5, 4), (3, 2), (2, 1)]
# 男爵待机第一帧里头的那一块（帧 98x148：三头+金角到下巴）
BARON_HEAD = (8, 2, 90, 68)
# 面板的深青黑（游戏界面 ui/ingame/stack_bg 的底色），暗的那一份往它混一半
INK = (0x06, 0x14, 0x1b)
GAP = 2


def idle_frame(name):
    fan = json.load(open(os.path.join(EFFECTS, f"{name}#anim.fanim"), encoding="utf-8"))
    f = fan["anims"]["idle"]["frames"][0]["data"]
    im = Image.open(os.path.join(EFFECTS, f"{name}#sheet.png")).convert("RGBA")
    return im.crop((int(f["x"]), int(f["y"]), int(f["x"] + f["w"]), int(f["y"] + f["h"])))


def source(key):
    if key == "baron":
        fr = idle_frame("league_baron").crop(BARON_HEAD)
    else:
        fr = idle_frame(f"league_drake_{key}")
    return fr.crop(fr.getbbox())


def weights(n_src, n_dst):
    """[目标格, 原像素] 的重叠长度（整数：原图放大 n_dst 倍、目标放大 n_src 倍后比）。"""
    w = np.zeros((n_dst, n_src), np.int64)
    for j in range(n_dst):
        lo, hi = j * n_src, (j + 1) * n_src
        for i in range(n_src):
            a, b = max(lo, i * n_dst), min(hi, (i + 1) * n_dst)
            if b > a:
                w[j, i] = b - a
    return w


def shrink(img, size):
    """按面积缩到 size，颜色换回原图里最近的，透明度过半为不透明（全是整数）。"""
    a = np.array(img, np.int64)
    h, w = a.shape[:2]
    tw, th = size
    wx, wy = weights(w, tw), weights(h, th)
    alpha = a[..., 3]
    sa = wy @ alpha @ wx.T                                       # [th, tw]
    sc = np.stack([wy @ (alpha * a[..., c]) @ wx.T for c in range(3)], -1)
    opaque = sa * 2 >= 255 * w * h
    pal = np.array(sorted({tuple(int(v) for v in p[:3]) for p in a.reshape(-1, 4) if p[3] > 200}), np.int64)
    # 最近的颜色：比 (sc - p * sa)^2 的和，不用除法
    d = ((sc[:, :, None, :] - pal[None, None, :, :] * sa[:, :, None, None]) ** 2).sum(-1)
    idx = d.argmin(-1)
    out = np.zeros((th, tw, 4), np.uint8)
    out[..., :3] = pal[idx]
    out[..., 3] = np.where(opaque, 255, 0)
    return out


def dim(px):
    out = px.copy()
    for c in range(3):
        out[..., c] = (px[..., c].astype(np.int64) + INK[c]) // 2
    return out


def fit(src_wh, box):
    sw, sh = src_wh
    bw, bh = box
    # 等比放进 box：宽高比按整数比较，免得浮点
    if sw * bh >= sh * bw:
        return bw, max(1, (sh * bw * 2 + sw) // (2 * sw))
    return max(1, (sw * bh * 2 + sh) // (2 * sh)), bh


def build():
    """-> (图集 RGBA 数组, rects[大小][头像][0 亮 1 暗] = (x, y, w, h))"""
    srcs = {k: source(k) for k in KEYS}
    rows = []
    for num, den in SCALES:
        box = ((BOX[0] * num * 2 + den) // (2 * den), (BOX[1] * num * 2 + den) // (2 * den))
        row = []
        for k in KEYS:
            px = shrink(srcs[k], fit(srcs[k].size, box))
            row.append((px, dim(px)))
        rows.append(row)
    width = max(sum(p.shape[1] + GAP for pair in row for p in pair) for row in rows) + GAP
    height = sum(max(pair[0].shape[0] for pair in row) + GAP for row in rows) + GAP
    sheet = np.zeros((height, width, 4), np.uint8)
    rects = []
    y = GAP
    for row in rows:
        x = GAP
        rr = []
        for pair in row:
            two = []
            for p in pair:
                ph, pw = p.shape[:2]
                sheet[y:y + ph, x:x + pw] = p
                two.append((x, y, pw, ph))
                x += pw + GAP
            rr.append(tuple(two))
        rects.append(rr)
        y += max(pair[0].shape[0] for pair in row) + GAP
    return sheet, rects


def atlas_rs(sheet, rects):
    h, w = sheet.shape[:2]
    lines = [
        "//! 自动生成，别手改（tools/art/dragons_hud_icons.py）：左上角大小龙面板上的小头像在",
        f"//! `effects/{SHEET_FILE}` 上的位置。",
        "",
        f'pub const FILE: &str = "{SHEET_FILE}";',
        f"pub const W: f32 = {w}.0;",
        f"pub const H: f32 = {h}.0;",
        "",
        "/// 几种大小：1080 高的界面上是第二种（一格 30x26），别的高度挑最近的。",
        "pub const SCALES: [f32; %d] = [%s];" % (len(SCALES), ", ".join(f"{n / d}" for n, d in SCALES)),
        "",
        "/// 头像的次序：六种元素亚龙（rules::Element 的编号 1..6）、远古巨龙、纳什男爵。",
        "pub const KEYS: [&str; %d] = [%s];" % (len(KEYS), ", ".join(f'"{k}"' for k in KEYS)),
        "",
        "/// RECTS[大小][头像][0 亮、1 暗] = (x, y, 宽, 高)，图上的像素。",
        "pub const RECTS: [[[(u16, u16, u16, u16); 2]; %d]; %d] = [" % (len(KEYS), len(SCALES)),
    ]
    for rr in rects:
        lines.append("    [")
        for (a, b) in rr:
            lines.append(f"        [{a}, {b}],")
        lines.append("    ],")
    lines.append("];")
    return "\n".join(lines) + "\n"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--preview")
    a = ap.parse_args()
    sheet, rects = build()
    rs = atlas_rs(sheet, rects)
    if a.check:
        bad = []
        if not os.path.isfile(SHEET) or not np.array_equal(np.array(Image.open(SHEET).convert("RGBA")), sheet):
            bad.append(SHEET)
        have = open(ATLAS_RS, encoding="utf-8").read().replace("\r\n", "\n") if os.path.isfile(ATLAS_RS) else None
        if have != rs:
            bad.append(ATLAS_RS)
        if bad:
            sys.exit("dragons_hud_icons: out of date (run python tools/art/dragons_hud_icons.py): " + ", ".join(bad))
        print("dragons_hud_icons: ok")
        return
    Image.fromarray(sheet, "RGBA").save(SHEET, optimize=True)
    with open(ATLAS_RS, "w", encoding="utf-8", newline="\n") as f:
        f.write(rs)
    print(f"wrote {SHEET} ({sheet.shape[1]}x{sheet.shape[0]}) and {ATLAS_RS}")
    if a.preview:
        bg = Image.new("RGBA", (sheet.shape[1], sheet.shape[0]), INK + (255,))
        bg.alpha_composite(Image.fromarray(sheet, "RGBA"))
        bg.resize((bg.width * 3, bg.height * 3), Image.NEAREST).save(a.preview)
        print("preview", a.preview)


if __name__ == "__main__":
    main()
