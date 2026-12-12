#!/usr/bin/env python3
"""巨魔（特朗德尔）W 冰封领域的两张图，代码画（1x 和 PPU 2 两种密度，同一套形状），写进 league/effects/league_trundle_w。

    python -I tools/art/fx_trundle_w.py [--check]

用户 2026-12-13：「巨魔的W加速特效有点怪 能做成LOL那种感觉吗」。以前 W 是一块不透明的大冰盘挂在 w_on 上、跟着他走
（league_trundle_fx 的 w_aura），冻地那一下只有脚下一小朵冰花（w_hop）。照 League 客户端里他 W 的两个粒子系统改：
Trundle_Base_W_ground（冻地：冲击波、往外喷的冰雾、地上一圈霜边、冰面 8 秒、边上往上冒的冷雾）和
Trundle_Base_W_Speed_buff（加速：他身边往后飘的气流，那张 Trundle_W_Overdrive_buff 本身就是红的，脚下一下红光）。

  domain  冻地，8 秒（w_on 的 480 帧），画在他冻地的地方、不跟人（z -1，在人下面）：脚下一闪、一下红光，一圈冰冲击波
          往外推、冰面跟着铺开，一圈冰雾往外喷，冰面边上一圈贴地的霜刺；冰面半透明、带冰裂纹；之后边上一直往上冒
          冷雾、冰面上偶尔闪一下；最后一秒多慢慢化掉。和 League 一样冰面留在原地，人走开不跟（加速另画在他身上）。
  aura    加速，挂在 w_on 上跟着他（z -1，在他身后）：他身体两边往上飘的红色气流，左右对称（buff 的图不会随朝向翻，
          champion-data 第 6 节）。1.2 秒一循环，首尾接得上（每股气流的寿命短于一圈）。
  idle    一张空帧（特效 PPU 表从 idle / hd_idle 读密度：tools/art/fx_ppu_table.py）。

形状都在游戏像素里算（x 向右、y 向下，中心点在 0, 0，脚底在下面 GROUND），1x 每格采一次、PPU 2 每格采四次
（tools/art/unit_draw.py 的 Raster），硬边、不模糊；半透明只用几档固定的 alpha（冰面、冷雾、气流）。
大地图（league_bigmap，技能距离 1.3 倍）：冰面画的是 W 的范围，大地图上它也该大 1.3 倍（tools/kit/bigmap_params.json 里
w_r 也是乘的那类）。同一套代码按半径 52 再画一张，放进 assets/source/bigmap/effects/league（大地图 mod 开着时换上这张，
tools/kit/bigmap.py 的 curated_effects），那边的 manifest.json 记下这张原图的指纹（bigmap.effect_art_id）。代码画的，
直接按大半径画，不是把小图拉大；红色加速烟不是范围，两张一样。
--check：仓库里的两张图、那条指纹和这里画的不一样就退出 1。
"""
import argparse
import json
import math
import os
import sys
import tempfile

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import unit_draw as U  # noqa: E402

NAME = "league_trundle_w"
OUT_STEM = os.path.join(U.ROOT, "league", "effects", NAME)
BIG_DIR = os.path.join(U.ROOT, "assets", "source", "bigmap", "effects")
BIG_STEM = os.path.join(BIG_DIR, "league", NAME)
BIG_K = 1.3                     # 大地图的技能距离倍数（tools/kit/bigmap.py 的 K）
PPU = 2
G = U.G
GROUND = 11.5                   # 他脚底在中心点下面 11.5 游戏像素（体型 0.85 之后量出来 11.9，引擎的 FEET 11.5）
FLAT = 0.42                     # 地上的圆看过去是扁的：高 / 宽（league_kogmaw_burst 也是 0.42）
R0 = 40.0                       # 冰面半径，游戏像素：以前那块冰 81 宽，附加包的 w_r 40000 也是这么大
R = R0                          # 正在画的那张的半径（build 设：大地图那张是 R0 x 1.3）

# 冰的颜色，深到浅
ICE = [(20, 62, 128), (40, 112, 196), (78, 168, 236), (140, 212, 250), (206, 242, 255), (250, 254, 255)]
WHITE = (250, 254, 255)
# 红色气流（League 的加速那张图就是红的；他自己的鬃毛也是这个红）
RED = [(112, 12, 36), (176, 26, 52), (226, 52, 64), (255, 128, 108), (255, 206, 184)]

