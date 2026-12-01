"""Render AEC and put its speaker reference on the capture clock for the bar replay."""

import argparse
import json
import os
import subprocess
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
from scipy import signal
from score import sha


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("source", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("aec", type=Path)
    p.add_argument("--frozen", action="store_true")
    a = p.parse_args()
    a.out.mkdir(exist_ok=True, parents=True)
    rows = json.loads((a.source / "manifest.json").read_text())
    prior = Path(__file__).resolve().parent / "results/2026-12-01-guard/inputs.jsonl"
    original = (
        {r["id"]: r for r in map(json.loads, prior.read_text().splitlines())}
        if a.frozen
        else {}
    )

    def one(r):
        key = r["id"]
        folder = a.out / key
        folder.mkdir(exist_ok=True)
        for file in ("mix.pcm", "render-text.json"):
            link = folder / file
            if not link.exists():
                link.symlink_to((a.source / key / file).resolve())
        subprocess.run(
            [a.aec, folder],
            env=dict(os.environ, LAMP_NAME_LINEAR_PLAYBACK="on"),
            stdout=subprocess.DEVNULL,
            check=True,
        )
        if a.frozen:
            for arm in ("mix", "wake", "post"):
                assert sha(folder / (arm + ".pcm")) == original[key][arm + "_sha256"]
        # Match the fixed 40 ms queue hint, plus 8 ms final AEC pipeline delay.
        raw = (
            np.fromfile(folder / "mix.pcm", dtype="<i2")
            .reshape(-1, 400)[:, :240]
            .reshape(-1)
        )
        ref = signal.resample_poly(raw.astype(float), 2, 3)
        aligned = np.pad(ref, (768, 0))[: len(ref)]
        np.clip(np.rint(aligned), -32768, 32767).astype("<i2").tofile(
            folder / "reference.pcm"
        )
        mask = np.fromfile(folder / "linear-route.u8", dtype=np.uint8)
        assert len(mask) == r["seconds"] * 100 and set(np.unique(mask)) <= {0, 1}
        return dict(
            **r,
            linear_seconds=float(np.sum(mask)) / 100,
            mix_sha256=sha(folder / "mix.pcm"),
            wake_sha256=sha(folder / "wake.pcm"),
            route_sha256=sha(folder / "linear-route.u8"),
        )

    with ThreadPoolExecutor(4) as pool:
        results = list(pool.map(one, rows))
    (a.out / "manifest.json").write_text(json.dumps(results))
    print(
        len(results),
        "scenes,",
        sum(r["linear_seconds"] for r in results),
        "linear seconds",
    )


if __name__ == "__main__":
    main()
