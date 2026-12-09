#!/usr/bin/env python3
"""League's Friend of the Forest (森林之友) pixel-art effects for addons/league_ivern (0.4.0).

    python tools/art/fx_ivern_grove.py              # writes addons/league_ivern/effects/league_ivern_grove#sheet.png / #anim.fanim
    python tools/art/fx_ivern_grove.py --check      # (tests) verifies the sheet matches this script
    python tools/art/fx_ivern_grove.py --preview P  # saves a 4x contact sheet to P for visual review

Tags (1x game pixels, odd dimensions, centre placed on the unit / ground point; soles sit 11 px below centre,
matching tools/art/import_ivern_fx.py SOLES = (0, 11)):
  * grove_1 / grove_2 / grove_3  - growing grove around a camp (1/3, 2/3, ~90% emerald vine ring + sprouts & shrubs)
  * grove_ready                  - mature grove (full glowing golden-emerald ring, lush bushes, blooming flowers & sparkles)
  * channel                      - gentle emerald nature aura under Ivern while he crouches to plant a grove
  * plant                        - one-shot leaf & seed ripple when a grove takes root
  * free                         - one-shot blooming golden-green liberation burst & rising forest petals/wisps
  * smite                        - one-shot radiant golden-emerald Smite pillar + blossom ring for instant liberation
  * gift_red / gift_blue / gift_green - hovering Lv5+ Forest Gift buff-sharing orbs waiting for an ally
"""
import argparse
import json
import math
import os
import sys

import numpy as np
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
OUT = os.path.join(ROOT, "addons", "league_ivern", "effects", "league_ivern_grove")
sys.path.insert(0, os.path.join(ROOT, ".claude", "skills", "tfm2-hero-mod", "scripts"))

SOLES_Y = 11  # ground soles offset below frame centre (import_ivern_fx.py SOLES)

# Palette sampled from league_ivern_big's w_brush & e_burst so the grove matches Ivern's existing VFX.
DARK_OUT = (24, 62, 18, 255)
DEEP_GREEN = (40, 102, 26, 255)
MID_GREEN = (62, 138, 30, 255)
BRIGHT_GREEN = (124, 200, 40, 255)
LIME_HI = (200, 240, 74, 255)
MOSS_TRACK = (38, 92, 34, 155)
MOSS_FILL = (46, 116, 38, 56)
READY_FILL = (128, 212, 68, 78)

GOLD_DEEP = (184, 120, 26, 255)
GOLD_MID = (242, 184, 48, 255)
GOLD_HI = (255, 224, 112, 255)
CREAM = (255, 248, 200, 255)
WHITE = (255, 255, 255, 255)

BERRY = (232, 86, 68, 255)
BERRY_HI = (255, 160, 132, 255)
PETAL_PINK = (255, 168, 192, 255)
PETAL_WHITE = (255, 250, 232, 255)


def canvas(w, h):
    assert w % 2 == 1 and h % 2 == 1, f"frame must be odd-sized: {(w, h)}"
    return np.zeros((h, w, 4), np.uint8)


def put(img, x, y, col):
    h, w = img.shape[:2]
    ix, iy = int(round(x)), int(round(y))
    if 0 <= ix < w and 0 <= iy < h:
        sa = col[3] / 255.0
        if sa >= 0.999 or img[iy, ix, 3] == 0:
            img[iy, ix] = col
        else:
            da = img[iy, ix, 3] / 255.0
            oa = sa + da * (1.0 - sa)
            if oa > 0:
                for c in range(3):
                    img[iy, ix, c] = int(round((col[c] * sa + img[iy, ix, c] * da * (1.0 - sa)) / oa))
                img[iy, ix, 3] = int(round(oa * 255.0))


def blend_disc(img, cx, cy, rx, ry, col):
    h, w = img.shape[:2]
    x0 = max(0, int(math.floor(cx - rx - 1)))
    x1 = min(w - 1, int(math.ceil(cx + rx + 1)))
    y0 = max(0, int(math.floor(cy - ry - 1)))
    y1 = min(h - 1, int(math.ceil(cy + ry + 1)))
    for y in range(y0, y1 + 1):
        dy = (y - cy) / ry
        for x in range(x0, x1 + 1):
            dx = (x - cx) / rx
            if dx * dx + dy * dy <= 1.0:
                put(img, x, y, col)


