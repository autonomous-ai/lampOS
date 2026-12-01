"""Score dynamic playback admissions using the product hearing grouper."""

import argparse
import json
import subprocess
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from score import FRONT, HEADS, in_call, sha
from summarize import table


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for k in ("run", "out", "binary", "installed", "seven"):
        p.add_argument(k, type=Path)
    p.add_argument("--jobs", type=int, default=6)
    p.add_argument("--continuous", action="store_true")
    a = p.parse_args()
    a.out.mkdir(exist_ok=True, parents=True)
    rows = {r["id"]: r for r in json.loads((a.run / "manifest.json").read_text())}
    # Spread long files across all workers, with one model load per worker.
    order = sorted(rows, key=lambda k: -rows[k]["seconds"])
    for model, digest in HEADS.items():
        models = getattr(a, model)
        for f, h in {**FRONT, "name.onnx": digest}.items():
            assert sha(models / f) == h

        def batch(keys, models=models):
            return subprocess.run(
                [
                    a.binary,
                    models,
                    *(["--continuous-all"] if a.continuous else []),
                    *[a.run / k for k in keys],
                ],
                capture_output=True,
                text=True,
                check=True,
            ).stdout

        with ThreadPoolExecutor(a.jobs) as pool:
            outputs = list(pool.map(batch, [order[i :: a.jobs] for i in range(a.jobs)]))
        events = defaultdict(list)
        complete = set()
        result = []
        receipts = []
        for output in outputs:
            for line in output.splitlines():
                key, choice, kind, t, v = line.split("\t")
                ident = (key, choice)
                r = rows[key]
                assert ident not in complete
                if kind == "heard":
                    events[ident].append(int(t))
                    receipts.append(
                        {
                            "id": key,
                            "setting": choice,
                            "sound_ms": int(t),
                            "score": float(v),
                        }
                    )
                else:
                    assert (
                        kind == "end"
                        and int(t) * 80 == r["seconds"] * 1000
                        and int(v) == len(events[ident])
                    )
                    complete.add(ident)
                    result.append(
                        {
                            "id": key,
                            "setting": choice,
                            "events": int(v),
                            "window": sum(
                                in_call(ms, r["onset_ms"], r["end_ms"])
                                for ms in events[ident]
                            ),
                        }
                    )
        assert len(complete) == (6 if a.continuous else 21) * len(rows)
        table(
            a.out / (model + ".tsv"),
            list(result[0]),
            sorted(result, key=lambda r: (r["id"], r["setting"])),
        )
        table(
            a.out / (model + "-events.tsv"),
            ["id", "setting", "sound_ms", "score"],
            receipts,
        )
        print(model, len(result), "rows", flush=True)


if __name__ == "__main__":
    main()
