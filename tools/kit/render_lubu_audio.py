"""Offline rebuild of the Lu Bu v3 overlay from local WAVs, Foley and MDX models. See assets/source/lubu/README.md."""

import argparse
import hashlib
import io
import json
import subprocess
import zipfile
from functools import lru_cache
from pathlib import Path
from urllib.parse import unquote

import imageio_ffmpeg as iio
import numpy as np
import soundfile as sf
from scipy import signal

R = 44100
prefix = "ragnarok_lubu_"
manifest = json.loads(
    (Path(__file__).resolve().parents[2] / "assets/source/lubu/audio/v3.json").read_text(encoding="utf-8")
)
rng = np.random.default_rng(224)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


@lru_cache(None)
def sample(k):
    url = manifest["samples"][k]
    filename, _, member = unquote(url.rsplit("/", 1)[1]).partition("#")
    if member:
        with zipfile.ZipFile(inputs / filename) as z:
            item = next(i for i in z.namelist() if i.startswith("RPG Sound Pack/") and i.endswith("/" + member))
            x, s = sf.read(io.BytesIO(z.read(item)))
    else:
        x, s = sf.read(inputs / filename)
    if x.ndim == 2:
        x = x.mean(1)
    if s != R:
        x = signal.resample_poly(x, R, s)
    x = norm(x)
    if member or k.startswith("impact"):
        idx = np.flatnonzero(abs(x) > 0.018)
        return x[max(0, idx[0] - 250) : idx[-1] + 500]
    # Match the 16-bit trimmed intermediates in the listening pass.
    idx = np.flatnonzero(abs(x) > 0.025)
    x = x[max(0, idx[0] - 450) : idx[-1] + 1750] * 0.94
    buf = io.BytesIO()
    sf.write(buf, x, R, format="WAV", subtype="PCM_16")
    buf.seek(0)
    return sf.read(buf)[0]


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


def layer(k, vol=1, rate=1, at=0, hi=15500, lo=55, span=4, rev=False):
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


