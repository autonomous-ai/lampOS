"""Replay each bar with its own product grid suppression and hearing state."""

import argparse
import csv
import hashlib
import json
import subprocess
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from functools import partial
from pathlib import Path

HEADS = {
    "seven": "d09ea533d033a688f02ba625dce295bb93c66bf6f1707f77990df3a2697ecc35",
    "installed": "1d238ca7c468bc3b22d6de94155abaec422f7433693e0696302f20157e9af50f",
}
FRONT = {
    "melspectrogram.onnx": "ba2b0e0f8b7b875369a2c89cb13360ff53bac436f2895cced9f479fa65eb176f",
    "embedding_model.onnx": "70d164290c1d095d1d4ee149bc5e00543250a7316b59f31d056cff7bd3075c1f",
}


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def in_call(t, start, end):
    return start is not None and start - 80 <= t <= end


def score_batch(batch, *, rows, binary, models, bar):
    inputs = {str(paths[0]): paths for paths in batch}
    cmd = [binary, models, str(bar / 100), *inputs]
    result = subprocess.run(cmd, check=True, capture_output=True, text=True)
    events = defaultdict(list)
    complete = set()
    for line in result.stdout.splitlines():
        path, kind, sound, now, val = line.split("\t")
        assert path in inputs and path not in complete
        if kind == "end":
            assert (
                int(sound) == rows[inputs[path][0].parent.name]["seconds"] * 1000
                and int(now) == int(sound) // 80
            )
            complete.add(path)
        else:
            assert (
                kind in ("s", "h") and 0 <= float(val) <= 1 and int(sound) <= int(now)
            )
            events[path].append((kind, int(sound), float(val)))
    assert complete == set(inputs)
    reports = []
    for origin, paths in inputs.items():
        for path in paths:
            row = rows[path.parent.name]
            start = row["onset_ms"]
            end = row["end_ms"]

            e = events[origin]
            peaks = [v for k, t, v in e if k == "s" and in_call(t, start, end)]
            hit_times = [t for k, t, v in e if k == "h"]
            reports.append(
                (
                    row["id"],
                    path.stem,
                    round(max(peaks, default=0), 7),
                    sum(in_call(t, start, end) for t in hit_times),
                    len(hit_times),
                )
            )
    return reports


def frozen_seven_scores(rows):
    """Lower-bar anchors from the pinned bench, keyed by scene, window and actual PCM hash."""
    root = Path(__file__).resolve().parent / "results/2026-12-01"
    known = {
        r["id"]: r
        for r in map(json.loads, (root / "scenes.jsonl").read_text().splitlines())
    }
    cached = defaultdict(dict)
    with (root / "scores.tsv").open() as f:
        for r in csv.DictReader(f, delimiter="\t"):
            if r["model"] != "seven":
                continue
            bar = round(float(r["bar"]) * 100)
            key = r["id"]
            if any(
                rows[key][k] != known[key][k] for k in ("onset_ms", "end_ms", "seconds")
            ):
                continue
            for a in ("post", "trial"):
                cached[bar][key, known[key][a + "_sha256"]] = (
                    float(r[a + "_window_peak"]),
                    int(r[a + "_window_events"]),
                    int(r[a + "_all_events"]),
                )
    return cached


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for key in ("root", "binary", "installed", "seven"):
        p.add_argument(key, type=Path)
    p.add_argument("--jobs", type=int, default=4)
    p.add_argument(
        "--guard",
        action="store_true",
        help="score the guarded wake stream and quote-interruption extension",
    )
    p.add_argument(
        "--bars", nargs="+", type=int, default=[90, 50, 55, 60, 65, 70, 75, 80, 85]
    )
    args = p.parse_args()
    root = args.root.resolve()
    manifest = json.loads((root / "manifest.json").read_text())
    rows = {r["id"]: r for r in manifest}
    arms = ("post", "trial", "wake") if args.guard else ("post", "trial")
    assert len(rows) == (392 if args.guard else 344)
    aliases = defaultdict(list)
    for row in manifest:
        for arm in arms:
            path = root / row["id"] / (arm + ".pcm")
            assert path.stat().st_size == row["seconds"] * 32000
            aliases[sha(path)].append(path)
    for model, head in HEADS.items():
        for file, digest in {**FRONT, "name.onnx": head}.items():
            assert sha(getattr(args, model) / file) == digest
    frozen = frozen_seven_scores(rows) if args.guard else {}
    for bar in args.bars:
        for model in ["seven", "installed"] if bar == 90 else ["seven"]:
            dest = root / f"{model}-{bar}.tsv"
            if dest.exists():
                raise FileExistsError(dest)
            # Fresh three-arm replay at the product bar. In the extra sweep,
            # skip only streams whose exact PCM *and window* already have a
            # receipt at this bar on the same pinned head/front and scorer.
            cached = frozen.get(bar, {}) if bar != 90 else {}
            groups = []
            receipts = []
            for digest, paths in aliases.items():
                if all((path.parent.name, digest) in cached for path in paths):
                    receipts.extend(
                        (p.parent.name, p.stem, *cached[p.parent.name, digest])
                        for p in paths
                    )
                else:
                    groups.append(paths)

            with ThreadPoolExecutor(args.jobs) as pool:
                batches = list(
                    pool.map(
                        partial(
                            score_batch,
                            rows=rows,
                            binary=args.binary,
                            models=getattr(args, model),
                            bar=bar,
                        ),
                        [groups[i :: args.jobs] for i in range(args.jobs)],
                    )
                )
            results = sorted(receipts + [item for batch in batches for item in batch])
            assert len(results) == len(rows) * len(arms) and len(
                {(r[0], r[1]) for r in results}
            ) == len(results)
            tmp = dest.with_suffix(".tmp")
            with tmp.open("w") as f:
                w = csv.writer(f, delimiter="\t", lineterminator="\n")
                w.writerow(("id", "arm", "window_peak", "window_events", "all_events"))
                w.writerows(results)
            tmp.replace(dest)
            print(
                model,
                bar,
                len(groups),
                "fresh unique streams",
                len(receipts),
                "matched rows",
                len(results),
                "rows",
                flush=True,
            )


if __name__ == "__main__":
    main()