# 冻地这一下的帧：(场景里的毫秒, 显示多久)
BURST = [(0, 50), (50, 50), (100, 50), (150, 60), (210, 60), (270, 70), (340, 80), (420, 90), (510, 100), (610, 120)]
LOOP_MS, LOOP_N = 1200, 8       # 冰面留着的时候：冷雾和闪光 1.2 秒一圈，8 帧
LOOPS = 5
THAW = [(0.72, 300), (0.48, 300), (0.28, 330), (0.1, 340)]     # 化掉：冰面剩多少、显示多久；加起来正好 8 秒
TW = 300.0                      # 冲击波推到边上用的毫秒

AURA_MS, AURA_N = 1200, 12


def ease_out(x, k=2.0):
    x = min(max(x, 0.0), 1.0)
    return 1.0 - (1.0 - x) ** k


def frac(x):
    return x - math.floor(x)


class Painter:
    """一帧：形状从后往前叠。颜色存成浮点、alpha 0..1，半透明的照 straight alpha 叠（上面的 a、下面的 1 - a）"""

    def __init__(self, R_):
        self.R = R_
        self.c = np.zeros((R_.h, R_.w, 4), np.float32)

    def put(self, mask, colour, alpha=255):
        if not mask.any():
            return
        a = alpha / 255.0
        c = self.c
        if a >= 1.0:
            c[mask, :3] = colour
            c[mask, 3] = 1.0
            return
        oa = c[mask, 3]
        na = a + oa * (1.0 - a)
        w = (oa * (1.0 - a))[:, None]
        c[mask, :3] = (np.asarray(colour, np.float32) * a + c[mask, :3] * w) / np.maximum(na, 1e-6)[:, None]
        c[mask, 3] = na

    def done(self):
        out = np.zeros(self.c.shape, np.uint8)
        out[..., :3] = np.clip(np.round(self.c[..., :3]), 0, 255)
        out[..., 3] = np.clip(np.round(self.c[..., 3] * 255), 0, 255)
        out[out[..., 3] == 0] = 0
        return out


def ground(r, ang):
    """地上一点（离中心 r 游戏像素、角度 ang，0 朝右、正的朝镜头）在图上的位置"""
    return r * math.cos(ang), GROUND + r * math.sin(ang) * FLAT


# --------------------------------------------------------------------------------------------- 冰面
# 冰块：League 那张冰面图（Trundle_W_Ground）边上是一圈鼓起来的冰块，里面一圈小一点的，中间平。
# 这里撒点（地面坐标），每个点一块冰；外圈 16 块、里圈 8 块、中间 1 块
def _seeds():
    pts = [(0.0, 0.0)]
    for n, rr, turn in ((8, 17.0, 0.3), (16, 31.0, 0.05)):
        for i in range(n):
            a = 2 * math.pi * (i + turn) / n + 0.12 * math.sin(i * 2.7 + rr)
            r = rr + 1.6 * math.sin(i * 1.9 + n)
            pts.append((r * math.cos(a), r * math.sin(a)))
    return np.array(pts, np.float32)


SEEDS = _seeds()
LIGHT = (-0.45, -0.89)          # 光从左上来：冰块朝左上的边亮、朝右下的边暗
# 中心砸出去的裂：地面上的角度（度），按半径的比例多长（朝上朝下的不要：压扁之后太短，看着像个字）
STAR = [(0, 0.3), (52, 0.24), (128, 0.26), (180, 0.31), (232, 0.25), (308, 0.23)]


