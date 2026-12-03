"""Prepare the 800 held-out mic2 clips and run the product check arms.

Usage: python3 replay.py RECORDING_DIR PLAY_LIST MODELS LAMP_NAME PRIVATE_OUTPUT
Requires NumPy and SciPy. Input PCM is 16 kHz mono signed little-endian.
"""
import csv
import hashlib
import os
from pathlib import Path
import subprocess
import sys

import numpy as np
from scipy.signal import correlate


def table(path):
    with path.open() as stream:
        return list(csv.DictReader(stream, delimiter="\t"))


def prepare(recording, manifest, output):
    pcm = np.memmap(recording / "rec.pcm", dtype="<i2", mode="r")
    seq, times, _ = np.loadtxt(recording / "rec.seq", unpack=True, dtype=np.int64)
    if pcm.size != 320 * len(seq) or not (np.diff(seq) == 1).all():
        raise ValueError("recording has missing blocks")
    t = np.arange(4800) / 16000
    chirp = np.sin(2 * np.pi * (500 * t + 3500 * t**2 / 0.6)) * np.hanning(len(t))
    rows = table(manifest)
    clips = []
    for play in table(recording / "plays.tsv"):
        block = int(play["block"])
        approx = np.searchsorted(times, int(play["lamp_mono_ns_before"]) // 1000) * 320
        left = max(0, approx - 16000)
        search = pcm[left : approx + 65000].astype(float)
        correlation = correlate(search, chirp, mode="valid", method="fft")
        offset = np.argmax(np.abs(correlation))
        strength = abs(correlation[offset]) / (
            np.linalg.norm(chirp) * np.linalg.norm(search[offset : offset + len(t)])
        )
        if not strength > 0.1:
            raise ValueError(f"missing sync chirp in block {block}")
        for row in rows:
            if int(row["block"]) != block or row["split"] != "test":
                continue
            start = left + offset + round(float(row["offset_s"]) * 16000)
            end = start + round(float(row["duration_s"]) * 16000)
            samples = pcm[start:end].astype(float)
            frames = samples[: len(samples) // 320 * 320].reshape(-1, 320)
            rms = np.sqrt(np.mean(frames**2, axis=1))
            peak_level = np.percentile(20 * np.log10(np.maximum(rms, 1) / 32768), 90)
            clip_id = f'{int(row["order"]):04}'
            pcm[start - 4800 : end + 8000].tofile(output / f"{clip_id}.pcm")
            clips.append(dict(id=clip_id, block=block, level=row["level"], label=row["label"],
                              p90_db=round(peak_level, 3)))
    if len(clips) != 800:
        raise ValueError("expected all 800 held-out clips")
    return clips


def score(binary, models, clips, output, mode):
    files = [str(output / (row["id"] + ".pcm")) for row in clips]
    result = subprocess.run(
        [binary, "check", models, "--step-ms", "10", "--wake", "0.03", *files],
        check=True, capture_output=True, text=True, env={**os.environ, "LAMP_NAME_INPUT_GAIN": mode},
    )
    hits = set()
    scores = {}
    for line in result.stdout.splitlines():
        filename, kind, _, value = line.split("\t")
        key = Path(filename).stem
        if kind == "heard":
            hits.add(key)
        if kind == "highest":
            scores[key] = value
    for row in clips:
        row[mode + "_peak"] = scores[row["id"]]
        row[mode + "_heard"] = int(row["id"] in hits)


def main():
    recording, manifest, models, binary, output = map(Path, sys.argv[1:])
    if hashlib.sha256((models / "name.onnx").read_bytes()).hexdigest() != (
        "d09ea533d033a688f02ba625dce295bb93c66bf6f1707f77990df3a2697ecc35"
    ):
        raise ValueError("expected heylamp-7 seed 0")
    output.mkdir(mode=0o700, parents=True, exist_ok=True)
    clips = prepare(recording, manifest, output)
    for mode in ("off", "plus2.25", "plus6", "slow"):
        score(binary.resolve(), models, clips, output, mode)
    with (output / "scores.tsv").open("w") as stream:
        writer = csv.DictWriter(stream, fieldnames=clips[0], delimiter="\t", lineterminator="\n")
        writer.writeheader()
        writer.writerows(clips)


if __name__ == "__main__":
    main()
