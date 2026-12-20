"""Thor's hammer, thunder and four vocal edits. Preserve layer order for the seeded room tails."""

import numpy as np
import soundfile as sf
from scipy import signal

R = 44100
prefix = "ragnarok_thor_"


def render(inputs, frames, save):
    rng = np.random.default_rng(1612)

    def sample(key):
        return sf.read(inputs / (key + ".wav"))[0]

    def n(t):
        return round(t * R)

    def crop(x, t, fade=0.025):
        x = x[: n(t)].copy()
        nt = min(n(fade), len(x) // 2)
        x[-nt:] *= np.cos(np.linspace(0, np.pi / 2, nt)) ** 2
        return x

    def filt(x, lo, hi):
        return signal.sosfilt(signal.butter(2, [lo, hi], fs=R, btype="bandpass", output="sos"), x)

    def norm(x):
        return x / max(np.max(abs(x)), 0.0001)

    def mix(t, *layers):
        y = np.zeros(n(t))
        for off, x in layers:
            start = n(off)
            end = min(start + len(x), len(y))
            if end > start:
                y[start:end] += x[: end - start]
        return y

    def a(k, vol=1, rate=1, at=0, hi=15500, lo=55, span=4, rev=False):
        """Pitch by playback rate, filter in Hz, then place the layer at an offset in seconds."""
        x = sample(k)
        if rev:
            x = x[::-1]
        y = signal.resample_poly(x, 100, round(rate * 100))
        y = crop(norm(filt(y, lo, hi)), span, min(0.045, span * 0.34))
        return (at, y * vol)

    def depth(x, t, wet=0.09):
        # Seeded room tail. Keep the render order fixed so every clip gets the same impulse response on rebuild.
        ir = rng.normal(size=n(t))
        u = np.arange(len(ir)) / R
        ir *= np.exp(-u * 6.6 / t) * np.minimum(1, np.maximum(0, u - 0.018) * 130)
        ir = filt(ir, 100, 4200)
        ir /= np.linalg.norm(ir)
        return x + signal.fftconvolve(x, ir)[: len(x)] * wet

    def sparks(t, offset, level, rate=1):
        # Short irregular arcs, not a continuous tone.
        arcs = []
        when = 0
        while when < t:
            width = rng.uniform(0.006, 0.036)
            x = rng.normal(size=n(width))
            e = np.exp(-np.arange(len(x)) / (len(x) * 0.21))
            y = filt(x * e, 600 * rate, 8000 * rate)
            arcs.append((when, norm(y) * rng.uniform(0.18, 0.9)))
            when += rng.uniform(0.005, 0.065)
        return (offset, level * norm(mix(t + 0.04, *arcs)))

    def design(k, vol, tail, wet, *layers):
        k = "sfx_" + k
        t = frames[prefix + k] / R
        y = mix(t, *layers)
        y = depth(filt(y, 39, 13700), tail, wet)
        if k in ("sfx_skill_slam", "sfx_ult_impact"):
            y *= np.exp(-np.maximum(np.arange(len(y)) / R - 0.195, 0) * (2.45 if k == "sfx_skill_slam" else 1.98))
        y = crop(norm(np.tanh(norm(y) * 1.48)) * vol, t, min(0.15, t * 0.24))
        y[:60] *= np.linspace(0, 1, 60)
        save(prefix + k, y)

    # Autoattack and gauntlet raise use the same windup.
    design(
        "attack_swing_2",
        0.56,
        0.26,
        0.10,
        a("Swish_4", 0.68, 0.53, 0, 2000),
        a("Classic_Swish_2", 0.44, 0.57, 0.009, 3750),
        a("armor-light", 0.37, 0.81, 0.018, 5300),
        a("cloth-heavy", 0.27, 0.67, 0.039, 1190),
    )
    design(
        "attack_hit_1",
        0.69,
        0.40,
        0.17,
        a("metal_slam_01", 0.63, 0.86, 0.025, 3400),
        a("bfh1_hit_06", 0.89, 0.75, 0.029, 3100),
        a("metal_hit_01", 0.53, 0.65, 0.028, 6000),
        a("impactSoft_heavy_001", 0.51, 0.82, 0.042, 260),
        a("bfh1_rock_falling_01", 0.095, 1.47, 0.049, 3200),
    )
    design(
        "attack_hit_2",
        0.61,
        0.25,
        0.15,
        a("bfh1_hit_08", 0.73, 0.72, 0.002),
        a("metal_sheet_01", 0.36, 0.82, 0.01, 5500),
        a("chainmail1", 0.22, 0.99, 0.015, 4650),
        a("impactPunch_medium_000", 0.46, 0.82, 0.017, 365),
        sparks(0.075, 0.018, 0.12),
    )
    design(
        "attack_hit_3",
        0.63,
        0.37,
        0.22,
        a("bfh1_hit_01", 0.8, 0.83, 0, 6200),
        a("wood_breaking_01", 0.52, 0.68, 0.001, 5900),
        a("bfh1_rock_breaking_01", 0.29, 0.84, 0.065, 4000),
        a("bfh1_hit_02", 0.52, 0.78, 0.005, 470),
    )
    design(
        "body_fall",
        0.49,
        0.28,
        0.12,
        a("cloth-heavy", 0.56, 0.66, 0, 1100),
        a("bfh1_hit_02", 0.63, 0.85, 0.024, 660),
        a("chainmail2", 0.54, 0.78, 0.088, 4000),
        a("bfh1_rock_falling_01", 0.23, 1.58, 0.092, 1600),
    )
    design(
        "skill2_catch",
        0.67,
        0.21,
        0.12,
        a("metal_hit_01", 0.67, 0.77, 0.0, 6100),
        a("bfh1_hit_03", 0.69, 0.85, 0.004, 1600),
        a("bfh1_metal_hit_01", 0.57, 0.84, 0.035, 6100),
        a("armor-light", 0.25, 1.27, 0.03, 5600),
    )
    design(
        "awakening",
        0.48,
        0.54,
        0.15,
        a("metal_hit_03", 0.40, 0.6, 0, 4700),
        a("bfh1_wood_breaking_03", 0.33, 0.73),
        a("458015", 0.32, 1.5, 0.02, 950, 49, 0.8),
        a("bfh1_glass_breaking_03", 0.18, 0.95, 0.115, 6800),
        sparks(0.25, 0.018, 0.26),
        sparks(0.31, 0.286, 0.15, 0.92),
        a("impactSoft_heavy_002", 0.6, 0.78, 0.005, 260),
        a("impactSoft_heavy_001", 0.43, 0.82, 0.149, 280),
    )
    design(
        "skill_charge",
        0.54,
        0.33,
        0.12,
        a("Swish_6", 0.53, 0.34, 0.018, 1850, 40, 0.45, True),
        a("chainmail1", 0.32, 0.73, 0, 5200),
        a("729539", 0.42, 1.63, 0, 530, 55, 0.42, True),
        sparks(0.21, 0.17, 0.32),
        a("Classic_Swish_3", 0.47, 0.53, 0.285, 2400),
    )
    design(
        "skill_slam",
        0.66,
        0.66,
        0.2,
        a("metal_slam_01", 0.64, 0.69, 0, 2600),
        a("327986", 0.8, 1.19, 0.014, 6800, 45, 1.06),
        a("impactSoft_heavy_002", 0.6, 0.76, 0.02, 180),
        a("bfh1_rock_breaking_03", 0.18, 0.57, 0.083, 3300),
        sparks(0.18, 0.036, 0.2),
    )
    # Throw, pass, turn and catch happen in quick succession.
    design(
        "skill2_throw",
        0.63,
        0.29,
        0.11,
        a("Classic_Swish_3", 0.73, 0.53, 0, 3800),
        a("Swish_3", 0.5, 0.47, 0.016, 1400),
        a("metal_hit_03", 0.22, 0.71, 0.026, 4300),
        a("cloth", 0.24, 0.76, 0.008, 1200),
        sparks(0.115, 0.067, 0.10),
    )
    design(
        "skill2_return",
        0.59,
        0.3,
        0.14,
        a("Swish_1", 0.61, 0.61, 0, 2100, 65, 0.22, True),
        a("Whistle_2", 0.28, 0.8, 0.03, 5300, 120, 0.29, True),
        a("Swish_4", 0.45, 0.69, 0.127, 3400),
        sparks(0.13, 0.047, 0.13),
    )
    design(
        "ult_charge",
        0.47,
        0.55,
        0.18,
        a("458015", 0.28, 1.22, 0, 440, 55, 1.06),
        a("cloth-heavy", 0.55, 0.62, 0.014, 1300),
        a("Swish_4", 0.59, 0.42, 0.02, 1750, 40, 0.39, True),
        a("chainmail2", 0.16, 0.71, 0.108, 4300),
        sparks(0.21, 0.063, 0.12),
    )
    design(
        "ult_slam",
        0.68,
        0.52,
        0.2,
        a("metal_slam_01", 0.76, 0.53, 0.007, 3500),
        a("metal_hit_01", 0.48, 0.55, 0.007, 7600),
        a("bfh1_hit_06", 0.64, 0.62, 0.001, 2900),
        a("Swish_6", 0.41, 0.38, 0, 1800),
        a("impactSoft_heavy_001", 0.65, 0.83, 0.023, 230),
        a("bfh1_breaking_01", 0.23, 1.27, 0.045, 2400),
    )
    design(
        "ult_impact",
        0.67,
        0.91,
        0.26,
        a("729539", 0.81, 0.88, 0.037, 7100, 40, 1.55),
        a("327986", 0.54, 0.82, 0.022, 5500, 45, 1.47),
        a("wood_breaking_01", 0.59, 0.61, 0.001, 6600),
        a("bfh1_rock_falling_01", 0.27, 0.62, 0.092, 2800),
        a("bfh1_rock_breaking_03", 0.18, 0.6, 0.21, 3400),
        sparks(0.215, 0.017, 0.23),
    )
    pos = 0
    x1, x2 = [sf.read(inputs / (k + ".wav"))[0] for k in ["Kim_Vocal_2", "UVR-MDX-NET-Voc_FT"]]
    for k in ["wake", "sleepy", "address", "praise"]:
        key = "vo_" + k
        size = frames[prefix + key]
        y = (0.4 * x1 + 0.6 * x2)[pos : pos + size]
        pos += size + n(0.2)
        y = filt(y, 77, 10800)
        if k == "address":
            y[: n(0.405)] = 0
            y[n(0.405) : n(0.445)] *= np.linspace(0, 1, n(0.445) - n(0.405))
        y = np.tanh(y * 1.24)
        y *= min(0.81 / max(abs(y)), 0.132 / np.std(y))
        if k == "wake":
            y = 0.83 * norm(np.tanh(1.6 * y))
        y[:450] *= np.linspace(0, 1, 450)
        save(prefix + key, crop(y, size / R, 0.035))