def floor(P, r, fade=1.0, cracks=1.0):
    """冰面：半透明的底（中间透一点），冰块之间的深色缝，冰块朝光的边亮、背光的边暗，中心几道白裂，最外一圈亮边"""
    if r < 1.0:
        return
    Rg = P.R
    m, u, v = U.ellipse(Rg, 0.0, GROUND, r, r * FLAT)
    rho = np.sqrt(u * u + v * v)
    P.put(m & (rho < 0.52), ICE[4], 165 * fade)
    P.put(m & (rho >= 0.52) & (rho < 0.94), ICE[3], 200 * fade)
    P.put(m & (rho >= 0.94), WHITE, 238 * fade)
    if cracks <= 0:
        return
    # 每格离最近、第二近的点多远；缝是两个差不多远的地方（缝在图上量，1x 一格宽）
    k = r / R0
    sx, sy = SEEDS[:, 0] * k, GROUND + SEEDS[:, 1] * k * FLAT
    dx, dy = Rg.X[..., None] - sx, Rg.Y[..., None] - sy
    d = np.sqrt(dx * dx + dy * dy)
    order = np.argsort(d, axis=-1)
    d1 = np.take_along_axis(d, order[..., :1], -1)[..., 0]
    d2 = np.take_along_axis(d, order[..., 1:2], -1)[..., 0]
    near = order[..., 0]
    gap = (d2 - d1) < 0.95
    edge = (d2 - d1) < 2.6
    # 这一格在它那块冰的哪边：朝光（左上）还是背光
    ox = np.take_along_axis(dx, order[..., :1], -1)[..., 0]
    oy = np.take_along_axis(dy, order[..., :1], -1)[..., 0]
    lit = (ox * LIGHT[0] + oy * LIGHT[1]) > 0
    inner = m & (rho < 0.92)
    blocks = inner & (near > 0)             # 中间那块（0 号点）不画边，留平的
    P.put(blocks & edge & ~gap & lit, WHITE, 215 * fade * cracks)
    P.put(blocks & edge & ~gap & ~lit, ICE[2], 205 * fade * cracks)
    P.put(inner & gap, ICE[1], 205 * fade * cracks)
    # 中心砸出去的几道白裂
    for deg, ln in STAR:
        a = math.radians(deg)
        mid, tip = ground(r * ln * 0.5, a + 0.12), ground(r * ln, a)
        line = U.capsule(Rg, (0.0, GROUND), mid, 0.5, 0.42) | U.capsule(Rg, mid, tip, 0.42, 0.3)
        P.put(line & m, WHITE, 230 * fade * cracks)


def fringe(P, r, scale=1.0, fade=1.0):
    """冰面边上一圈贴地的霜刺（League 的 Trundle_W_Nova_Snow_Edge），刺朝外，白色的脊"""
    if r < 4.0 or scale <= 0:
        return
    Rg = P.R
    K = 30
    lens = (0.11, 0.17, 0.08, 0.21, 0.13, 0.09, 0.15, 0.19, 0.1, 0.14)
    for j in range(K):
        a = 2 * math.pi * (j + 0.31 * math.sin(j * 1.3)) / K
        ln = lens[j % len(lens)] * R * scale
        half = math.pi / K * 0.8
        r0 = r * 0.93
        b1, tip, b2 = ground(r0, a - half), ground(r0 + ln, a), ground(r0, a + half)
        body = U.polygon(Rg, [b1, tip, b2])
        P.put(body, ICE[3], 222 * fade)
        mid = ground(r0 + ln * 0.15, a)
        P.put(U.capsule(Rg, mid, tip, 0.42, 0.2), WHITE, 240 * fade)


def wave(P, t):
    """冲击波：一圈白边往外推，内侧浅蓝，推到边上之后细一下就没了"""
    if t >= 345:
        return
    Rg = P.R
    rw = 4.0 + (R + 1.5 - 4.0) * ease_out(t / TW)
    w = 3.0 - 1.6 * min(t / TW, 1.0)
    if t > TW:
        w = 1.0
    outer, u, v = U.ellipse(Rg, 0.0, GROUND, rw, rw * FLAT)
    mid, _, _ = U.ellipse(Rg, 0.0, GROUND, max(rw - w * 0.5, 0.1), max(rw - w * 0.5, 0.1) * FLAT)
    inner, _, _ = U.ellipse(Rg, 0.0, GROUND, max(rw - w, 0.1), max(rw - w, 0.1) * FLAT)
    al = 255 if t <= TW else 170
    P.put(mid & ~inner, ICE[3], al * 0.9)
    P.put(outer & ~mid, WHITE, al)


