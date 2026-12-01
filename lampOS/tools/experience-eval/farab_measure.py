"""Measure the retained #9278 replay on its host. Print numeric TSV only."""

import argparse
import csv
import hashlib
import math
import os
import re
import subprocess
import sys
import warnings
from pathlib import Path

import numpy as np
from scipy import signal
from scipy.io import wavfile

RATE = 16000
# Rows 1 to 8 in Sixth's #9278 comment 7309590596. Negative = best on a miss.
# None means the journal supplied no score. Zero is a possible real score.
JOURNAL = [
    [0.998, 1, None, None, 0.998, 1, None, 0.999, 0.999, 1],
    [0.934, -0.503, 0.941, 0.954, 0.923, -0.830, 0.956, -0.670, -0.261, -0.603],
    [0.982, 1, -0.238, 1, 1, 1, 1, 0.990, 0.999, 0.997],
    [0.922, -0.763, 0.992, 0.951, 0.939, -0.791, 0.954, -0.554, -0.320, -0.741],
    [0.984, 1, None, 1, 1, 0.909, 1, 0.948, 1, 1],
    [0.932, -0.553, -0.658, -0.684, -0.827, -0.771, 0.990, 0.988, -0.799, -0.697],
    [1, 1, None, 1, 0.909, 1, 1, 0.999, 1, 1],
    [0.916, -0.584, 0.973, 0.925, -0.765, 0.969, 0.974, 0.957, -0.360, -0.661],
]
SOURCE_SHA = [
    "bd508b91d8e4",
    "a1ff8124c40c",
    "2e43aca83ca6",
    "d0dd649c4637",
    "0cfa883aed48",
    "6f75e5a034d1",
    "621cf1ec01b6",
    "117408ef646c",
    "588404cbddf1",
    "383ca2aa6804",
]
MODEL_SHA = {
    "installed": "1d238ca7c468bc3b22d6de94155abaec422f7433693e0696302f20157e9af50f",
    "seven": "d09ea533d033a688f02ba625dce295bb93c66bf6f1707f77990df3a2697ecc35",
}
FRONT_SHA = {
    "embedding_model.onnx": "70d164290c1d095d1d4ee149bc5e00543250a7316b59f31d056cff7bd3075c1f",
    "melspectrogram.onnx": "ba2b0e0f8b7b875369a2c89cb13360ff53bac436f2895cced9f479fa65eb176f",
}


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def window_files(root, mapping):
    manifest = {}
    for line in (root / "SHA256SUMS").read_text().splitlines():
        checksum, raw = line.split(maxsplit=1)
        path = (root / raw.lstrip("*")).resolve()
        if (
            not path.is_relative_to(root)
            or path in manifest
            or digest(path) != checksum
        ):
            raise ValueError("window manifest failed verification")
        if path.suffix.lower() == ".wav":
            manifest[path] = checksum
    if len(manifest) != 80:
        raise ValueError("expected 80 verified window WAVs")
    rows = []
    if mapping:
        with mapping.open() as f:
            for r in csv.DictReader(f, delimiter="\t"):
                rows.append(
                    (int(r["block"]), int(r["clip"]), (root / r["file"]).resolve())
                )
    else:
        for path in manifest:
            name = path.relative_to(root).as_posix().lower()
            block = re.findall(
                r"(?:^|[^a-z0-9])(?:block|b)[_-]?0*([1-8])(?=\D|$)", name
            )
            clip = re.findall(r"(?:^|[^a-z0-9])c0*(10|[1-9])(?=\D|$)", name)
            if len(block) != 1 or len(clip) != 1:
                raise ValueError(
                    "unrecognized WAV naming; pass --map with columns block, clip, file from plays.tsv"
                )
            rows.append((int(block[0]), int(clip[0]), path))
    expected = {(b, c) for b in range(1, 9) for c in range(1, 11)}
    if (
        len(rows) != 80
        or {(b, c) for b, c, _ in rows} != expected
        or {p for _, _, p in rows} != set(manifest)
    ):
        raise ValueError("incomplete or duplicate play mapping")
    return sorted(rows)


