"""Verify the frozen bench and report three-way paired call and control results."""

import argparse
import csv
import json
from collections import defaultdict
from pathlib import Path

from score import sha
from summarize import paired, table

ARMS = ("post", "trial", "wake")
MODELS = {("seven", b) for b in range(50, 91, 5)} | {("installed", 90)}


def read_tsv(path):
    with path.open() as f:
        return list(csv.DictReader(f, delimiter="\t"))


def save(path, rows):
    table(path, list(rows[0]), rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run", type=Path)
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    run, out = args.run, args.out
    out.mkdir(exist_ok=True, parents=True)
    prior = Path(__file__).resolve().parent / "results/2026-12-01"
    old = {
        r["id"]: r
        for r in map(json.loads, (prior / "scenes.jsonl").read_text().splitlines())
    }
    frozen_scores = {
        (r["model"], round(100 * float(r["bar"])), r["id"]): r
        for r in read_tsv(prior / "scores.tsv")
    }
    scenes = {r["id"]: r for r in json.loads((run / "manifest.json").read_text())}
    assert len(scenes) == 392 and len(old) == 344 and old.keys() <= scenes.keys()
    inputs = []
    for key, r in scenes.items():
        folder = run / key
        digests = {a + "_sha256": sha(folder / (a + ".pcm")) for a in ("mix", *ARMS)}
        if key in old:
            assert all(
                old[key][a + "_sha256"] == digests[a + "_sha256"]
                for a in ("mix", "post", "trial")
            )
            assert all(old[key][k] == v for k, v in r.items())
        inputs.append(
            dict(**r, **digests, text_sha256=sha(folder / "render-text.json"))
        )
    twins = {
        (r["kind"], r["group"], r["ratio"]): key
        for key, r in scenes.items()
        if r["kind"] in ("lamp_twin", "quote_twin")
    }
    splits, negatives, scores = [], [], []
    for model, bar in sorted(MODELS):
        data = {(r["id"], r["arm"]): r for r in read_tsv(run / f"{model}-{bar}.tsv")}
        assert len(data) == len(scenes) * len(ARMS)
        groups = defaultdict(list)
        for key, r in scenes.items():
            outrow = {"model": model, "bar": bar / 100, "id": key, "kind": r["kind"]}
            for arm in ARMS:
                rec = data[key, arm]
                for col in ("window_events", "all_events", "window_peak"):
                    outrow[arm + "_" + col] = rec[col]
                    if arm in ("post", "trial") and key in old:
                        assert float(rec[col]) == float(
                            frozen_scores[model, bar, key][arm + "_" + col]
                        )
            scores.append(outrow)
            groups[r["kind"], "all", "all"].append(key)
            if r["kind"] in ("overlap", "quote_overlap", "clear"):
                for dim in ("voice", "side", "meters", "style", "ratio"):
                    if r.get(dim) is not None:
                        groups[r["kind"], dim, r[dim]].append(key)
        for (kind, dim, value), keys in groups.items():
            common = {"model": model, "bar": bar / 100, "kind": kind}
            if kind not in ("overlap", "quote_overlap", "clear"):
                sec = sum(scenes[k]["seconds"] for k in keys)
                row = dict(**common, seconds=sec)
                for arm in ARMS:
                    n = sum(int(data[k, arm]["all_events"]) for k in keys)
                    row[arm + "_events"] = n
                    row[arm + "_per_h"] = round(n * 3600 / sec, 3)
                negatives.append(row)
                continue
            flags = {a: [] for a in ARMS}
            unambiguous = {a: [] for a in ARMS}
            for k in keys:
                r = scenes[k]
                for a in ARMS:
                    hit = int(data[k, a]["window_events"]) > 0
                    flags[a].append(hit)
                    if kind != "clear":
                        twin = twins[
                            "lamp_twin" if kind == "overlap" else "quote_twin",
                            r["group"],
                            r["ratio"],
                        ]
                        unambiguous[a].append(
                            hit and int(data[twin, a]["window_events"]) == 0
                        )
            row = dict(**common, dimension=dim, value=value, n=len(keys))
            for a in ARMS:
                row[a + "_hits"] = sum(flags[a])
                row[a + "_ambiguous"] = (
                    sum(flags[a]) - sum(unambiguous[a]) if kind != "clear" else None
                )
            for first, second in (
                ("post", "trial"),
                ("post", "wake"),
                ("trial", "wake"),
            ):
                for tag, arms in (("", flags), ("_twin_censored", unambiguous)):
                    counts = paired(list(zip(arms[first], arms[second], strict=True)))
                    for metric in ("gain", "loss"):
                        row[f"{first}_{second}{tag}_{metric}"] = (
                            counts[metric] if counts["n"] else None
                        )
            splits.append(row)
    with (out / "inputs.jsonl").open("w") as f:
        for item in inputs:
            f.write(json.dumps(item, separators=(",", ":")) + "\n")
    save(out / "pairs.tsv", splits)
    save(out / "controls.tsv", negatives)
    save(out / "scores.tsv", scores)
    print(
        len(old),
        "frozen streams per arm verified;",
        len(scores),
        "scene results;",
        len(splits),
        "splits;",
        len(negatives),
        "exposures",
    )


if __name__ == "__main__":
    main()
