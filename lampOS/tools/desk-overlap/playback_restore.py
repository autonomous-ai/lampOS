"""Test corroborated ordinary-path hits during linear playback.

For files that cannot admit any *additional* post vote at any sound step,
reuse the exact corresponding continuous-fallback events. Re-infer every other file.
"""

import argparse
import json
import subprocess
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
from playback_report import read, save
from score import FRONT, HEADS, in_call, sha
from summarize import table

BASE = "history-0.950-post45"
CHOICE = "post-or-linear-0.950-post45"


def might_add(folder):
    level = (
        np.fromfile(folder / "post.pcm", dtype="<i2").astype(float).reshape(-1, 160)
        / 32768
    )
    route = np.fromfile(folder / "linear-route.u8", dtype="u1").reshape(-1, 8)
    above = np.r_[0, np.cumsum(np.mean(level * level, axis=1) >= 10**-4.5)]
    ends = np.arange(8, len(above), 8)
    return bool(
        np.any(route.any(axis=1) & (above[ends] - above[np.maximum(0, ends - 80)] >= 8))
    )


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for field in ("run", "previous", "out", "binary", "installed", "seven"):
        p.add_argument(field, type=Path)
    a = p.parse_args()
    a.out.mkdir(exist_ok=True, parents=True)
    meta = {r["id"]: r for r in json.loads((a.run / "manifest.json").read_text())}
    possible = {k for k in meta if might_add(a.run / k)}
    for model in ("seven", "installed"):
        models = getattr(a, model)
        for f, h in {**FRONT, "name.onnx": HEADS[model]}.items():
            assert sha(models / f) == h
        previous = read(a.previous / (model + ".tsv"))
        prior_events = read(a.previous / (model + "-events.tsv"))
        if any(r["setting"] == CHOICE for r in previous):
            assert {r["id"] for r in previous if r["setting"] == CHOICE} == set(meta)
            save(a.out / (model + ".tsv"), previous)
            table(
                a.out / (model + "-events.tsv"),
                ["id", "setting", "sound_ms", "score"],
                prior_events,
            )
            print(model, "already scored directly on every file")
            continue
        rows = list(previous)
        events = list(prior_events)
        for r in previous:
            if r["setting"] == BASE and r["id"] not in possible:
                rows.append(dict(r, setting=CHOICE))
        for r in prior_events:
            if r["setting"] == BASE and r["id"] not in possible:
                events.append(dict(r, setting=CHOICE))
        keys = sorted(possible)

        def batch(batch_keys, models=models):
            return subprocess.run(
                [
                    a.binary,
                    models,
                    "--restore-current-hits",
                    *[a.run / k for k in batch_keys],
                ],
                check=True,
                capture_output=True,
                text=True,
            ).stdout

        with ThreadPoolExecutor(4) as pool:
            results = list(
                pool.map(batch, [keys[i::4] for i in range(min(4, len(keys)))])
            )
        heard = defaultdict(list)
        complete = set()
        for output in results:
            for line in output.splitlines():
                k, choice, kind, t, v = line.split("\t")
                if choice == "current":
                    continue
                assert choice == CHOICE and k in possible and k not in complete
                if kind == "heard":
                    heard[k].append(int(t))
                    events.append(
                        {"id": k, "setting": CHOICE, "sound_ms": t, "score": v}
                    )
                else:
                    assert (
                        kind == "end"
                        and int(t) * 80 == meta[k]["seconds"] * 1000
                        and int(v) == len(heard[k])
                    )
                    complete.add(k)
                    rows.append(
                        {
                            "id": k,
                            "setting": CHOICE,
                            "events": int(v),
                            "window": sum(
                                in_call(ms, meta[k]["onset_ms"], meta[k]["end_ms"])
                                for ms in heard[k]
                            ),
                        }
                    )
        assert complete == possible and sum(
            r["setting"] == CHOICE for r in rows
        ) == len(meta)
        save(a.out / (model + ".tsv"), rows)
        table(
            a.out / (model + "-events.tsv"),
            ["id", "setting", "sound_ms", "score"],
            events,
        )
    print(
        len(possible),
        "files can admit extra votes;",
        len(meta) - len(possible),
        "files cannot admit any additional vote",
    )


if __name__ == "__main__":
    main()
