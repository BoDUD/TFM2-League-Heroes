"""Rebuild the 413 replacements and compare their encoded bytes with the approved set."""

import argparse
import csv
import hashlib
import io
import subprocess
from concurrent.futures import ThreadPoolExecutor
from functools import lru_cache
from pathlib import Path

import numpy as np
import soundfile as sf
import thor
from scipy import signal

R = 44100
HERE = Path(__file__).resolve().parent


def n(dt):
    return round(dt * R)


def peak(x):
    return np.max(np.abs(x))


def norm(x):
    return x / (peak(x) + 1e-9)


def band(x, lo, hi):
    return signal.sosfilt(signal.butter(2, [lo, hi], fs=R, btype="bandpass", output="sos"), x)


def fade(x, attack, end):
    y = x.copy()
    a = min(n(attack), len(y) // 3)
    b = min(n(end), len(y) // 2)
    if a:
        y[:a] *= np.sin(np.linspace(0, np.pi / 2, a)) ** 2
    if b:
        y[-b:] *= np.cos(np.linspace(0, np.pi / 2, b)) ** 2
    return y


def mp(path, x):
    import imageio_ffmpeg

    subprocess.run(
        [
            imageio_ffmpeg.get_ffmpeg_exe(),
            "-loglevel",
            "error",
            "-y",
            "-f",
            "f32le",
            "-ar",
            "44100",
            "-ac",
            "1",
            "-i",
            "pipe:0",
            "-c:a",
            "libmp3lame",
            "-b:a",
            "192k",
            str(path),
        ],
        input=x.astype("<f4").tobytes(),
        check=True,
    )


def level(x, ms=0.055):
    y = band(x, 100, 14500)
    b = min(len(y), n(ms))
    e = np.r_[0, np.cumsum(y * y)]
    return np.sqrt(max(e[b:] - e[:-b]) / b + 1e-12)


def render_score(inputs, frames, save):
    @lru_cache(None)
    def raw(k):
        x = sf.read(inputs / (k + ".wav"))[0]
        if k in (
            "unsheathe",
            "edge",
            "sheath",
            "flick",
            "knock",
            "paper",
            "tear",
            "scrape",
            "draw",
            "chain",
            "belt",
            "beast",
            "roar",
            "howl",
            "growl",
            "blade2",
            "blade",
            "blaze",
            "flare",
            "grit",
            "spin",
            "snap",
            "rip",
            "cut",
        ):
            t = np.argmax(abs(x))
            x = x[max(0, t - n(0.036)) :]
        return x

    @lru_cache(800)
    def sample(key, r, lo, hi, rev):
        x = raw(key)
        y = signal.resample_poly(x[: n(1.9)], 100, r)
        if rev:
            y = y[: n(0.36)][::-1]
        return fade(norm(band(y, lo, hi)), 0.00055, 0.012)

    def sparks(L, rng):
        x = np.zeros(L)
        i = 0
        while i < L:
            w = min(L - i, int(rng.uniform(140, 920)))
            x[i : i + w] += rng.normal(size=w) * np.exp(-np.arange(w) * 5 / w) * rng.uniform(0.24, 1)
            i += int(rng.uniform(350, 2050))
        return norm(band(x, 800, 9150))

    def rumble(L, rng, f, kind):
        t = np.arange(L) / R
        if kind == "veil":
            x = band(rng.normal(size=L), 80, f * 9) * np.sin(np.pi * np.arange(L) / L) ** 1.4
        if kind == "pulse":
            x = (
                band(rng.normal(size=L), 55, 720)
                * (0.6 + 0.4 * np.sin(2 * np.pi * (16 * t + 20 * t * t)))
                * np.exp(-t * 2)
            )
        if kind == "low":
            x = (
                np.sin(2 * np.pi * (f * t + 2.15 * (1 - np.exp(-35 * t))))
                + 0.22 * band(rng.normal(size=L), 55, 550)
            ) * np.exp(-t * 18)
        return norm(x)

    def layer(spec, L, rng):
        # source, playback %, mix %, milliseconds, lowpass, highpass
        fields = spec.split(":")
        s = fields[0]
        params = [100, 100, 0, 14500, 53]
        for i, v in enumerate(fields[1:]):
            if v:
                params[i] = int(v)
        rate, gain, ms, hi, lo = params
        off = n(ms * 0.001)
        assert off < L, (spec, L)
        m = L - off
        key = s.lstrip("~")
        rev = key != s
        if key == "zap":
            x = sparks(m, rng)
        elif key in ("pulse", "low", "veil"):
            x = rumble(m, rng, rate, key)
        else:
            x = sample(key, rate, lo, hi, rev)
            if rev and len(x) > m:
                x = x[-m:]
            if peak(x[:m]) < 0.075:
                center = np.argmax(abs(x))
                x = x[max(0, center - m // 3) :]
        return off, x[:m] * gain / 100

    def render(k, spec, wet):
        L = frames[k]
        srng = np.random.default_rng(int(hashlib.sha256(k.encode()).hexdigest()[:8], 16))
        mix = np.zeros(L)
        for s in spec.split():
            off, y = layer(s, L, srng)
            mix[off : off + len(y)] += y
        # Diffuse early reflections with no individual echo.
        dt = np.arange(min(L, n(0.39))) / R
        ir = band(srng.normal(size=len(dt)), 100, 4200) * np.exp(-dt * 20) * np.clip((dt - 0.007) * 230, 0, 1)
        ir /= np.linalg.norm(ir)
        mix += wet * signal.fftconvolve(mix, ir)[:L]
        mix = fade(np.tanh(1.5 * norm(band(mix, 44, 14700))), 0.0012, min(0.115, 0.24 * L / R))
        # Match short-term energy without extreme spikes. Keep swishes beneath hits.
        key = k.split("_", 3)[3]
        target = 0.193
        if key in (
            "body_drop",
            "fall",
            "body_fall",
            "shield_land",
            "club_drop",
            "trident_drop",
            "staff_land",
            "sword_drop",
            "spear_fall",
        ):
            target = 0.133
        elif any(
            s in key
            for s in (
                "load",
                "guard",
                "charge",
                "form",
                "focus",
                "eyes",
                "ready",
                "show",
                "strain",
                "breath",
                "end",
                "fade",
                "zone",
                "veil",
                "tension",
                "step",
                "revert",
                "field",
                "prediction",
                "dodge",
                "decoy",
                "ravens",
                "raise",
                "chant",
                "windup",
                "prep",
                "loop",
                "awakening",
                "divinity",
                "artifact",
                "misfortune",
            )
        ):
            target = 0.139
        elif any(
            s in key
            for s in ("hit", "slam", "strike", "crush", "land", "finisher", "burst", "block", "pop", "ground")
        ):
            target = 0.210
        elif key.endswith(("wind", "jab", "cut", "sweep", "swing", "release")) or key.startswith(
            ("jab", "thrust", "arm", "sw", "palm", "cut", "staff", "flick", "knife")
        ):
            target = 0.152
        return mix * min(0.775 / peak(mix), target / level(mix))

    recipes = {}
    for line in (HERE / "score.txt").read_text(encoding="utf-8-sig").splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        if line.startswith("["):
            hero, w = line.strip("[]").split()
            wet = float(w)
            continue
        key, spec = line.split(" ", 1)
        stem = f"ragnarok_{hero}_sfx_{key}"
        if stem in recipes:
            raise ValueError(stem)
        recipes[stem] = (spec, wet)
    for stem, (spec, wet) in recipes.items():
        # The listening masters were saved as 24-bit WAV before encoding.
        buf = io.BytesIO()
        sf.write(buf, render(stem, spec, wet), R, format="WAV", subtype="PCM_24")
        buf.seek(0)
        save(stem, sf.read(buf)[0])


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("inputs", type=Path, help="Prepared WAV root with src/, src/thor/ and wav/")
    p.add_argument("out", type=Path, help="Empty output directory")
    args = p.parse_args()
    with (HERE / "clips.tsv").open(encoding="utf8", newline="") as f:
        rows = {r["clip"]: r for r in csv.DictReader(f, delimiter="\t")}
    frames = {k: int(v["frames"]) for k, v in rows.items()}
    args.out.mkdir(parents=True, exist_ok=True)
    if any(args.out.iterdir()):
        p.error("Output must be empty")

    def encode(stem, x):
        if x.shape != (frames[stem],) or not np.all(np.isfinite(x)) or peak(x) >= 1:
            raise ValueError(stem)
        path = args.out / (stem + ".mp3")
        mp(path, x)
        if hashlib.sha256(path.read_bytes()).hexdigest() != rows[stem]["sha256"]:
            raise ValueError(f"{stem}: encoded bytes differ from approved clip")

    with ThreadPoolExecutor(5) as pool:
        tasks = {}

        def save(stem, x):
            if stem in tasks:
                raise ValueError(stem)
            tasks[stem] = pool.submit(encode, stem, x)

        thor.render(args.inputs / "src/thor", frames, save)
        render_score(args.inputs / "src", frames, save)
        for stem in frames:
            if "_vo_" in stem and not stem.startswith(("ragnarok_lubu_", "ragnarok_thor_")):
                x, rate = sf.read(args.inputs / "wav" / (stem + ".wav"))
                if rate != R:
                    raise ValueError(stem)
                save(stem, x)
        for task in tasks.values():
            task.result()
    if len(tasks) != 413:
        raise ValueError(f"Expected 413 replacements, got {len(tasks)}")
    print(f"{len(tasks)} approved clips rebuilt in {args.out}")


if __name__ == "__main__":
    main()