def angle_norm(theta):
    """Angle in [0, 2*pi) clockwise starting from top (-pi/2)."""
    return (theta + math.pi / 2.0) % (2.0 * math.pi)


def draw_ring(img, cx, cy, rx, ry, frac, phase, ready=False):
    """Draw the ground grove ellipse: soft fill, faint full track, filled vine arc up to `frac` (0..1)."""
    h, w = img.shape[:2]
    blend_disc(img, cx, cy, rx - 1.5, ry - 1.2, READY_FILL if ready else MOSS_FILL)
    sweep = frac * 2.0 * math.pi
    for y in range(h):
        dy = (y - cy) / ry
        for x in range(w):
            dx = (x - cx) / rx
            r = math.hypot(dx, dy)
            if not (0.78 <= r <= 1.12):
                continue
            ang = angle_norm(math.atan2(y - cy, x - cx))
            filled = ready or ang <= sweep
            if not filled:
                if 0.89 <= r <= 1.03 and int(ang * 12 / math.pi) % 2 == 0:
                    put(img, x, y, MOSS_TRACK)
                continue
            if ready:
                if r > 1.05 or r < 0.81:
                    put(img, x, y, DARK_OUT)
                elif 0.81 <= r < 0.90:
                    put(img, x, y, CREAM if (phase % 2 == 0 and int(ang * 8) % 2 == 0) else GOLD_HI)
                elif 0.90 <= r < 0.99:
                    put(img, x, y, GOLD_MID if int(ang * 6 + phase) % 3 == 0 else BRIGHT_GREEN)
                else:
                    put(img, x, y, MID_GREEN)
            else:
                if r > 1.04 or r < 0.84:
                    put(img, x, y, DARK_OUT)
                elif 0.84 <= r < 0.93:
                    near_tip = (sweep - ang) < 0.35
                    put(img, x, y, CREAM if near_tip else LIME_HI)
                else:
                    put(img, x, y, BRIGHT_GREEN if int(ang * 8 + phase) % 2 == 0 else MID_GREEN)


def draw_bush_tuft(img, x, y, stage=1, flower=None):
    """Pixel-art miniature grove shrub / fern anchored at (x, y); stage 1 = sprout, 2 = leafy bush, 3 = lush blooming."""
    # Ground outline
    span = 2 if stage == 1 else 3
    for dx in range(-span, span + 1):
        put(img, x + dx, y + 1, DARK_OUT)
    # Bottom leaf row
    for dx in range(-span, span + 1):
        col = DEEP_GREEN if abs(dx) == span else (MID_GREEN if abs(dx) == span - 1 else BRIGHT_GREEN)
        put(img, x + dx, y, col)
    # Mid leaf blades
    put(img, x - 2, y - 1, DEEP_GREEN if stage == 1 else MID_GREEN)
    put(img, x - 1, y - 1, BRIGHT_GREEN)
    put(img, x, y - 1, LIME_HI)
    put(img, x + 1, y - 1, BRIGHT_GREEN)
    put(img, x + 2, y - 1, DEEP_GREEN if stage == 1 else MID_GREEN)
    if stage >= 2:
        put(img, x - 3, y - 1, DARK_OUT)
        put(img, x + 3, y - 1, DARK_OUT)
        put(img, x - 2, y - 2, MID_GREEN)
        put(img, x - 1, y - 2, LIME_HI)
        put(img, x, y - 2, BRIGHT_GREEN)
        put(img, x + 1, y - 2, LIME_HI)
        put(img, x + 2, y - 2, MID_GREEN)
        put(img, x - 1, y - 3, BRIGHT_GREEN)
        put(img, x, y - 3, LIME_HI)
        put(img, x + 1, y - 3, BRIGHT_GREEN)
    if stage >= 3:
        put(img, x - 2, y - 3, DARK_OUT)
        put(img, x + 2, y - 3, DARK_OUT)
        put(img, x, y - 4, LIME_HI)
        put(img, x - 1, y - 4, BRIGHT_GREEN)
        put(img, x + 1, y - 4, BRIGHT_GREEN)
    top_y = y - (2 if stage == 1 else (4 if stage == 2 else 5))
    if flower == "mushroom":
        put(img, x, top_y + 1, CREAM)
        put(img, x - 1, top_y, BERRY)
        put(img, x, top_y, BERRY)
        put(img, x + 1, top_y, BERRY)
        put(img, x, top_y - 1, BERRY_HI)
        put(img, x - 1, top_y, WHITE)
    elif flower == "gold":
        put(img, x, top_y, WHITE)
        put(img, x - 1, top_y, GOLD_HI)
        put(img, x + 1, top_y, GOLD_HI)
        put(img, x, top_y - 1, GOLD_HI)
        put(img, x, top_y + 1, GOLD_MID)
    elif flower == "pink":
        put(img, x, top_y, CREAM)
        put(img, x - 1, top_y, PETAL_PINK)
        put(img, x + 1, top_y, PETAL_PINK)
        put(img, x, top_y - 1, PETAL_WHITE)
        put(img, x, top_y + 1, PETAL_PINK)


