#!/usr/bin/env python3
"""Paint the 5v5 map textures as Summoner's Rift (league_rift).

    python paint_rift.py [--out DIR] [--check] [--preview FILE]

Writes background_5v5, wall_5v5, wall_5v5_front, wall_shadow_5v5, bush_5v5, bush_shadow_5v5 (1280 x 1280) and
minimap_5v5_bg (320 x 320) into DIR/5v5 and the minimap's icon sheet mm_own#sheet.png (src/minimap.rs) into DIR
(default DIR: aseprite_resources/ingame next to this file); a file whose pixels are already these is not rewritten.
--check only compares. --preview writes a composite of the battlefield layers.

小地图（0.2.0）是英雄联盟小地图的样子，高地塔和召唤水晶画在底图上；本机有英雄联盟的图标时
tools/lol/rift_minimap_lol.py 用同一套画法另做一张底图和图标图（lol_map.png、mm_lol#sheet.png，不进仓库）。

The layout is the game's own: 1 texture pixel = 1000 world units, the 960000-wide field at pixels 160..1120, the 30 x
30 wall and bush grids of 32 px cells (game_core MapDef::moba, the same in the 0.6.4 log), walls drawn in their cells
exactly where the original ones are (pathing and sight are baked from them). Towers and camps are read from
src/lib.rs (TOWERS, CAMPS; red = blue with x and y swapped), so the plinths and clearings sit under the objects the
add-on places. Everything is drawn by code from a fixed seed: the same script gives the same pixels.

营地后来不挪了（游戏不从地图文档取刷怪点，见 lib.rs 开头），战场和小地图的龙坑、营地都按 GAME_CAMPS 画在野怪真正刷新的地方。
"""
import argparse
import math
import os
import re

import numpy as np
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
SIZE = 1280
OFF = 160  # field origin in texture pixels
CELL = 32
FIELD = 960

WALLS = [
    "..............................",
    "..............................",
    "..............................",
    "...............##.####........",
    "......#...###........#........",
    "...............#.....#........",
    "....#..........#..............",
    "............#.................",
    "............#...##.......##...",
    "............##...#.....#..#...",
    "....#..................#..#...",
    "....#........#.......#........",
    "....#..###..........##........",
    ".........#.#........#..###....",
    ".........................#....",
    "...#.##..................#....",
    "...#....#.........#.#.........",
    "........##..........##........",
    "...#............#.............",
    "...#....................#.....",
    "...#........##..##......#.....",
    "...###.....##....#......#.....",
    "..............................",
    ".........##..#...........#....",
    ".............#.....###........",
    "........#....###.......#......",
    "........###...................",
    "..............................",
    "..............................",
    "..............................",
]

BUSHES = [
    "111000000000000000022200000000",
    "100000000000000000000000000000",
    "100000000000000000000000000000",
    "000000000000000000000000000000",
    "000000033300000000004000000000",
    "000000000000000000004000000000",
    "000000000000500000000000000000",
    "000060000000000000000000000000",
    "000060000000000000000000000007",
    "000060000000008000000000000007",
    "000000000000000000000000000007",
    "000000000000000000000000009000",
    "000000A00000BB0000000000009000",
    "000000000000B00000000000009000",
    "000000000C00000000000000009000",
    "00000000000000000000DD00000000",
    "00000000000000000E000D00000000",
    "0000000000000000EE000000000000",
    "0000000000000000000000000F0000",
    "G000000000000000000000000F0000",
    "G000HH000000000I000000000F0000",
    "G00000000000000II00000000F0000",
    "0000000000000000000000000F0000",
    "000000000000000000000000000000",
    "00000000000000000000000000000J",
    "000000000000000000KKKKK000000J",
    "00000000000LLLL00000000000000J",
    "000000000000000000000000000000",
    "0000000000000000000000000000MM",
    "00000000NNN0000000000000OOO0MM",
]

# minion lanes of the 5v5 map (world units), as the game's map document has them
LANES = [
    [(80000, 820000), (80000, 366000), (80000, 160000), (80000, 80000), (160000, 80000), (366000, 80000), (820000, 80000)],
    [(144000, 817000), (268000, 693000), (368000, 593000), (480000, 480000), (593000, 368000), (693000, 268000), (817000, 144000)],
    [(144000, 880000), (592000, 880000), (765000, 880000), (880000, 880000), (880000, 765000), (880000, 592000), (880000, 144000)],
]
NEXUS = [(96000, 864000), (864000, 96000)]
FOUNTAINS = [(0, 896000, 64000, 960000), (892000, 0, 960000, 64000)]
BASE_R = 215  # base plaza radius from its corner, px
# 野怪真正刷新的地方，也就是原版营地。游戏刷野怪不看地图文档里的营地：11-20 实测 lib.rs 把文档改成峡谷位置后，
# 小龙照样刷在 (672000, 672000)，大龙在 (288000, 288000)，小地图上的野怪图标和大龙倒计时也在这几个点。
# 战场的龙坑、营地空地和小地图都按这里画。红方同样是 x、y 互换。
GAME_CAMPS = {"Stump": (256000, 448000), "Mushroom": (176000, 592000), "Rhino": (496000, 752000),
              "Bee": (351000, 800000), "Morgard": (288000, 288000), "Serpen": (672000, 672000)}


# ---------------------------------------------------------------- palette

GROUND = [(34, 54, 32), (40, 62, 36), (47, 71, 40), (55, 80, 44), (63, 89, 48), (72, 99, 52), (82, 109, 57), (94, 120, 62)]
DIRT = [(84, 70, 50), (102, 86, 60), (120, 102, 72), (138, 118, 84), (154, 134, 96)]
FLAG = [(88, 88, 82), (104, 104, 96), (120, 119, 108), (136, 134, 120)]
WATER = [(28, 60, 80), (34, 74, 94), (42, 90, 108), (54, 108, 122), (80, 138, 146), (128, 180, 178)]
SHORE = [(70, 84, 56), (92, 98, 66), (118, 116, 80)]
STONE = [(62, 66, 76), (76, 80, 90), (90, 95, 104), (106, 111, 119), (124, 128, 134)]
TEAM = [
    {"dark": (34, 70, 128), "mid": (58, 116, 196), "light": (110, 172, 236), "glow": (176, 222, 255)},
    {"dark": (120, 34, 38), "mid": (186, 58, 56), "light": (232, 112, 96), "glow": (255, 196, 170)},
]
BARON = [(52, 38, 66), (66, 50, 84), (84, 64, 104), (104, 82, 126), (132, 106, 156)]
DRAGON = [(84, 62, 46), (104, 78, 54), (126, 95, 64), (148, 114, 76), (172, 136, 92)]
RIM = [(48, 44, 46), (66, 62, 62), (86, 82, 80), (108, 104, 100)]
CANOPY = [(12, 26, 20), (18, 36, 26), (26, 48, 32), (36, 62, 38), (48, 78, 46), (64, 96, 56)]
ROCK = [(36, 30, 30), (54, 46, 42), (72, 62, 54), (92, 80, 68), (112, 99, 84)]
BUSH = [(30, 60, 38), (42, 78, 44), (56, 96, 50), (74, 114, 56), (96, 132, 62), (124, 152, 74)]
OUTLINE = (14, 22, 18)