def load(path, *, microphone):
    with warnings.catch_warnings():
        warnings.simplefilter("ignore", wavfile.WavFileWarning)
        rate, pcm = wavfile.read(path)
    if microphone and (rate != RATE or pcm.dtype != np.int16 or pcm.ndim != 1):
        raise ValueError("expected mono 16 kHz PCM16 mic2 WAV")
    if np.issubdtype(pcm.dtype, np.signedinteger):
        x = pcm.astype(float) / float(1 << (pcm.dtype.itemsize * 8 - 1))
    elif np.issubdtype(pcm.dtype, np.floating):
        x = pcm.astype(float)
    else:
        raise ValueError("unsupported source PCM format")
    if x.ndim == 2:
        x = x.mean(axis=1)
    if x.ndim != 1 or not np.isfinite(x).all() or not 0.2 <= len(x) / rate <= 25:
        raise ValueError("invalid WAV")
    g = math.gcd(RATE, rate)
    return signal.resample_poly(x, RATE // g, rate // g) if rate != RATE else x


def frames(x):
    return x[: len(x) // 320 * 320].reshape(-1, 320)


def power(x):
    return np.mean(x * x, axis=-1)


def db(p):
    return 10 * np.log10(max(float(p), 1e-14))


def band_ratio(f):
    spectrum = np.mean(abs(np.fft.rfft(f * np.hanning(320))) ** 2, axis=0)
    # 50 Hz bins. Ratio of band sums, not mean density per bin.
    return db(spectrum[40:80].sum()) - db(spectrum[6:40].sum())


def aligned(ref, mic):
    # Use the full active prompt for identification. Only the opening 600 ms
    # supplies acoustic features, to avoid the instruction after the wake phrase.
    speech = power(frames(ref))
    active = np.flatnonzero(speech > max(speech) * 0.001)
    if not active.size:
        raise ValueError("silent playback reference")
    ref = ref[active[0] * 320 : (active[-1] + 1) * 320]
    if len(ref) > len(mic):
        return None
    sos = signal.butter(2, [200, 4000], btype="bandpass", fs=RATE, output="sos")
    x = signal.sosfilt(sos, mic)
    y = signal.sosfilt(sos, ref)
    c = signal.correlate(x, y, mode="valid", method="fft")
    energy = np.r_[0.0, np.cumsum(x * x)]
    corr = abs(c) / np.sqrt(
        np.maximum((energy[len(y) :] - energy[: -len(y)]) * np.dot(y, y), 1e-20)
    )
    start = int(corr.argmax())
    peak = corr[start]
    outside = np.r_[corr[: max(0, start - 1600)], corr[start + 1601 :]]
    if peak < 0.20 or (outside.size and outside.max() > 0.85 * peak) or start < 4800:
        return None
    dry = frames(ref[:9600])
    mask = power(dry) > power(dry).max() * 0.01
    if mask.sum() < 5:
        return None
    wet = frames(mic[start : start + dry.size])
    selected = wet[mask]
    level = db(np.mean(power(selected)))
    floor_db = db(np.median(power(frames(mic[start - 4800 : start - 800]))))
    return (
        peak,
        start,
        mask,
        level,
        level - floor_db,
        band_ratio(selected),
        band_ratio(dry[mask]),
    )


def replay(binary, directory, samples):
    # Use stdin for all samples; no window or transformed audio is written.
    if samples.min() < -1 or samples.max() > 32767 / 32768:
        return None, None
    pcm = np.rint(samples * 32768).clip(-32768, 32767).astype("<i2").tobytes()
    p = subprocess.run(
        [binary, "check", directory, "--step-ms", "10", "--wake", "0.03", "/dev/stdin"],
        input=pcm,
        capture_output=True,
        check=True,
        env={**os.environ, "LAMP_NAME_INPUT_GAIN": "off"},
        timeout=120,
    )
    rows = [s.split("\t") for s in p.stdout.decode().splitlines()]
    peaks = [
        float(r[3]) for r in rows if len(r) == 4 and r[:2] == ["/dev/stdin", "highest"]
    ]
    if len(peaks) != 1 or not 0 <= peaks[0] <= 1:
        raise ValueError("incomplete lamp-name check output")
    return peaks[0], int(any(r[:2] == ["/dev/stdin", "heard"] for r in rows))


def treatments(mic, info, level_target, tilt_target):
    if info is None:
        return {}
    _, start, mask, level, _, tilt, _ = info
    # A smooth broad shelf changes high/low balance, with the opening RMS
    # restored. Both interventions affect the full window, preserving context.
    lo = signal.sosfiltfilt(signal.butter(2, 2000, fs=RATE, output="sos"), mic)
    delta = np.clip(tilt_target - tilt, -9, 9)
    eq = lo + (mic - lo) * 10 ** (delta / 20)
    eql = db(np.mean(power(frames(eq[start : start + len(mask) * 320])[mask])))
    eq *= 10 ** ((level - eql) / 20)
    return {"level": mic * 10 ** (np.clip(level_target - level, -9, 9) / 20), "eq": eq}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("windows", type=Path)
    p.add_argument("sources", type=Path)
    p.add_argument(
        "--map", type=Path, help="local TSV: block 1..8, clip 1..10, relative file"
    )
    p.add_argument("--lamp-name", type=Path)
    p.add_argument("--installed", type=Path)
    p.add_argument("--seven", type=Path)
    args = p.parse_args()
    models = {"installed": args.installed, "seven": args.seven}
    if any([args.lamp_name, *models.values()]) and not all(
        [args.lamp_name, *models.values()]
    ):
        p.error("supply all three replay arguments together")
    if args.lamp_name:
        for arm, directory in models.items():
            for name, sha in {**FRONT_SHA, "name.onnx": MODEL_SHA[arm]}.items():
                if digest(directory / name) != sha:
                    raise ValueError("model hash mismatch")
    sources = {}
    for clip, sha in enumerate(SOURCE_SHA, 1):
        path = args.sources / f"c{clip}.wav"
        if not digest(path).startswith(sha):
            raise ValueError("playback source hash mismatch")
        sources[clip] = load(path, microphone=False)
    windows = window_files(args.windows.resolve(), args.map)
    info = {}
    for b, c, path in windows:
        info[b, c] = aligned(sources[c], load(path, microphone=True))
    usable = [x for x in info.values() if x is not None]
    target = np.median([x[3] for x in usable]) if usable else 0.0
    tilt = np.median([x[5] for x in usable]) if usable else 0.0
    arms = ("raw", "level", "eq")
    names = [
        "block",
        "clip",
        "live_seven",
        "live_hit",
        "live_score",
        "live_score_minus_0.9",
        "aligned",
        "corr",
        "prefix_dBFS",
        "prefix_minus_floor_dB",
        "mic_high_low_dB",
        "source_high_low_dB",
        "mic_minus_source_tilt_dB",
        "level_target_dBFS",
        "tilt_target_dB",
    ]
    if args.lamp_name:
        names += ["level_applied_dB", "eq_achieved_high_low_dB"]
        names += [
            f"{arm}_{t}_{metric}"
            for arm in models
            for t in arms
            for metric in ("peak", "peak_minus_0.9", "hit")
        ]
    writer = csv.writer(sys.stdout, delimiter="\t", lineterminator="\n")
    writer.writerow(names)
    for b, c, path in windows:
        j = JOURNAL[b - 1][c - 1]
        x = info[b, c]
        row = [
            b,
            c,
            int(b % 2 == 0),
            int(j is not None and j >= 0.9),
            abs(j) if j is not None else None,
            abs(j) - 0.9 if j is not None else None,
            int(x is not None),
        ]
        row += (
            [x[0], x[3], x[4], x[5], x[6], x[5] - x[6], target, tilt]
            if x is not None
            else [None] * 8
        )
        if args.lamp_name:
            mic = load(path, microphone=True)
            variants = {"raw": mic, **treatments(mic, x, target, tilt)}
            if x is not None:
                start, mask = x[1:3]
                row += [
                    np.clip(target - x[3], -9, 9),
                    band_ratio(
                        frames(variants["eq"][start : start + len(mask) * 320])[mask]
                    ),
                ]
            else:
                row += [None, None]
            for directory in models.values():
                for t in arms:
                    score, hit = (
                        replay(args.lamp_name, directory, variants[t])
                        if t in variants
                        else (None, None)
                    )
                    row += [score, score - 0.9 if score is not None else None, hit]
        writer.writerow(
            [
                round(float(v), 5) if isinstance(v, (np.floating, float)) else v
                for v in row
            ]
        )


if __name__ == "__main__":
    main()