def draw_sparkle(img, x, y, col=GOLD_HI, big=False):
    put(img, x, y, WHITE if big else col)
    if big:
        for dx, dy in ((-1, 0), (1, 0), (0, -1), (0, 1)):
            put(img, x + dx, y + dy, col)


def draw_leaf_petal(img, x, y, col, edge, alpha=255):
    c1 = (col[0], col[1], col[2], alpha)
    c2 = (edge[0], edge[1], edge[2], alpha)
    put(img, x, y, c1)
    put(img, x + 1, y, c1)
    put(img, x, y - 1, (WHITE[0], WHITE[1], WHITE[2], min(255, alpha)))
    put(img, x + 1, y + 1, c2)


def grove_frames(frac, ready=False):
    """4-frame looping grove ring for a given growth fraction (or mature ready state)."""
    w, h = (69, 67) if ready else (67, 63)
    cx = w // 2
    cy = h // 2 + SOLES_Y
    rx, ry = (29.5, 16.5) if ready else (28.5, 16.0)
    slots = [0.06, 0.17, 0.29, 0.41, 0.53, 0.65, 0.77, 0.89]
    flowers = ["gold", "mushroom", "pink", "gold", "pink", "mushroom", "gold", "pink"]
    tuft_stage = 3 if ready else (2 if frac >= 0.60 else 1)
    out = []
    for f in range(4):
        img = canvas(w, h)
        draw_ring(img, cx, cy, rx, ry, frac, f, ready=ready)
        items = []
        for idx, u in enumerate(slots):
            if not ready and u > frac:
                continue
            theta = u * 2.0 * math.pi - math.pi / 2.0
            tx = cx + rx * math.cos(theta)
            ty = cy + ry * math.sin(theta)
            sway = (1 if (f + idx) % 4 == 1 else (-1 if (f + idx) % 4 == 3 else 0)) * 0.4
            if ready:
                fl = flowers[idx]
            elif frac >= 0.85 and idx in (0, 3, 6):
                fl = "gold"
            elif frac >= 0.60 and idx in (1, 5):
                fl = "mushroom"
            else:
                fl = None
            items.append((ty, tx + sway, ty, tuft_stage, fl))
        items.sort(key=lambda t: t[0])
        for _, tx, ty, stg, fl in items:
            draw_bush_tuft(img, tx, ty, stage=stg, flower=fl)
        if not ready:
            tip_theta = frac * 2.0 * math.pi - math.pi / 2.0
            sx = cx + rx * math.cos(tip_theta)
            sy = cy + ry * math.sin(tip_theta) - (f % 2)
            draw_sparkle(img, sx, sy, LIME_HI if f % 2 == 0 else GOLD_HI, big=True)
            for k in range(3):
                u = (k * 0.27 + 0.1) % max(frac, 0.15)
                if u <= frac:
                    th = u * 2.0 * math.pi - math.pi / 2.0
                    fx = cx + (rx - 3.0) * math.cos(th)
                    fy = cy + (ry - 2.0) * math.sin(th) - 3 - ((f + k) % 3)
                    draw_sparkle(img, fx, fy, GOLD_HI if k % 2 else LIME_HI, big=False)
        else:
            for k in range(6):
                th = (k / 6.0) * 2.0 * math.pi + f * 0.25
                rise = ((f + k * 2) % 4) * 2.8
                fx = cx + (rx - 2.0) * math.cos(th)
                fy = cy + (ry - 2.0) * math.sin(th) - 4.0 - rise
                draw_sparkle(img, fx, fy, GOLD_HI if (k + f) % 2 == 0 else CREAM, big=(k + f) % 2 == 0)
        out.append((img, 100 if ready else 120))
    return out