def flash(P, t):
    """脚下一闪（冻地那一下）：白色的扁圆和一个十字星"""
    if t >= 110:
        return
    Rg = P.R
    k = t / 110.0
    rx = 6.0 + 5.0 * k
    P.put(U.ellipse(Rg, 0.0, GROUND, rx + 1.6, (rx + 1.6) * FLAT)[0], ICE[3], 230 * (1 - 0.5 * k))
    P.put(U.ellipse(Rg, 0.0, GROUND, rx, rx * FLAT)[0], WHITE, 255 if k < 0.5 else 200)
    arm = 10.0 - 4.0 * k
    P.put(U.capsule(Rg, (0.0, GROUND - arm), (0.0, GROUND + arm * 0.45), 0.6, 0.6), WHITE, 255)
    P.put(U.capsule(Rg, (-arm * 1.3, GROUND), (arm * 1.3, GROUND), 0.5, 0.5), WHITE, 255)


# 往外冲的冰雾（League 的 push_out：一圈雾从中间往外喷）：角度（度，0 朝右、90 朝镜头）、远近、长短、粗细
STREAKS = [(6, 1.0, 1.0, 1.0), (31, 0.94, 0.8, 0.9), (55, 1.03, 1.15, 1.1), (80, 0.97, 0.9, 1.0),
           (104, 1.0, 1.1, 0.9), (129, 0.93, 0.85, 1.1), (153, 1.04, 1.0, 1.0), (178, 0.96, 1.2, 0.95),
           (203, 1.0, 0.9, 1.05), (228, 0.95, 1.05, 0.9), (252, 1.02, 0.85, 1.1), (277, 0.97, 1.1, 1.0),
           (301, 1.0, 0.95, 0.9), (326, 0.94, 1.15, 1.05)]


def streaks(P, t):
    if t >= 660:
        return
    Rg = P.R
    out = []
    for deg, far, lf, wf in STREAKS:
        a = math.radians(deg)
        head = (6.0 + (R - 6.0) * (1.0 - math.exp(-t / 110.0))) * far
        ln = (4.0 + 11.0 * math.sin(math.pi * min(1.0, t / 520.0))) * lf * R / R0
        rh = 1.75 * wf * (1.0 if t < 300 else max(0.25, 1.0 - (t - 300) / 420.0))
        lift = 1.0 + 4.5 * t / 600.0
        hx, hy = ground(head, a)
        tx, ty = ground(max(head - ln, 1.0), a)
        hy -= lift
        ty -= lift * 0.6
        al = 235 if t < 420 else (185 if t < 520 else 125)
        out.append((math.sin(a), (tx, ty), (hx, hy), rh, al))
    for _, tail, head, rh, al in sorted(out, key=lambda o: o[0]):
        under = U.capsule(Rg, (tail[0], tail[1] + 0.7), (head[0], head[1] + 0.7), 0.3, rh)
        body = U.capsule(Rg, tail, head, 0.25, rh)
        P.put(under & ~body, ICE[3], al)
        P.put(body, WHITE, al)


# 冰面留着的时候边上往上冒的冷雾（League 的 cold_smoke）：角度（度）、这一圈里的起点
MIST = [(8, 0.0), (38, 0.47), (68, 0.21), (98, 0.73), (128, 0.36), (158, 0.86), (188, 0.11), (218, 0.6),
        (248, 0.29), (278, 0.81), (308, 0.52), (338, 0.94)]
MIST_LIFE = 0.72


def mist(P, ph, fade=1.0, born=True):
    """ph：这一圈走到哪（0..1）。born 为假时（化掉的时候）只画已经冒出来的，不再冒新的"""
    Rg = P.R
    for k, (deg, start) in enumerate(MIST):
        age = frac(ph - start)
        if age >= MIST_LIFE:
            continue
        if not born and age < 0.25:
            continue
        p = age / MIST_LIFE
        a = math.radians(deg)
        bx, by = ground(R * (0.97 + 0.08 * p), a)
        sway = 1.3 * math.sin(2 * math.pi * (p * 0.9 + k * 0.37))
        top = (bx + sway, by - 3.0 - 10.0 * p)
        mid = (bx - 0.5 * sway, by - 1.5 - 5.0 * p)
        base = (bx, by - 0.5)
        w = 1.05 - 0.4 * p
        al = (110 if p < 0.15 else 170 if p < 0.6 else 105 if p < 0.85 else 60) * fade
        m = U.capsule(Rg, base, mid, 0.35 + 0.3 * w, w) | U.capsule(Rg, mid, top, w, 0.3)
        P.put(m, ICE[4], al)