def mp(path, x):
    subprocess.run(
        [
            iio.get_ffmpeg_exe(),
            "-y",
            "-loglevel",
            "error",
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


def save(k, x):
    path = output / (prefix + k + ".mp3")
    mp(path, x)
    if digest(path) != manifest["clips"][path.name]["sha256"]:
        raise ValueError(f"{path.name} differs from the approved mix; check input and encoder versions")


def design(k, vol, tail, wet, *layers):
    k = "sfx_" + k
    t = manifest["clips"][prefix + k + ".mp3"]["seconds"]
    y = mix(t, *layers)
    y = filt(y, 37, 14800)
    y = depth(y, tail, wet)
    y = crop(norm(np.tanh(norm(y) * 1.58)) * vol, t, min(t * 0.16, 0.12))
    y[:35] *= np.linspace(0, 1, 35)
    save(k, y)


def weapons():
    design(
        "attack_swing_2",
        0.62,
        0.19,
        0.08,
        layer("Slash", 0.76, 0.69),
        layer("Swish_4", 0.39, 0.51, 0.006, 2350),
        layer("cloth-heavy", 0.22, 0.93, 0.029, 3900),
        layer("sword-unsheathe5", 0.11, 1.14, 0.015, 8900, 2200, 0.14),
    )
    design(
        "attack_hit_1",
        0.72,
        0.24,
        0.13,
        layer("bfh1_hit_06", 0.77, 0.86, 0.033),
        layer("metal_hit_01", 0.38, 0.82, 0.036, 8100),
        layer("bfh1_wood_breaking_03", 0.25, 1.36, 0.002, 9300),
        layer("impactPunch_heavy_001", 0.4, 1.13, 0.038, 320),
        layer("chainmail1", 0.16, 1.02, 0.059, 6400, 950, 0.23),
    )
    design(
        "shield_break",
        0.72,
        0.42,
        0.21,
        layer("wood_breaking_01", 0.85, 0.81, 0, 10000),
        layer("metal_sheet_01", 0.42, 0.65, 0.01, 8100),
        layer("bfh1_glass_breaking_01", 0.46, 0.88, 0.013, 9100),
        layer("bfh1_glass_breaking_03", 0.32, 1.28, 0.096, 10000),
        layer("bfh1_rock_breaking_03", 0.31, 0.95, 0.17, 5900),
        layer("bfh1_hit_03", 0.67, 0.72, 0, 630),
    )
    design(
        "skill_swing",
        0.71,
        0.43,
        0.18,
        layer("Classic_Swish_2", 0.9, 0.47),
        layer("Swish_6", 0.43, 0.38, 0.034, 2600),
        layer("Classic_Swish_1", 0.27, 0.66, 0.103),
        layer("chainmail1", 0.19, 0.8, 0.04, 6300),
        layer("sword-unsheathe", 0.26, 0.77, 0.019, 8600, 980),
        layer("cloth", 0.37, 0.64, 0.008, 1280),
    )
    design(
        "skill_hit",
        0.82,
        0.48,
        0.21,
        layer("bfh1_hit_01", 0.67, 0.75, 0.055),
        layer("metal_hit_03", 0.39, 0.76, 0.028, 7100),
        layer("wood_breaking_01", 0.36, 0.76, 0.046, 4600),
        layer("bfh1_breaking_01", 0.28, 1.29, 0.067, 3400),
        layer("impactSoft_heavy_001", 0.62, 1, 0.064, 290),
        layer("bfh1_hit_02", 0.43, 0.72, 0.055, 740),
    )
    design(
        "skill2_thrust",
        0.67,
        0.18,
        0.08,
        layer("Whistle_2", 0.57, 1.13),
        layer("Swish_1", 0.57, 0.86, 0.008),
        layer("sword-unsheathe2", 0.39, 1.15, 0.008, 9900, 680, 0.178),
        layer("armor-light", 0.14, 1.2, 0, 4200),
    )
    design(
        "skill2_hit",
        0.78,
        0.32,
        0.15,
        layer("bfh1_hit_08", 0.97, 0.89, 0.015),
        layer("bfh1_metal_hit_01", 0.31, 0.92, 0.022, 8300),
        layer("bfh1_wood_breaking_01", 0.57, 1.17, 0.002, 10500),
        layer("bfh1_hit_03", 0.66, 0.87, 0.043, 1800),
        layer("chainmail2", 0.28, 1.06, 0.052, 6900),
        layer("impactPunch_medium_000", 0.54, 0.96, 0.02, 390),
    )
    design(
        "ult_charge",
        0.52,
        0.48,
        0.16,
        layer("metal_slam_01", 0.65, 0.53, 0, 630),
        layer("Swish_3", 0.58, 0.29, 0.065, 1300),
        layer("bfh1_hit_02", 0.52, 0.63, 0.02, 320),
        layer("cloth-heavy", 0.46, 0.53, 0.052, 2400),
        layer("chainmail1", 0.26, 0.71, 0.089, 4650),
        layer("Classic_Swish_3", 0.64, 0.33, 0.005, 1900, 55, 0.45, True),
        layer("bfh1_breaking_01", 0.18, 0.69, 0.08, 1800, 100, 0.84),
    )
    design(
        "ult_release",
        0.67,
        0.35,
        0.16,
        layer("Slash", 0.85, 0.39),
        layer("Classic_Swish_3", 0.59, 0.38, 0.018, 2500),
        layer("Swish_3", 0.49, 0.28, 0, 1400),
        layer("sword-unsheathe4", 0.36, 0.66, 0.008, 8900, 970),
        layer("metal_sheet_01", 0.21, 0.69, 0.024, 4400),
        layer("Swish_6", 0.38, 0.43, 0.09),
    )
    design(
        "ult_impact",
        0.8,
        0.92,
        0.32,
        layer("metal_slam_01", 0.75, 0.59, 0, 4800),
        layer("bfh1_hit_06", 0.68, 0.7, 0.019),
        layer("bfh1_hit_01", 0.65, 0.62, 0.012),
        layer("wood_breaking_01", 0.5, 0.53, 0.017, 5900),
        layer("bfh1_hit_02", 0.65, 0.45, 0.015, 320),
        layer("impactSoft_heavy_002", 0.62, 0.79, 0.023, 260),
        layer("bfh1_breaking_01", 0.32, 0.68, 0.053, 3100),
        layer("bfh1_rock_breaking_01", 0.22, 0.53, 0.14, 2400),
        layer("bfh1_rock_falling_01", 0.17, 0.71, 0.19, 1650),
        layer("bfh1_rock_breaking_03", 0.105, 0.7, 0.43, 4100),
        layer("metal_slam_01", 0.21, 0.31, 0.084, 450),
    )


def vocals():
    import onnxruntime as ort

    # Both MDX models use 3072 bins x 256 frames. Duplicate mono into L/R and
    # average predictions at opposite polarities before overlap-add.
    n_fft = 7680
    hop = 1024
    L = 255 * hop
    ids = [item["id"] for item in manifest["voice"]]
    stems = []
    for item in manifest["voice"]:
        path = inputs / (prefix + "vo_" + item["id"] + ".wav")
        if digest(path) != item["wav_sha256"] or sf.info(path).samplerate != R:
            raise ValueError(path)
    clips = [sf.read(inputs / f"ragnarok_lubu_vo_{k}.wav", dtype="float32")[0] for k in ids]
    raw = np.concatenate([np.r_[a, np.zeros(8820, "f")] for a in clips])
    full = np.pad(raw, (L // 2, 2 * L))
    params = ort.SessionOptions()
    params.intra_op_num_threads = 5
    params.inter_op_num_threads = 1
    window = signal.windows.hann(n_fft, sym=False).astype("f")

    def pred(w, session):
        _, _, f = signal.stft(w, nperseg=n_fft, noverlap=n_fft - hop, window=window)
        f *= window.sum()
        buf = np.stack([f[:3072].real, f[:3072].imag] * 2)[None].astype("f")
        buf[:, :, :3, :] = 0

        def run(x):
            return session.run(None, {session.get_inputs()[0].name: x})[0][0]

        y = (run(buf) - run(-buf)) * 0.5
        f[:] = 0
        f[:3072] = ((y[0] + y[2]) + 1j * (y[1] + y[3])) * 0.5
        return signal.istft(f / window.sum(), window=window, nperseg=n_fft, noverlap=n_fft - hop)[1]

    for name in ["Kim_Vocal_2", "UVR-MDX-NET-Voc_FT"]:
        path = inputs / (name + ".onnx")
        if digest(path) != manifest["models"][path.name]:
            raise ValueError(path)
        model = ort.InferenceSession(str(path), sess_options=params, providers=["CPUExecutionProvider"])
        out = np.zeros_like(full)
        weight = np.hanning(L)
        for j in range(0, len(raw) + L // 2, L // 2):
            out[j : j + L] += pred(full[j : j + L], model) * weight
        out = out[L // 2 : L // 2 + len(raw)]
        stems.append(out.astype("float64"))

    pos = 0
    x1, x2 = stems
    for rec, clip in zip(manifest["voice"], clips):
        line_id = rec["id"]
        name = "vo_" + line_id
        size = len(clip)
        y = (0.58 * x1 + 0.42 * x2)[pos : pos + size]
        pos += size + n(0.2)
        y = filt(y, 75, 11500)
        if line_id in ("encounter", "praise"):
            y = 0.89 * np.tanh(y * (1.72 if line_id == "encounter" else 1.40))
        y *= min(0.84 / max(abs(y)), rec["reference_rms"] * 0.98 / np.std(y))
        y[:320] *= np.linspace(0, 1, 320)
        save(name, crop(y, size / R, 0.025))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("inputs", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    inputs, output = args.inputs, args.output
    output.mkdir(parents=True, exist_ok=False)
    weapons()
    vocals()
    print("14 approved MP3s verified")