BAYER = (np.array([[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]) + 0.5) / 16


# ---------------------------------------------------------------- helpers

def read_layout():
    src = open(os.path.join(HERE, "src", "lib.rs"), encoding="utf-8").read()

    def table(name):
        block = re.search(r"pub const %s: \[[^\]]*\] = \[(.*?)\];" % name, src, re.S).group(1)
        return {ty: (int(x.replace("_", "")), int(y.replace("_", ""))) for ty, x, y in
                re.findall(r'\("(\w+)", \(([\d_]+), ([\d_]+)\)\)', block)}

    return table("TOWERS"), table("CAMPS")


def px(x, y):
    return OFF + x / 1000.0, OFF + y / 1000.0


def noise(seed, scale, octaves=3, shape=(SIZE, SIZE)):
    """fBm value noise in [0, 1]."""
    rng = np.random.default_rng(seed)
    h, w = shape
    total = np.zeros(shape, np.float32)
    amp, norm = 1.0, 0.0
    for o in range(octaves):
        s = max(1, int(scale / (2 ** o)))
        g = rng.random((h // s + 3, w // s + 3)).astype(np.float32)
        im = Image.fromarray(g, "F").resize(((w // s + 3) * s, (h // s + 3) * s), Image.BICUBIC)
        total += amp * np.asarray(im)[s:s + h, s:s + w]
        norm += amp
        amp *= 0.5
    total /= norm
    lo, hi = np.percentile(total, 1), np.percentile(total, 99)
    return np.clip((total - lo) / (hi - lo), 0, 1)


def quant(v, n, spread=0.9):
    """Ordered-dither v in [0, 1] into n levels."""
    h, w = v.shape
    b = np.tile(BAYER, (h // 4 + 1, w // 4 + 1))[:h, :w]
    return np.clip(np.floor(v * n + (b - 0.5) * spread), 0, n - 1).astype(int)


def put(img, mask, pal, idx):
    pal = np.array(pal, np.uint8)
    img[mask, :3] = pal[np.clip(idx, 0, len(pal) - 1)[mask]]
    img[mask, 3] = 255


GY, GX = np.mgrid[0:SIZE, 0:SIZE].astype(np.float32)


def seg_dist(points):
    """Distance in px from every pixel to a polyline of world points."""
    d = np.full((SIZE, SIZE), 1e9, np.float32)
    pts = [px(*p) for p in points]
    for (ax, ay), (bx, by) in zip(pts, pts[1:]):
        vx, vy = bx - ax, by - ay
        t = np.clip(((GX - ax) * vx + (GY - ay) * vy) / (vx * vx + vy * vy), 0, 1)
        d = np.minimum(d, np.hypot(GX - (ax + t * vx), GY - (ay + t * vy)))
    return d


def disc(cx, cy):
    return np.hypot(GX - cx, GY - cy)


def cell_mask(grid, test):
    m = np.zeros((SIZE, SIZE), bool)
    for r, row in enumerate(grid):
        for c, ch in enumerate(row):
            if test(ch):
                m[OFF + r * CELL:OFF + (r + 1) * CELL, OFF + c * CELL:OFF + (c + 1) * CELL] = True
    return m


def shift(m, dx, dy):
    out = np.zeros_like(m)
    h, w = m.shape
    out[max(dy, 0):h + min(dy, 0), max(dx, 0):w + min(dx, 0)] = m[max(-dy, 0):h - max(dy, 0), max(-dx, 0):w - max(dx, 0)]
    return out


def edge(m):
    """Pixels of m with a 4-neighbour outside m."""
    return m & ~(shift(m, 1, 0) & shift(m, -1, 0) & shift(m, 0, 1) & shift(m, 0, -1))


def crowns(seed, spacing=9):
    """Tree crowns seen from above, lit from the top left, the lower ones in front: RGBA over the whole canvas."""
    rng = np.random.default_rng(seed)
    img = np.zeros((SIZE, SIZE, 4), np.uint8)
    pal = np.array(CANOPY, np.uint8)
    pts = []
    for gy in range(-8, SIZE + 8, spacing):
        for gx in range(-8, SIZE + 8, spacing):
            pts.append((gy + rng.uniform(-3, 3), gx + rng.uniform(-3, 3) + (gy // spacing % 2) * spacing / 2,
                        rng.uniform(5.0, 7.5), rng.uniform(-0.12, 0.12)))
    pts.sort()
    for cy, cx, r, tint in pts:
        y0, y1 = max(int(cy - r - 1), 0), min(int(cy + r + 2), SIZE)
        x0, x1 = max(int(cx - r - 1), 0), min(int(cx + r + 2), SIZE)
        if y0 >= y1 or x0 >= x1:
            continue
        yy, xx = np.mgrid[y0:y1, x0:x1]
        dx, dy = (xx - cx) / r, (yy - cy) / r
        d = np.hypot(dx, dy)
        inside = d < 1
        light = 0.62 - dx * 0.3 - dy * 0.42 - d * d * 0.25 + tint
        idx = np.clip((light * 6).astype(int), 1, 5)
        idx[d > 0.86] = np.minimum(idx[d > 0.86], 1)
        idx[(d > 0.86) & (dy > 0.2)] = 0
        img[y0:y1, x0:x1][inside, :3] = pal[idx[inside]]
        img[y0:y1, x0:x1][inside, 3] = 255
    return img


_FOREST = []


def forest():
    if not _FOREST:
        f = crowns(11)
        f[f[..., 3] == 0] = CANOPY[0] + (255,)
        _FOREST.append(f)
    return _FOREST[0]


# ---------------------------------------------------------------- background

def paint_background(towers, camps):
    img = np.zeros((SIZE, SIZE, 4), np.uint8)
    field = (GX >= OFF) & (GX < OFF + FIELD) & (GY >= OFF) & (GY < OFF + FIELD)

    # forest outside the field: tree crowns
    img[~field] = forest()[~field]

    # grass, lighter along the lanes and the river, darker deep in the jungle
    lanes = np.minimum.reduce([seg_dist(l) for l in LANES])
    t = (GX + GY) / 2 - OFF  # along the river
    river_d = np.abs(GX - GY) / math.sqrt(2)
    near = np.exp(-np.maximum(np.minimum(lanes, river_d * 1.3) - 28, 0) / 45)
    g = noise(1, 56, 4) * 0.6 + noise(2, 11, 2) * 0.4
    tone = np.clip(0.08 + g * 0.62 + near * 0.32, 0, 1)
    put(img, field, GROUND, quant(tone, len(GROUND), 0.8))
    jungle = field & (near < 0.2)

    # lanes: worn dirt with flagstones down the middle
    wob = (noise(4, 12, 2) - 0.5) * 7
    lane = field & (lanes < 27 + wob)
    lane_edge = lane & (lanes >= 23 + wob)
    dn = noise(5, 10, 2)
    put(img, lane, DIRT, quant(np.clip(dn * 0.7 + 0.3 - lanes / 120, 0, 1), 5))
    put(img, lane_edge, DIRT, quant(dn * 0.5, 2))
    stones = noise(6, 4, 1)
    flag = lane & (lanes < 15) & (stones > 0.58)
    put(img, flag, FLAG, quant((stones - 0.58) / 0.42, 4))
    put(img, flag & edge(flag) & (stones < 0.62), [DIRT[0]], np.zeros((SIZE, SIZE), int))

    # river from the top lane's corner to the bottom lane's, across mid
    rn = noise(7, 16, 3)
    hw = 30 + 9 * np.sin(t / 47.0) + (rn - 0.5) * 10
    hw = hw * np.clip(np.minimum(t - 70, 890 - t) / 60, 0, 1) ** 0.5
    river = field & (river_d < hw) & (t > 70) & (t < 890)
    bank = field & (river_d < hw + 5) & (t > 66) & (t < 894) & ~river
    put(img, bank & ~lane, SHORE, quant(noise(8, 6, 1), 3))
    depth = np.clip(1 - river_d / np.maximum(hw, 1), 0, 1)
    ripple = noise(9, 5, 1)
    widx = quant(np.clip(0.15 + depth * 0.55 + (ripple - 0.5) * 0.35, 0, 1), 5)
    put(img, river, WATER[:5], 4 - widx)
    foam = river & (river_d > hw - 2.5)
    put(img, foam, [WATER[4], WATER[5]], quant(ripple, 2))
    glint = river & (noise(10, 3, 1) > 0.93) & (depth > 0.3)
    put(img, glint, [WATER[5]], np.zeros((SIZE, SIZE), int))

    # bases: stone plazas in the two corners, the lanes running in as paving
    for team, corner in enumerate([(OFF, OFF + FIELD), (OFF + FIELD, OFF)]):
        r = disc(*corner)
        plaza = field & (r < BASE_R + (noise(20 + team, 8, 1) - 0.5) * 4)
        trng = np.random.default_rng(22 + team)
        per_tile = trng.random((SIZE // 14 + 1, SIZE // 14 + 1))[GY.astype(int) // 14, GX.astype(int) // 14]
        tiles = 0.15 + per_tile * 0.45 + noise(24 + team, 5, 1) * 0.3
        put(img, plaza, STONE[1:], quant(np.clip(tiles, 0, 1), 4))
        grout = plaza & ((GX.astype(int) % 14 == 0) | ((GY.astype(int) + (GX.astype(int) // 14 % 2) * 7) % 14 == 0))
        put(img, grout, [STONE[0]], np.zeros((SIZE, SIZE), int))
        c = TEAM[team]
        ring = field & (r >= BASE_R - 7) & (r < BASE_R + 1)
        put(img, ring, [c["dark"], STONE[1], c["mid"]], quant(np.clip((r - (BASE_R - 7)) / 8, 0, 1), 3))
        inner = field & (r >= BASE_R - 40) & (r < BASE_R - 37)
        put(img, inner, [c["dark"]], np.zeros((SIZE, SIZE), int))

        # fountain platform
        x0, y0, x1, y1 = FOUNTAINS[team]
        fx0, fy0 = px(x0, y0)
        fx1, fy1 = px(x1, y1)
        cx, cy = (fx0 + fx1) / 2, (fy0 + fy1) / 2
        fr = disc(cx, cy)
        plat = field & (fr < 42)
        put(img, plat, [STONE[2], STONE[3], STONE[4]], quant(noise(24, 4, 1), 3))
        put(img, plat & (fr > 38), [c["dark"]], np.zeros((SIZE, SIZE), int))
        put(img, plat & (fr > 27) & (fr < 30), [c["mid"]], np.zeros((SIZE, SIZE), int))
        put(img, plat & (fr < 18), [c["mid"], c["light"], c["glow"]], quant(1 - fr / 18, 3))
        ang = np.arctan2(GY - cy, GX - cx)
        runes = plat & (fr > 31) & (fr < 36) & (np.cos(ang * 8) > 0.6)
        put(img, runes, [c["light"]], np.zeros((SIZE, SIZE), int))

        # nexus dais
        nx, ny = px(*NEXUS[team])
        nr = np.maximum(np.abs(GX - nx), np.abs(GY - ny)) * 0.6 + disc(nx, ny) * 0.4
        dais = nr < 30
        put(img, dais, [STONE[1], STONE[2], STONE[3]], quant(np.clip(1 - nr / 30 + noise(25, 4, 1) * 0.3, 0, 1), 3))
        put(img, dais & (nr > 27), [STONE[0]], np.zeros((SIZE, SIZE), int))
        put(img, (nr > 20) & (nr < 23), [c["mid"]], np.zeros((SIZE, SIZE), int))

    # epic pits on the river
    for ty, pal in (("Morgard", BARON), ("Serpen", DRAGON)):
        cx, cy = px(*camps[ty])
        r = disc(cx, cy) + (noise(30 if ty == "Morgard" else 31, 6, 1) - 0.5) * 4
        pit = r < 50
        put(img, pit, pal, quant(np.clip(0.25 + (r / 50) * 0.6 + (noise(32, 7, 2) - 0.5) * 0.4, 0, 1), 5))
        ringm = (r >= 50) & (r < 57)
        put(img, ringm, RIM, quant(np.clip((57 - r) / 7 * 0.8 + noise(33, 3, 1) * 0.3, 0, 1), 4))
        put(img, (r >= 57) & (r < 59), [RIM[0]], np.zeros((SIZE, SIZE), int))
        mark = (r > 30) & (r < 33)
        put(img, mark, [pal[4]], np.zeros((SIZE, SIZE), int))

    # camp clearings (blue = blue buff, red = red buff), mirrored for red
    for ty in ("Stump", "Mushroom", "Rhino", "Bee"):
        bx, by = camps[ty]
        for (x, y) in ((bx, by), (by, bx)):
            cx, cy = px(x, y)
            r = disc(cx, cy) + (noise(40, 5, 1) - 0.5) * 5
            clear = r < 24
            put(img, clear, DIRT[:4], quant(np.clip(0.6 - r / 60 + noise(41, 5, 1) * 0.4, 0, 1), 4))
            put(img, clear & (r > 21), [DIRT[0]], np.zeros((SIZE, SIZE), int))
            rune = {"Stump": TEAM[0], "Rhino": TEAM[1]}.get(ty)
            if rune:
                ang = np.arctan2(GY - cy, GX - cx)
                put(img, (r > 13) & (r < 16), [rune["dark"]], np.zeros((SIZE, SIZE), int))
                put(img, (r > 13) & (r < 16) & (np.cos(ang * 6) > 0.7), [rune["light"]], np.zeros((SIZE, SIZE), int))
            if ty == "Bee":  # krugs: rubble
                rub = clear & (noise(42, 3, 1) > 0.72)
                put(img, rub, ROCK[1:], quant(noise(43, 2, 1), 4))

    # tower plinths
    for ty, (bx, by) in towers.items():
        for team, (x, y) in enumerate(((bx, by), (by, bx))):
            cx, cy = px(x, y)
            r = disc(cx, cy)
            c = TEAM[team]
            put(img, r < 15, STONE[1:], quant(np.clip(1 - r / 15 + noise(50, 3, 1) * 0.3, 0, 1), 4))
            put(img, (r >= 12) & (r < 15), [STONE[0]], np.zeros((SIZE, SIZE), int))
            ang = np.arctan2(GY - cy, GX - cx)
            put(img, (r >= 8) & (r < 10) & (np.cos(ang * 4) > 0.3), [c["mid"]], np.zeros((SIZE, SIZE), int))

    # flowers and pebbles on open grass
    sp = np.random.default_rng(60).random((SIZE, SIZE))
    plazas = (disc(OFF, OFF + FIELD) < BASE_R + 4) | (disc(OFF + FIELD, OFF) < BASE_R + 4)
    grass_now = field & ~lane & ~river & ~bank & ~jungle & ~plazas
    put(img, grass_now & (sp > 0.9993), [(188, 176, 104)], np.zeros((SIZE, SIZE), int))
    put(img, grass_now & (sp < 0.0007), [(150, 166, 176)], np.zeros((SIZE, SIZE), int))
    return img


# ---------------------------------------------------------------- walls

def wall_cells():
    return [[ch == "#" for ch in row] for row in WALLS]


def paint_walls():
    """Interior jungle walls (foliage top, rock face) and the forest cliff around the field."""
    wall = np.zeros((SIZE, SIZE, 4), np.uint8)
    front = np.zeros((SIZE, SIZE, 4), np.uint8)
    cells = wall_cells()
    top = np.zeros((SIZE, SIZE), bool)
    face = np.zeros((SIZE, SIZE), bool)
    for r in range(30):
        for c in range(30):
            if not cells[r][c]:
                continue
            x0, y0 = OFF + c * CELL, OFF + r * CELL
            below = r + 1 < 30 and cells[r + 1][c]
            split = CELL if below else 21
            top[y0:y0 + split, x0:x0 + CELL] = True
            if not below:
                face[y0 + split:y0 + CELL, x0:x0 + CELL] = True
    # round the outer corners of every block
    block = top | face
    for dy, dx in ((1, 1), (1, -1), (-1, 1), (-1, -1)):
        lone = block & ~shift(block, dx, 0) & ~shift(block, 0, dy)
        corner = lone & ~(shift(lone, dx, dy))
        top &= ~corner
        face &= ~corner

    # the forest around the field: a cliff face along the top, crowns overhanging the sides
    border_top = (GY >= 112) & (GY < 160) & (GX >= 96) & (GX < SIZE - 96)
    edge_wave = (noise(70, 9, 2) - 0.5) * 8
    side = ((GX < OFF + 2 + edge_wave) | (GX >= OFF + FIELD - 2 - edge_wave)) & (GY >= 112) & (GY < OFF + FIELD + 8)
    btop_face = border_top & (GY >= 146 + edge_wave * 0.5)
    btop_crown = border_top & ~btop_face

    leaf = noise(71, 7, 3)
    leaf2 = noise(72, 3, 1)
    trees = crowns(76, 8)
    trees[trees[..., 3] == 0] = CANOPY[1] + (255,)
    wall[top] = trees[top]
    rock_n = noise(73, 5, 2)
    strata = (np.sin(GY * 1.3 + rock_n * 6) > 0.6)
    face_idx = quant(np.clip(rock_n * 0.6 + 0.35 - strata * 0.25, 0, 1), 4) + 1
    put(wall, face, ROCK, face_idx)
    crack = face & (noise(74, 2, 1) > 0.86)
    put(wall, crack, [ROCK[0]], np.zeros((SIZE, SIZE), int))
    # grass hanging over the rock face
    drip = face & shift(top, 0, 1) | (face & shift(top, 0, 2) & (noise(75, 2, 1) > 0.55))
    put(wall, drip, [CANOPY[2], CANOPY[3]], quant(leaf2, 2))
    blk = top | face
    put(wall, edge(blk), [OUTLINE], np.zeros((SIZE, SIZE), int))

    wall[btop_crown | side] = forest()[btop_crown | side]
    put(wall, btop_face, ROCK, quant(np.clip(rock_n * 0.7 + 0.2 - strata * 0.2, 0, 1), 4) + 1)
    put(wall, btop_face & ~shift(btop_face, 0, 1), [CANOPY[3]], np.zeros((SIZE, SIZE), int))
    put(wall, edge(btop_face | btop_crown | side) & ((GY > 140) | (GX > OFF - 6) & (GX < OFF + FIELD + 6)),
        [OUTLINE], np.zeros((SIZE, SIZE), int))

    # bottom edge: crowns in front of the units standing at the very bottom
    bottom = (GY >= OFF + FIELD - 6 - edge_wave * 0.6) & (GY < OFF + FIELD + 50) & (GX >= 96) & (GX < SIZE - 96)
    front[bottom] = forest()[bottom]
    put(front, edge(bottom) & (GY < OFF + FIELD + 4), [OUTLINE], np.zeros((SIZE, SIZE), int))

    shadow = np.zeros((SIZE, SIZE, 4), np.uint8)
    solid = (wall[..., 3] > 0) | (front[..., 3] > 0)
    inside = (GX >= OFF) & (GX < OFF + FIELD) & (GY >= OFF) & (GY < OFF + FIELD)
    sh = shift(solid, 4, 6) & ~solid & inside
    shadow[sh] = (0, 0, 0, 102)
    return wall, front, shadow


# ---------------------------------------------------------------- bushes

def paint_bushes():
    bush = np.zeros((SIZE, SIZE, 4), np.uint8)
    m = cell_mask(BUSHES, lambda ch: ch != "0")
    rng = np.random.default_rng(80)
    # ragged sides and blade tips above the top edges
    grown = m.copy()
    tops = m & ~shift(m, 0, 1)
    ys, xs = np.nonzero(tops)
    for y, x in zip(ys, xs):
        h = rng.integers(0, 5)
        grown[max(y - h, 0):y, x] = True
    grown |= shift(m, 1, 0) & (noise(81, 2, 1) > 0.5)
    grown |= shift(m, -1, 0) & (noise(82, 2, 1) > 0.5)
    # blades: every column a sawtooth of tips
    phase = rng.random(SIZE)[None, :] * 7
    period = 6 + (rng.random(SIZE)[None, :] * 3)
    saw = ((GY + phase) % period) / period
    shade = np.clip(saw * 0.75 + noise(83, 8, 2) * 0.35 - 0.05, 0, 1)
    put(bush, grown, BUSH, quant(shade, 6, 0.6))
    put(bush, edge(grown), [BUSH[0]], np.zeros((SIZE, SIZE), int))
    put(bush, grown & ~shift(grown, 0, 1), [BUSH[5]], np.zeros((SIZE, SIZE), int))
    sh = np.zeros((SIZE, SIZE, 4), np.uint8)
    sh[shift(grown, 2, 4) & ~grown] = (0, 0, 0, 102)
    return bush, sh


# ---------------------------------------------------------------- minimap

# 0.2.0（用户 2026-12-13：「小地图也可以更新一下 参考一下工坊最热门的小地图的美术 还原出来一个小版本的召唤师峡谷地图 还可以
# 加上高地塔和水晶 还有塔皮镀层」，看过效果图后「按照你推荐的来」：方案二）：英雄联盟小地图的配色——野区地面压暗，路和营地
# 空地是英雄联盟路面的灰绿，基地是青灰石板，河是青色的；墙还是游戏自己的墙（寻路、视野认的是它们），画成树冠。
# 高地塔、召唤水晶画在底图上（游戏没有这两种建筑，只是样子）；游戏画的塔和基地水晶的图标由 src/minimap.rs 每帧换成
# icon_sheet() 那张图上的（塔下面带镀层格子的也在那张图上）。

M_SIZE = 320
M_K = 3000.0  # 小地图 1 像素 = 3000
M_FOG = 0.56  # 看不见的格子游戏乘这么多；墙格子永远在迷雾里

# 英雄联盟小地图的路面 (144,152,112)、基地 (96,136,136)/(112,144,152)、河 (16,120,152)，在这几种颜色上下取几档
M_SAGE = [(118, 126, 92), (128, 136, 100), (138, 146, 108), (146, 154, 114), (154, 162, 122)]
M_LANE = [(150, 158, 118), (158, 165, 125), (166, 172, 133), (176, 181, 142)]
M_LANE_EDGE = (108, 116, 84)
M_JUNGLE = [(56, 70, 48), (63, 78, 53), (70, 86, 58), (78, 95, 64), (88, 105, 70)]
M_STONE = [(70, 98, 104), (82, 112, 118), (94, 126, 130), (106, 138, 142), (120, 152, 156), (138, 168, 170)]
M_RIVER = [(8, 84, 112), (14, 100, 130), (20, 116, 146), (38, 132, 158), (68, 152, 168), (108, 178, 186)]
M_FOAM = (158, 204, 206)
M_BANK = [(104, 114, 84), (114, 124, 92)]
M_BARON = [(86, 62, 88), (102, 76, 104), (120, 92, 120)]
M_DRAGON = [(118, 88, 58), (138, 104, 68), (158, 122, 80)]
# 墙永远在迷雾里（游戏乘 0.56），所以画亮一点，游戏里看到的是英雄联盟那种深绿树冠
M_CANOPY = [tuple(min(255, round(v / M_FOG)) for v in c) for c in
            [(12, 26, 20), (18, 38, 28), (24, 49, 35), (31, 60, 42), (39, 72, 49), (50, 87, 57)]]
M_OUTLINE = tuple(round(v / M_FOG) for v in (10, 18, 14))
M_BUSH = [(36, 70, 44), (46, 86, 52), (60, 104, 60), (78, 122, 70), (98, 140, 80)]
M_TEAM = [(0x33, 0x71, 0xc4), (0xdb, 0x37, 0x37)]  # 游戏小地图图标自己的蓝 / 红
M_INK = (0x1f, 0x24, 0x27)
PIP_ON, PIP_OFF = (245, 197, 66), (37, 55, 69)
# 高地塔、水晶离自家角多远（小地图像素）：水晶在门牙塔外面，高地塔再往外一点
HG_R, INHIB_R = 95.0, 78.0


def light(c, k):
    return tuple(min(255, round(v + (255 - v) * k)) for v in c)


def dark(c, k):
    return tuple(round(v * (1 - k)) for v in c)


# 本包自己画的建筑图标（一比一）。仓库里的小地图用它们；本机有英雄联盟的图标时 tools/lol/rift_minimap_lol.py 换成那一套。
TURRET_PX = [  # 14x18
    "......##......",
    ".....#WC#.....",
    "....#WcCd#....",
    "....#cCCd#....",
    ".....#Cd#.....",
    "..##########..",
    "..#ssssssSx#..",
    "..##########..",
    "...#hhoobb#...",
    "...#hoooob#...",
    "...#hoooob#...",
    "...#hoooob#...",
    "..#hhoooobb#..",
    "..#hooooobb#..",
    ".############.",
    ".#sssssssSSx#.",
    ".#ssssssSSxx#.",
    ".############.",
]
NEXUS_PX = [  # 18x18
    "........##........",
    ".......#Wc#.......",
    "......#WcCd#......",
    ".....#WcCCCd#.....",
    "....#WcCCCCdd#....",
    "...#WcCCCCCCdd#...",
    "...#cCCCCCCCdd#...",
    "....#cCCCCCdd#....",
    ".....#cCCCdd#.....",
    "......#cCdd#......",
    ".......#dd#.......",
    "...############...",
    "..#hooooooooobb#..",
    "..#ssssssssssSx#..",
    ".#ssssssssssSSxx#.",
    ".################.",
    "..................",
    "..................",
]
INHIB_PX = [  # 14x14，水晶立在圆台上
    "......##......",
    ".....#Wc#.....",
    "....#WcCd#....",
    "...#WcCCdd#...",
    "...#cCCCdd#...",
    "....#cCdd#....",
    ".....#dd#.....",
    "..##########..",
    ".#ssssssssSx#.",
    "#ssssssssSSxx#",
    "#sssssssSSSxx#",
    ".#ssssssSSxx#.",
    "..##########..",
    "..............",
]


def pixel_icon(rows, team):
    c = M_TEAM[team]
    pal = {"#": M_INK, "W": (255, 255, 255), "c": light(c, 0.55), "C": light(c, 0.15), "d": dark(c, 0.3),
           "h": light(c, 0.3), "o": c, "b": dark(c, 0.3),
           "s": (176, 184, 186), "S": (138, 146, 150), "x": (100, 108, 114)}
    im = Image.new("RGBA", (len(rows[0]), len(rows)), (0, 0, 0, 0))
    for y, row in enumerate(rows):
        for x, ch in enumerate(row):
            if ch in pal:
                im.putpixel((x, y), pal[ch] + (255,))
    return im


def own_icons():
    """{"tower": [蓝, 红], "nexus": [...], "inhib": [...]}：塔不超过 16 x 18，基地水晶 18 x 18。"""
    return {k: [pixel_icon(rows, t) for t in (0, 1)] for k, rows in (("tower", TURRET_PX), ("nexus", NEXUS_PX), ("inhib", INHIB_PX))}


def pips(n, total):
    """镀层格子：一共 total 层、还剩 n 层（金色），宽 3 * total + 1、高 4。"""
    im = Image.new("RGBA", (total * 3 + 1, 4), M_INK + (255,))
    for i in range(total):
        c = (PIP_ON if i < n else PIP_OFF) + (255,)
        for dx in (1, 2):
            for dy in (1, 2):
                im.putpixel((i * 3 + dx, dy), c)
    return im


# 图标图的排法：和 src/minimap.rs 的 rect() 一样（每格 18 x 24，第 0 行蓝方、第 1 行红方；第 0 格基地水晶，第 1 格塔，往后是
# 一共 t 层、还剩 n 层镀层的塔：第 1 + t(t+1)/2 + n 格）
CELL_W, CELL_H, MOST_PLATES = 18, 24, 5
COLS = 2 + sum(t + 1 for t in range(1, MOST_PLATES + 1))


def icon_cells():
    """[(格, 种类, 还剩几层, 一共几层)]"""
    out = [(0, "nexus", 0, 0), (1, "tower", 0, 0)]
    for t in range(1, MOST_PLATES + 1):
        for n in range(t + 1):
            out.append((1 + t * (t + 1) // 2 + n, "plated", n, t))
    return out


def icon_sheet(icons):
    sheet = Image.new("RGBA", (CELL_W * COLS, CELL_H * 2), (0, 0, 0, 0))
    for team in (0, 1):
        y = team * CELL_H
        for col, kind, n, t in icon_cells():
            x = col * CELL_W
            if kind == "nexus":
                im = icons["nexus"][team]
                sheet.alpha_composite(im, (x + (18 - im.width) // 2, y + (18 - im.height) // 2))
                continue
            im = icons["tower"][team]
            # 塔在 16 x 18 的框里正中（框从格子的 x + 1 起），中心在框的 (8, 9)
            sheet.alpha_composite(im, (x + 1 + (16 - im.width) // 2, y + (18 - im.height) // 2))
            if kind == "plated":
                p = pips(n, t)
                sheet.alpha_composite(p, (x + 1 + (16 - p.width) // 2, y + 18))
    return sheet


def lane_point(lane, r):
    """蓝方三条路上离角 (0, 320) r 像素的点（塔排在兵线外侧那条线上：上路 x = 16，下路 y = 304）。"""
    S = M_SIZE
    if lane == "top":
        return 16.0, S - math.sqrt(r * r - 256)
    if lane == "bot":
        return math.sqrt(r * r - 256), S - 16.0
    d = r / math.sqrt(2)
    return d, S - d


def static_structures(team):
    """画在底图上的高地塔（"tower"）和召唤水晶（"inhib"）：[(种类, (x, y))]，红方 x、y 互换。"""
    out = []
    for lane in ("top", "mid", "bot"):
        for kind, r in (("inhib", INHIB_R), ("tower", HG_R)):
            x, y = lane_point(lane, r)
            out.append((kind, (x, y) if team == 0 else (y, x)))
    return out


def minimap_tree_tops(seed, spacing=4.0):
    S = M_SIZE
    rng = np.random.default_rng(seed)
    out = np.zeros((S, S, 3), np.uint8)
    out[...] = M_CANOPY[1]
    pal = np.array(M_CANOPY, np.uint8)
    pts = []
    for j, gy in enumerate(np.arange(-4, S + 4, spacing)):
        for gx in np.arange(-4, S + 4, spacing):
            pts.append((gy + rng.uniform(-0.9, 0.9), gx + rng.uniform(-0.9, 0.9) + (j % 2) * spacing / 2,
                        rng.uniform(1.7, 2.5), rng.uniform(-0.1, 0.1)))
    pts.sort()
    for cy, cx, r, tint in pts:
        y0, y1 = max(int(cy - r - 1), 0), min(int(cy + r + 2), S)
        x0, x1 = max(int(cx - r - 1), 0), min(int(cx + r + 2), S)
        if y0 >= y1 or x0 >= x1:
            continue
        yy, xx = np.mgrid[y0:y1, x0:x1]
        dx, dy = (xx + 0.5 - cx) / r, (yy + 0.5 - cy) / r
        d = np.hypot(dx, dy)
        inside = d < 1
        lit = 0.6 - dx * 0.34 - dy * 0.42 - d * d * 0.22 + tint
        idx = np.clip((lit * 5.2).astype(int), 1, 5)
        idx[(d > 0.8) & (dy > 0.15)] = 0
        out[y0:y1, x0:x1][inside] = pal[idx[inside]]
    return out


def paint_minimap(icons):
    """小地图 320 x 320（游戏 1:1 画）：`icons` 是高地塔、水晶画成什么样（own_icons() 或英雄联盟的那一套）。

    游戏里看不见的格子整体乘 0.56 左右变暗，墙格子永远在迷雾里：地面不用大块的明暗斑（会和迷雾格子混在一起），
    墙画亮一点（M_CANOPY）。"""
    S, K = M_SIZE, M_K
    my, mx = np.mgrid[0:S, 0:S].astype(np.float32)
    px_, py_ = mx + 0.5, my + 0.5
    wx, wy = px_ * K, py_ * K
    fx, fy = OFF + wx / 1000.0, OFF + wy / 1000.0
    img = np.zeros((S, S, 4), np.uint8)
    img[..., 3] = 255
    zero = np.zeros((S, S), int)

    def mput(mask, pal, idx=zero):
        pal = np.array(pal, np.uint8)
        img[mask, :3] = pal[np.clip(idx, 0, len(pal) - 1)[mask]]

    def mnoise(seed, scale, octaves=1):
        return noise(seed, scale, octaves, (S, S))

    def cells(grid, test):
        g = np.array([[test(ch) for ch in row] for row in grid])
        return g[np.clip((wy // 32000).astype(int), 0, 29), np.clip((wx // 32000).astype(int), 0, 29)]

    def poly_dist(points):
        d = np.full((S, S), 1e9, np.float32)
        pts = [(x / K, y / K) for x, y in points]
        for (ax, ay), (bx, by) in zip(pts, pts[1:]):
            vx, vy = bx - ax, by - ay
            t = np.clip(((px_ - ax) * vx + (py_ - ay) * vy) / (vx * vx + vy * vy), 0, 1)
            d = np.minimum(d, np.hypot(px_ - (ax + t * vx), py_ - (ay + t * vy)))
        return d

    lane_d = np.minimum.reduce([poly_dist(lane) for lane in LANES])
    t_f = (wx + wy) / 2000.0
    rd_f = np.abs(wx - wy) / math.sqrt(2) / 1000.0

    # 野区地面：细颗粒，压暗
    grain = np.clip(0.5 + (mnoise(201, 2) - 0.5) * 0.7, 0, 1)
    mput(np.ones((S, S), bool), M_JUNGLE, quant(grain * 0.6 + 0.2, len(M_JUNGLE), 0.8))

    walls = cells(WALLS, lambda ch: ch == "#")
    bushes = cells(BUSHES, lambda ch: ch != "0")

    # 营地空地（野怪真正刷新的地方）：路面的灰绿；蓝 buff、红 buff 外面一圈队伍色的符文
    for ty in ("Stump", "Mushroom", "Rhino", "Bee"):
        bx, by = GAME_CAMPS[ty]
        for x, y in ((bx, by), (by, bx)):
            cx, cy = x / K, y / K
            r = np.hypot(px_ - cx, py_ - cy) + (mnoise(204, 2) - 0.5) * 1.4
            clear = r < 7.6
            mput(clear, M_SAGE, quant(np.clip(0.75 - r / 16 + (grain - 0.5) * 0.3, 0, 1), len(M_SAGE)))
            mput(clear & (r >= 6.8), [M_SAGE[0]])
            rune = {"Stump": 0, "Rhino": 1}.get(ty)
            if rune is not None:
                ang = np.arctan2(py_ - cy, px_ - cx)
                ring = clear & (r >= 4.2) & (r < 5.3)
                mput(ring, [dark(M_TEAM[rune], 0.35)])
                mput(ring & (np.cos(ang * 6) > 0.55), [light(M_TEAM[rune], 0.35)])

    # 草丛：一簇簇的草
    pal = np.array(M_BUSH, np.uint8)
    inner = bushes & shift(bushes, 1, 0) & shift(bushes, -1, 0) & shift(bushes, 0, 1) & shift(bushes, 0, -1)
    mput(inner, [pal[1]])
    rng = np.random.default_rng(203)
    tufts = []
    for j, gy in enumerate(np.arange(0, S, 3.0)):
        for gx in np.arange(0, S, 3.4):
            cx = int(gx + (j % 2) * 1.7 + rng.integers(0, 2))
            cy = int(gy + rng.integers(0, 2))
            if 0 <= cx < S and 0 <= cy < S and bushes[cy, cx]:
                tufts.append((cy, cx, rng.random()))
    for cy, cx, v in sorted(tufts):
        for dx, dy, tone in ((-1, 1, 0), (0, 1, 0), (1, 1, 0), (-1, 0, 2), (0, 0, 3 if v > 0.5 else 2),
                             (1, 0, 2), (-1, -1, 4 if v > 0.3 else 3), (1, -1, 4 if v < 0.7 else 3)):
            x, y = cx + dx, cy + dy
            if 0 <= x < S and 0 <= y < S:
                img[y, x, :3] = pal[tone]

    # 兵线：英雄联盟路面的颜色，中间亮、两边一道深边
    lane = lane_d < 4.7
    mput(lane, M_LANE, quant(np.clip(0.85 - lane_d / 6 + (grain - 0.5) * 0.25, 0, 1), len(M_LANE)))
    mput(lane & (lane_d >= 3.9), [M_LANE_EDGE])

    # 河道：和战场同一条（同样的噪声、两头收窄）
    rn = noise(7, 16, 3)[np.clip(fy.astype(int), 0, SIZE - 1), np.clip(fx.astype(int), 0, SIZE - 1)]
    hw = 30 + 9 * np.sin(t_f / 47.0) + (rn - 0.5) * 10
    hw = hw * np.clip(np.minimum(t_f - 70, 890 - t_f) / 60, 0, 1) ** 0.5
    side_lanes = np.minimum(poly_dist(LANES[0]), poly_dist(LANES[2])) < 4.7
    river = (rd_f < hw) & (t_f > 70) & (t_f < 890) & ~side_lanes
    bank = (rd_f < hw + 4) & (t_f > 66) & (t_f < 894) & ~river & ~side_lanes & ~lane
    mput(bank, M_BANK, quant(mnoise(210, 2), 2))
    depth = np.clip(1 - rd_f / np.maximum(hw, 1), 0, 1)
    ripple = mnoise(211, 3)
    mput(river, M_RIVER, 4 - quant(np.clip(0.1 + depth * 0.7 + (ripple - 0.5) * 0.25, 0, 1), 5))
    mput(river & lane, [M_RIVER[3], M_RIVER[4]], quant(ripple, 2))
    mput(river & (rd_f > hw - 2.2), [M_RIVER[4]])
    mput(river & (rd_f > hw - 1.0), [M_FOAM])

    # 大龙坑、小龙坑：河水的颜色，中间一块紫 / 琥珀，外面一圈石沿
    for ty, inner_pal in (("Morgard", M_BARON), ("Serpen", M_DRAGON)):
        cx, cy = GAME_CAMPS[ty][0] / K, GAME_CAMPS[ty][1] / K
        r = np.hypot(px_ - cx, py_ - cy)
        mput(r < 16.6, M_RIVER, quant(np.clip(0.15 + r / 16.6 * 0.6, 0, 1), 5))
        mput(r < 9.6, inner_pal, quant(np.clip(1 - r / 9.6 + (ripple - 0.5) * 0.3, 0, 1), 3))
        mput((r >= 9.6) & (r < 10.6), [light(inner_pal[2], 0.25)])
        mput((r >= 16.6) & (r < 19.0), M_STONE[1:4], quant(np.clip((19 - r) / 2.4, 0, 1), 3))
        mput((r >= 19.0) & (r < 19.9), [M_STONE[0]])

    # 基地：英雄联盟基地那种青灰石板，外圈一道队伍色；三条路铺石板通到水晶，往外铺到高地塔（高地的路）
    base_r = BASE_R / 3.0
    for team, corner in enumerate([(0.0, float(S)), (float(S), 0.0)]):
        c = M_TEAM[team]
        r = np.hypot(px_ - corner[0], py_ - corner[1]) + (mnoise(220 + team, 3) - 0.5) * 1.0
        plaza = r < base_r
        row = my.astype(int) // 4
        col = np.clip((mx.astype(int) + (row % 2) * 3) // 6, 0, S // 6 + 2)
        per_tile = np.random.default_rng(222 + team).random((S // 4 + 2, S // 6 + 3))[row, col]
        sidx = quant(np.clip(0.3 + per_tile * 0.45, 0, 1), 3) + 2
        mput(plaza, M_STONE, sidx)
        grout = plaza & ((my.astype(int) % 4 == 0) | ((mx.astype(int) + (row % 2) * 3) % 6 == 0))
        mput(grout, M_STONE, sidx - 1)
        ramp = (lane_d < 4.4) & (r >= base_r - 4) & (r < HG_R + 8)
        paved = (plaza & (lane_d < 4.4)) | ramp
        mput(paved, [M_STONE[4], M_STONE[5]], quant(np.clip(0.35 + (grain - 0.5) * 0.5, 0, 1), 2))
        mput(paved & (lane_d >= 3.5), [M_STONE[2]])
        mput(plaza & (r >= base_r - 2.2), [dark(c, 0.3), c], ((r - (base_r - 2.2)) > 1.0).astype(int))
        mput(plaza & (r >= base_r - 13.4) & (r < base_r - 12.5), [dark(c, 0.25)])

        x0, y0, x1, y1 = FOUNTAINS[team]
        fcx, fcy = (x0 + x1) / 2 / K, (y0 + y1) / 2 / K
        fr = np.hypot(px_ - fcx, py_ - fcy)
        plat = fr < 14.0
        mput(plat, M_STONE[2:5], quant(np.clip(0.55 + (grain - 0.5) * 0.4, 0, 1), 3))
        mput(plat & (fr >= 12.9), [dark(c, 0.35)])
        mput(plat & (fr >= 9.0) & (fr < 10.0), [c])
        ang = np.arctan2(py_ - fcy, px_ - fcx)
        mput(plat & (fr >= 10.6) & (fr < 12.2) & (np.cos(ang * 8) > 0.55), [light(c, 0.45)])
        mput(fr < 6.4, [c, light(c, 0.4), light(c, 0.75)], quant(np.clip(1 - fr / 6.4, 0, 1), 3))

        nx, ny = NEXUS[team][0] / K, NEXUS[team][1] / K
        nr = np.maximum(np.abs(px_ - nx), np.abs(py_ - ny)) * 0.6 + np.hypot(px_ - nx, py_ - ny) * 0.4
        dais = nr < 10.0
        mput(dais, M_STONE[1:4], quant(np.clip(1 - nr / 10, 0, 1), 3))
        mput(dais & (nr >= 9.0), [M_STONE[0]])
        mput((nr >= 6.6) & (nr < 7.6), [c])

    # 墙：英雄联盟小地图那种树冠，外角磨圆，一圈深描边
    block = walls.copy()
    for dy, dx in ((1, 1), (1, -1), (-1, 1), (-1, -1)):
        lone = block & ~shift(block, dx, 0) & ~shift(block, 0, dy)
        block &= ~(lone & ~shift(lone, dx, dy))
    trees = minimap_tree_tops(230)
    img[block, :3] = trees[block]
    mput(edge(block), [M_OUTLINE])

    # 高地塔、水晶画在底图上（这张地图上没有这两样，只是样子，不会被推掉）
    out = Image.fromarray(img, "RGBA")
    for team in (0, 1):
        for kind, (x, y) in static_structures(team):
            im = icons[kind][team]
            out.alpha_composite(im, (round(x - im.width / 2), round(y - im.height / 2)))
    return np.asarray(out).copy()


# ---------------------------------------------------------------- main

def save(arr, path):
    """写一张图；像素和盘上那张一样就不写（不让同样的图换了编码的字节）。-> 写了没有。"""
    if same_as_disk(arr, path):
        return False
    Image.fromarray(arr, "RGBA").save(path, optimize=True)
    return True


def same_as_disk(arr, path):
    if not os.path.isfile(path):
        return False
    old = np.asarray(Image.open(path).convert("RGBA"))
    return old.shape == arr.shape and bool((old == arr).all())


# 小地图的图标图（src/minimap.rs 的 OWN_SHEET）
SHEET_FILE = "mm_own#sheet.png"


def paint_all():
    """[(文件, 像素)]：战场的六张、小地图底图（5v5/ 下），小地图图标图（ingame/ 下）。"""
    towers, camps = read_layout()
    bg = paint_background(towers, GAME_CAMPS)
    wall, front, wshadow = paint_walls()
    bush, bshadow = paint_bushes()
    icons = own_icons()
    out = [(os.path.join("5v5", name + ".png"), arr) for name, arr in (
        ("background_5v5", bg), ("wall_5v5", wall), ("wall_5v5_front", front), ("wall_shadow_5v5", wshadow),
        ("bush_5v5", bush), ("bush_shadow_5v5", bshadow), ("minimap_5v5_bg", paint_minimap(icons)))]
    out.append((SHEET_FILE, np.asarray(icon_sheet(icons)).copy()))
    return out, len(towers), len(camps)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", default=os.path.join(HERE, "aseprite_resources", "ingame"))
    ap.add_argument("--check", action="store_true", help="only compare with the files in --out (exit 1 if any differs)")
    ap.add_argument("--preview")
    a = ap.parse_args()
    files, n_towers, n_camps = paint_all()
    if a.check:
        bad = [f for f, arr in files if not same_as_disk(arr, os.path.join(a.out, f))]
        if bad:
            raise SystemExit(f"not as paint_rift.py paints them: {bad}")
        print(f"ok: {len(files)} files as painted")
        return
    os.makedirs(os.path.join(a.out, "5v5"), exist_ok=True)
    wrote = [f for f, arr in files if save(arr, os.path.join(a.out, f))]
    if a.preview:
        arrs = dict(files)
        comp = Image.fromarray(arrs[os.path.join("5v5", "background_5v5.png")], "RGBA")
        for name in ("wall_shadow_5v5", "bush_shadow_5v5", "bush_5v5", "wall_5v5", "wall_5v5_front"):
            comp.alpha_composite(Image.fromarray(arrs[os.path.join("5v5", name + ".png")], "RGBA"))
        comp.save(a.preview)
    print("painted", n_towers, "towers,", n_camps, "camps into", a.out, "- written:", wrote or "none (all as on disk)")


if __name__ == "__main__":
    main()