# 冰面上的闪光：地面坐标（按半径的比例）和在一圈里第几帧亮
GLINTS = [(0.42, -0.35, 0), (-0.55, 0.2, 2), (0.15, 0.62, 3), (-0.2, -0.6, 5), (0.68, 0.25, 6), (-0.75, -0.1, 4)]


def glints(P, frame_i, fade=1.0):
    Rg = P.R
    for gx, gz, at in GLINTS:
        x, y = gx * R, GROUND + gz * R * FLAT
        if frame_i == at:
            P.put(U.capsule(Rg, (x - 1.6, y), (x + 1.6, y), 0.42), WHITE, 255 * fade)
            P.put(U.capsule(Rg, (x, y - 1.6), (x, y + 1.6), 0.42), WHITE, 255 * fade)
        elif frame_i == (at + 1) % LOOP_N:
            P.put(U.ellipse(Rg, x, y, 0.55, 0.55)[0], WHITE, 230 * fade)


def domain_frame(Rg, kind, i):
    """冻地的一帧。kind: "burst"（i 是 BURST 的第几帧）、"loop"（一圈里的第几帧）、"thaw"（化掉的第几帧）"""
    P = Painter(Rg)
    if kind == "burst":
        t = BURST[i][0]
        r = min(R, max(0.0, 4.0 + (R + 1.5 - 4.0) * ease_out(t / TW) - 1.5)) if t < TW else R
        floor(P, r, cracks=min(1.0, t / 150.0) if t < 150 else 1.0)
        fringe(P, r, scale=(0.0 if t < 200 else 1.0 + 0.4 * math.sin(math.pi * min(1.0, (t - 200) / 380.0))))
        wave(P, t)
        flash(P, t)
        streaks(P, t)
        if t >= 420:
            mist(P, (t - 420) / LOOP_MS - 0.9)
    elif kind == "loop":
        floor(P, R)
        fringe(P, R)
        glints(P, i)
        mist(P, i / LOOP_N)
    else:
        f = THAW[i][0]
        floor(P, R, fade=f, cracks=f)
        fringe(P, R, scale=0.35 + 0.65 * f, fade=min(1.0, f + 0.2))
        glints(P, (i * 3) % LOOP_N, fade=f)
        mist(P, 1.0 + i * 0.25, fade=min(1.0, f + 0.3), born=False)
    return P.done()


# --------------------------------------------------------------------------------------------- 加速气流
# 一团加速红烟（League 的 Trundle_W_Overdrive_buff 就是一团往上窜的红烟，形状像个 "^"，半透明；League 里它从
# 他腿边到腰那么高的地方冒出来）：哪边（-1 左、1 右）、从哪冒出来（中心点算，游戏像素）、一圈里的起点、往上窜多高、
# 多大。左右位置对称、起点错开，同一边的三团各差三分之一圈
PLUMES = [(-1, -24.0, 9.0, 0.000, 10.0, 1.4), (-1, -28.0, 2.0, 0.333, 9.0, 1.3), (-1, -23.0, -5.0, 0.667, 8.0, 1.15),
          (1, 24.0, 9.0, 0.167, 10.0, 1.4), (1, 28.0, 2.0, 0.500, 9.0, 1.3), (1, 23.0, -5.0, 0.833, 8.0, 1.15)]
PLUME_LIFE = 0.55               # 一团从冒出来到散掉，占一圈的多少（短于一圈，首尾才接得上）
# 往上蹿的火星：哪边、离中心多远、从多高开始、一圈里的起点
SPARKS = [(-1, 20.0, 8.0, 0.1), (1, 21.0, 7.0, 0.35), (-1, 27.0, -2.0, 0.6), (1, 27.0, -1.0, 0.85)]