def channel_frames():
    """Gentle swirling emerald nature aura under Ivern while channeling to plant a grove."""
    w, h = 45, 45
    cx, cy = w // 2, h // 2 + SOLES_Y
    rx, ry = 17.5, 9.5
    out = []
    for f in range(4):
        img = canvas(w, h)
        blend_disc(img, cx, cy, rx - 1.5, ry - 1.0, (70, 178, 52, 68))
        for deg in range(0, 360, 6):
            th = math.radians(deg)
            x = cx + rx * math.cos(th)
            y = cy + ry * math.sin(th)
            band = (deg // 30 + f) % 3
            col = LIME_HI if band == 0 else (BRIGHT_GREEN if band == 1 else MID_GREEN)
            put(img, x, y, col)
            put(img, x, y + 1, DARK_OUT)
        for k in range(3):
            th = math.radians(k * 120 + f * 30)
            sx = cx + (rx - 3.0) * math.cos(th)
            sy = cy + (ry - 2.0) * math.sin(th) - 3 - ((f + k) % 2) * 2
            draw_sparkle(img, sx, sy, GOLD_HI if k == 0 else LIME_HI, big=True)
        out.append((img, 100))
    return out


def plant_frames():
    """One-shot expanding emerald leaf & seed ripple when a grove is planted (6 frames @ 70ms)."""
    w, h = 67, 63
    cx, cy = w // 2, h // 2 + SOLES_Y
    out = []
    for f in range(6):
        img = canvas(w, h)
        t = (f + 1) / 6.0
        rx = 8.0 + 22.0 * t
        ry = 4.5 + 12.5 * t
        alpha = int(round(255 * (1.0 - 0.55 * max(0.0, t - 0.5) * 2.0)))
        ring_col = (LIME_HI[0], LIME_HI[1], LIME_HI[2], alpha)
        outer_col = (BRIGHT_GREEN[0], BRIGHT_GREEN[1], BRIGHT_GREEN[2], alpha)
        for deg in range(0, 360, 4):
            th = math.radians(deg)
            x = cx + rx * math.cos(th)
            y = cy + ry * math.sin(th)
            put(img, x, y, ring_col)
            put(img, x, y + 1, outer_col)
        for k in range(8):
            th = (k / 8.0) * 2.0 * math.pi + f * 0.12
            lx = cx + (rx + 1.0) * math.cos(th)
            ly = cy + (ry + 0.5) * math.sin(th) - math.sin(t * math.pi) * 6.5
            draw_leaf_petal(img, lx, ly, GOLD_HI if k % 2 == 0 else LIME_HI, BRIGHT_GREEN, alpha)
        out.append((img, 70))
    return out


def free_frames():
    """One-shot joyful golden-emerald liberation burst & rising forest petals/wisps (8 frames @ 75ms)."""
    w, h = 69, 81
    cx, cy = w // 2, h // 2 + SOLES_Y
    out = []
    for f in range(8):
        img = canvas(w, h)
        t = f / 7.0
        if f < 5:
            rx = 10.0 + 22.0 * (f / 4.0)
            ry = 6.0 + 12.5 * (f / 4.0)
            a = int(round(245 * (1.0 - f / 5.5)))
            for deg in range(0, 360, 4):
                th = math.radians(deg)
                x = cx + rx * math.cos(th)
                y = cy + ry * math.sin(th)
                put(img, x, y, (GOLD_HI[0], GOLD_HI[1], GOLD_HI[2], a))
                put(img, x, y + 1, (BRIGHT_GREEN[0], BRIGHT_GREEN[1], BRIGHT_GREEN[2], a))
        if f <= 3:
            r_core = 10 - f * 2
            blend_disc(img, cx, cy - 4 - f * 2, r_core + 3, (r_core + 3) * 0.65, (255, 232, 128, 195 - f * 40))
            blend_disc(img, cx, cy - 4 - f * 2, max(2, r_core), max(1.5, r_core * 0.6), (255, 255, 230, 240 - f * 45))
        # 12 crisp rising petals & leaves swirling upward as the camp is joyfully freed
        petal_alpha = [255, 255, 255, 255, 240, 210, 165, 115][f]
        for k in range(12):
            base_ang = (k / 12.0) * 2.0 * math.pi + t * 1.5
            rad = (7.0 + 22.0 * math.sin(min(1.0, t * 1.15) * math.pi * 0.5)) * (0.72 + 0.28 * (k % 2))
            px = cx + rad * math.cos(base_ang)
            py = cy + rad * 0.50 * math.sin(base_ang) - t * (24.0 + (k % 3) * 7.0)
            if k % 3 == 0:
                draw_leaf_petal(img, px, py, GOLD_HI, GOLD_MID, petal_alpha)
            elif k % 3 == 1:
                draw_leaf_petal(img, px, py, PETAL_PINK, PETAL_WHITE, petal_alpha)
            else:
                draw_leaf_petal(img, px, py, LIME_HI, BRIGHT_GREEN, petal_alpha)
            if f in (1, 2, 3, 4) and k % 3 == 0:
                draw_sparkle(img, px, py - 2, CREAM, big=True)
        out.append((img, 75))
    return out


def smite_frames():
    """One-shot golden-emerald nature Smite pillar + ground burst for instant camp liberation (7 frames @ 70ms)."""
    w, h = 61, 89
    cx, cy = w // 2, h // 2 + SOLES_Y
    out = []
    for f in range(7):
        img = canvas(w, h)
        if f <= 4:
            half_w = [2, 5, 6, 4, 2][f]
            a_edge = [235, 255, 255, 225, 175][f]
            top_y = max(2, cy - 52)
            for y in range(top_y, cy + 2):
                for dx in range(-half_w, half_w + 1):
                    ad = abs(dx)
                    if ad <= max(0, half_w - 3) and f <= 3:
                        col = (WHITE[0], WHITE[1], WHITE[2], a_edge)
                    elif ad <= max(1, half_w - 2):
                        col = (CREAM[0], CREAM[1], CREAM[2], a_edge)
                    elif ad <= max(1, half_w - 1):
                        col = (GOLD_HI[0], GOLD_HI[1], GOLD_HI[2], a_edge)
                    else:
                        col = (LIME_HI[0], LIME_HI[1], LIME_HI[2], a_edge)
                    put(img, cx + dx, y, col)
            # Impact star flare at base
            if f in (1, 2, 3):
                blend_disc(img, cx, cy, 8 + f * 2, 4.5 + f, (255, 240, 160, 200 - f * 35))
        if f >= 1:
            t = (f - 1) / 5.0
            rx = 10.0 + 18.0 * t
            ry = 6.0 + 10.0 * t
            a = int(round(250 * (1.0 - 0.65 * t)))
            for deg in range(0, 360, 5):
                th = math.radians(deg)
                x = cx + rx * math.cos(th)
                y = cy + ry * math.sin(th)
                put(img, x, y, (GOLD_HI[0], GOLD_HI[1], GOLD_HI[2], a))
                put(img, x, y + 1, (BRIGHT_GREEN[0], BRIGHT_GREEN[1], BRIGHT_GREEN[2], a))
            for k in range(8):
                th = (k / 8.0) * 2.0 * math.pi + t * 0.9
                sx = cx + (rx + 1.0) * math.cos(th)
                sy = cy + ry * math.sin(th) - t * 20.0
                draw_leaf_petal(img, sx, sy, GOLD_HI if k % 2 == 0 else LIME_HI, BRIGHT_GREEN, a)
        out.append((img, 70))
    return out


def gift_frames(core, mid, rim):
    """Hovering Lv5+ Forest Gift orb waiting on a freed buff camp for an allied champion."""
    w, h = 29, 43
    cx, cy = w // 2, h // 2 + SOLES_Y
    out = []
    bob = [0, -1, -2, -1]
    for f in range(4):
        img = canvas(w, h)
        blend_disc(img, cx, cy, 8.5, 4.5, (BRIGHT_GREEN[0], BRIGHT_GREEN[1], BRIGHT_GREEN[2], 100))
        blend_disc(img, cx, cy, 5.0, 2.5, (LIME_HI[0], LIME_HI[1], LIME_HI[2], 150))
        oy = cy - 11 + bob[f]
        blend_disc(img, cx, oy, 6.2, 6.2, (rim[0], rim[1], rim[2], 115))
        blend_disc(img, cx, oy, 4.6, 4.6, mid)
        blend_disc(img, cx, oy, 3.0, 3.0, core)
        put(img, cx - 1, oy - 1, WHITE)
        put(img, cx, oy - 1, WHITE)
        # Pulsing top glint
        draw_sparkle(img, cx, oy - 6, core, big=(f % 2 == 0))
        for k in range(2):
            th = math.radians(f * 90 + k * 180)
            lx = cx + 7.5 * math.cos(th)
            ly = oy + 3.2 * math.sin(th)
            put(img, lx, ly, LIME_HI)
            put(img, lx + 1, ly, BRIGHT_GREEN)
            put(img, lx, ly + 1, DARK_OUT)
        out.append((img, 120))
    return out


def tags():
    return {
        "grove_1": grove_frames(1.0 / 3.0, ready=False),
        "grove_2": grove_frames(2.0 / 3.0, ready=False),
        "grove_3": grove_frames(0.90, ready=False),
        "grove_ready": grove_frames(1.0, ready=True),
        "channel": channel_frames(),
        "plant": plant_frames(),
        "free": free_frames(),
        "smite": smite_frames(),
        "gift_red": gift_frames((255, 224, 150, 255), (242, 92, 54, 255), (255, 138, 72, 255)),
        "gift_blue": gift_frames((218, 250, 255, 255), (56, 168, 255, 255), (122, 220, 255, 255)),
        "gift_green": gift_frames((236, 255, 176, 255), (96, 208, 66, 255), (186, 245, 92, 255)),
    }


def save_preview(t, path):
    scale = 4
    pad = 8
    rows = []
    for name, frames in t.items():
        fw = max(a.shape[1] for a, _ in frames)
        fh = max(a.shape[0] for a, _ in frames)
        row = Image.new("RGBA", (len(frames) * (fw * scale + pad) + pad, fh * scale + pad * 2), (24, 34, 26, 255))
        for i, (arr, _) in enumerate(frames):
            im = Image.fromarray(arr, "RGBA").resize((arr.shape[1] * scale, arr.shape[0] * scale), Image.Resampling.NEAREST)
            row.paste(im, (pad + i * (fw * scale + pad), pad), im)
        rows.append(row)
    W = max(r.width for r in rows)
    H = sum(r.height for r in rows)
    sheet = Image.new("RGBA", (W, H), (24, 34, 26, 255))
    y = 0
    for r in rows:
        sheet.paste(r, (0, y))
        y += r.height
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    sheet.save(path)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--preview", help="write a 4x preview sheet PNG")
    a = ap.parse_args()
    t = tags()
    if a.preview:
        save_preview(t, a.preview)
        print("wrote preview", a.preview)
        return
    if a.check:
        anims = json.load(open(OUT + "#anim.fanim", encoding="utf-8"))["anims"]
        sheet = np.asarray(Image.open(OUT + "#sheet.png").convert("RGBA"))
        for name, frames in t.items():
            got = anims.get(name, {}).get("frames", [])
            if len(got) != len(frames):
                sys.exit(f"{name}: {len(got)} frames, want {len(frames)}: python tools/art/fx_ivern_grove.py")
            for g, (arr, ms) in zip(got, frames):
                d = g["data"]
                x, y, w, h = int(d["x"]), int(d["y"]), int(d["w"]), int(d["h"])
                if not np.array_equal(sheet[y:y + h, x:x + w], arr) or abs(g["duration"] * 1000 - ms) > 0.5:
                    sys.exit(f"{name}: the sheet is not this script's drawing: python tools/art/fx_ivern_grove.py")
        print("league_ivern_grove: up to date")
        return
    import strips
    w, h = strips.write_sheet(OUT, t, share=True)
    print(f"wrote {os.path.relpath(OUT, ROOT)}#sheet.png ({w}x{h}), tags {', '.join(f'{k}:{len(v)}' for k, v in t.items())}")


if __name__ == "__main__":
    main()