def plume(P, side, x0, y0, p, rise, size):
    """一团 "^" 形红烟，竖着拉长：p 是它走到哪（0..1），一边往上窜一边变大、变淡。外侧那条腿长一点、往外甩，
    像被风往后带；外面一圈淡的，中间红，顶上最亮"""
    Rg = P.R
    e = ease_out(p, 1.7)
    x, y = x0 + side * 1.5 * e, y0 - rise * e
    s = size * (0.75 + 0.55 * p)
    wob = 0.4 * math.sin(2 * math.pi * (p * 1.5 + x0 * 0.1))
    apex = (x - side * 0.2 * s, y - 4.0 * s)
    inner = (x - side * 1.4 * s + wob * 0.4, y + 3.0 * s)
    knee = (x + side * 1.2 * s, y + 0.2 * s)
    outer = (x + side * 2.4 * s, y + 3.6 * s + wob)
    al = 0.45 if p < 0.12 else (1.0 if p < 0.55 else (0.7 if p < 0.78 else 0.4))
    legs = [(apex, inner, 1.0 * s, 0.3 * s), (apex, knee, 1.0 * s, 0.75 * s), (knee, outer, 0.75 * s, 0.3 * s)]
    halo, body, core = Rg.none(), Rg.none(), Rg.none()
    for a, b, ra, rb in legs:
        halo |= U.capsule(Rg, a, b, ra + 0.6, rb + 0.5)
        body |= U.capsule(Rg, a, b, ra, max(rb, 0.25))
        core |= U.capsule(Rg, a, b, ra * 0.45, rb * 0.3)
    P.put(halo, RED[2], 125 * al)
    P.put(body, RED[2], 215 * al)
    P.put(core & body, RED[3], 235 * al)
    P.put(U.ellipse(Rg, apex[0], apex[1] + 0.4 * s, 0.5 * s, 0.6 * s)[0] & body, RED[4], 250 * al)


def aura_frame(Rg, i):
    P = Painter(Rg)
    ph = i / AURA_N
    for side, x0, y0, start, rise, size in PLUMES:
        age = frac(ph - start)
        if age < PLUME_LIFE:
            plume(P, side, x0, y0, age / PLUME_LIFE, rise, size)
    for side, x, y0, start in SPARKS:
        age = frac(ph - start)
        if age < 0.4:
            k = age / 0.4
            P.put(U.ellipse(Rg, side * (x + 1.0 * k), y0 - 16.0 * k, 0.55, 0.55)[0], RED[4] if k < 0.6 else RED[3],
                  255 if k < 0.6 else 180)
    return P.done()


# --------------------------------------------------------------------------------------------- 出图
def inside(f, what):
    """画布四边一格都不能有东西：碰到边说明画布不够大、画面被切掉了"""
    if f[0, :, 3].any() or f[-1, :, 3].any() or f[:, 0, 3].any() or f[:, -1, 3].any():
        raise SystemExit(f"{what}: 碰到画布边了，Raster 放大一点")
    return f


def pair(a, Ra, b, Rb, what):
    """U.frame_pair，再看一眼裁出来的：奇数宽高（不空、没被画布边截短），密的正好是 1x 的 PPU 倍"""
    p1, pd = U.frame_pair(a, Ra, b, Rb)
    odd = p1.shape[0] % 2 == 1 and p1.shape[1] % 2 == 1          # 奇数宽高，中心点才在正中间
    if not odd or pd.shape[:2] != (p1.shape[0] * PPU, p1.shape[1] * PPU):
        raise SystemExit(f"{what}: 裁出来 {p1.shape[:2]} / {pd.shape[:2]}，画布不够或者上下不对称")
    return p1, pd


def build(k=1.0):
    """k：冰面半径的倍数（大地图那张 BIG_K）。加速烟两张一样"""
    global R
    R = R0 * k
    # 画布上下要一样高：frame_pair 按中心点上下对称地裁（半径 40：宽 52、上下各 34）
    half, ud = int(R * 1.3), max(34, int(GROUND + R * 0.53) + 2)
    rasters = [U.Raster(1, half=half, up=ud, down=ud), U.Raster(PPU, half=half, up=ud, down=ud)]
    plan = [("burst", i, ms) for i, (_, ms) in enumerate(BURST)]
    plan += [("loop", i, LOOP_MS // LOOP_N) for _ in range(LOOPS) for i in range(LOOP_N)]
    plan += [("thaw", i, ms) for i, (_, ms) in enumerate(THAW)]
    drawn = {}
    domain, hd_domain = [], []
    for kind, i, ms in plan:
        if (kind, i) not in drawn:
            a = inside(domain_frame(rasters[0], kind, i), f"domain {kind} {i}")
            b = inside(domain_frame(rasters[1], kind, i), f"hd_domain {kind} {i}")
            drawn[(kind, i)] = pair(a, rasters[0], b, rasters[1], f"domain {kind} {i}")
        p1, pd = drawn[(kind, i)]
        domain.append((p1, ms))
        hd_domain.append((pd, ms))
    ra = [U.Raster(1, half=40, up=40, down=40), U.Raster(PPU, half=40, up=40, down=40)]
    aura, hd_aura = [], []
    for i in range(AURA_N):
        a, b = inside(aura_frame(ra[0], i), f"aura {i}"), inside(aura_frame(ra[1], i), f"hd_aura {i}")
        p1, pd = pair(a, ra[0], b, ra[1], f"aura {i}")
        aura.append((p1, AURA_MS // AURA_N))
        hd_aura.append((pd, AURA_MS // AURA_N))
    blank1, blankd = np.zeros((3, 3, 4), np.uint8), np.zeros((3 * PPU, 3 * PPU, 4), np.uint8)
    return {"idle": [(blank1, 100)], "domain": domain, "aura": aura,
            "hd_idle": [(blankd, 100)], "hd_domain": hd_domain, "hd_aura": hd_aura}


def same_sheet(stem, tags):
    """仓库里的 stem 和 tags 写出来的一样吗"""
    tmp = os.path.join(tempfile.mkdtemp(prefix="fx_"), NAME)
    G.write_sheet(tmp, tags, share=True)
    if not (os.path.exists(G.lp(stem + "#sheet.png")) and os.path.exists(G.lp(stem + "#anim.fanim"))):
        return False
    (a, b), (c, d) = U.read_sheet(stem), U.read_sheet(tmp)
    return b == d and a.shape == c.shape and bool((a == c).all())


def art_id():
    """大地图 mod 认原图用的指纹（帧的像素和时长，和图集怎么排无关）"""
    sys.path.insert(0, os.path.join(U.ROOT, "tools", "kit"))
    import bigmap
    from pathlib import Path
    return bigmap.effect_art_id(Path(G.lp(os.path.dirname(OUT_STEM))), NAME)


def manifest_path():
    return G.lp(os.path.join(BIG_DIR, "manifest.json"))


def write(tags, big, check):
    if check:
        ok = {NAME: same_sheet(OUT_STEM, tags), "bigmap/" + NAME: same_sheet(BIG_STEM, big)}
        man = json.load(open(manifest_path(), encoding="utf-8"))
        ok["bigmap manifest"] = man.get("league", {}).get(NAME) == art_id()
        for k, v in ok.items():
            print(f"{k}:", "up to date" if v else "stale")
        sys.exit(0 if all(ok.values()) else 1)
    for stem, t in ((OUT_STEM, tags), (BIG_STEM, big)):
        w, h = G.write_sheet(stem, t, share=True)
        print("wrote %s#sheet.png (%d x %d) and #anim.fanim: %s" % (
            os.path.relpath(stem, U.ROOT), w, h,
            ", ".join("%s %d frames %.2f s" % (k, len(fr), sum(ms for _, ms in fr) / 1000.0) for k, fr in t.items())))
    # 大地图那边的 manifest：照原样的格式（两格缩进、键排好序、文件原来是 CRLF 就还是 CRLF）
    path = manifest_path()
    raw = open(path, "rb").read()
    man = json.loads(raw)
    man.setdefault("league", {})[NAME] = art_id()
    text = json.dumps(man, indent=2, sort_keys=True, ensure_ascii=False) + "\n"
    if b"\r\n" in raw:
        text = text.replace("\n", "\r\n")
    open(path, "wb").write(text.encode("utf-8"))
    print("bigmap manifest: league/%s = %s" % (NAME, man["league"][NAME][:16]))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    a = ap.parse_args()
    write(build(), build(BIG_K), a.check)


if __name__ == "__main__":
    main()
