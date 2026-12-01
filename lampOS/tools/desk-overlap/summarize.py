"""Export numeric receipts and paired counts. Never reads a device or a key."""

import argparse
import csv
import hashlib
import json
from pathlib import Path

import numpy as np


def table(path, fields, rows):
    with path.open("w") as f:
        w = csv.DictWriter(f, fieldnames=fields, delimiter="\t", lineterminator="\n")
        w.writeheader()
        w.writerows(
            {k: "NA" if v is None else v for k, v in row.items()} for row in rows
        )


def paired(flags):
    base = sum(b for b, t in flags)
    test = sum(t for b, t in flags)
    gain = sum(t and not b for b, t in flags)
    loss = sum(b and not t for b, t in flags)
    assert test - base == gain - loss
    return {"n": len(flags), "post": base, "trial": test, "gain": gain, "loss": loss}


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("run", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("playlist", type=Path, help="original dry caller source manifest")
    a = p.parse_args()
    a.out.mkdir(exist_ok=True, parents=True)
    rows = json.loads((a.run / "manifest.json").read_text())
    twins = {
        (r["group"], r["ratio"]): r["id"] for r in rows if r["kind"] == "lamp_twin"
    }
    assert len(twins) == 144
    trials = sorted(f for f in a.run.glob("*-*.tsv") if f.stem != "aec-counts")
    required = {"installed-90"} | {f"seven-{bar}" for bar in range(50, 91, 5)}
    if {f.stem for f in trials} != required:
        raise ValueError(
            "expected the installed replay at 0.90 and all nine seven replays"
        )
    splits = []
    negatives = []
    scores = []
    distributions = []
    for file in trials:
        model, bar = file.stem.split("-")
        bar = int(bar) / 100
        with file.open() as f:
            data = {(r["id"], r["arm"]): r for r in csv.DictReader(f, delimiter="\t")}
        assert len(data) == 2 * len(rows)
        for r in rows:
            score = dict(
                model=model,
                bar=bar,
                **{
                    k: r.get(k)
                    for k in [
                        "id",
                        "kind",
                        "voice",
                        "side",
                        "meters",
                        "style",
                        "source_id",
                        "ratio",
                    ]
                },
            )
            for arm in ("post", "trial"):
                v = data[r["id"], arm]
                for stat in ("window_peak", "window_events", "all_events"):
                    score[f"{arm}_{stat}"] = v[stat]
                score[f"{arm}_peak_minus_bar"] = (
                    round(float(v["window_peak"]) - bar, 7)
                    if r["onset_ms"] is not None
                    else None
                )
            scores.append(score)
        for kind in ("overlap", "clear"):
            subset = [r for r in rows if r["kind"] == kind]
            groups = [("all", "all", subset)]
            for field in ("voice", "side", "meters", "style", "ratio"):
                vals = sorted({r[field] for r in subset if r.get(field) is not None})
                groups.extend(
                    (field, val, [r for r in subset if r[field] == val]) for val in vals
                )
            for dim, val, group in groups:
                flags = []
                unmasked = []
                ambiguous = [0, 0]
                for r in group:
                    flags.append(
                        tuple(
                            int(data[r["id"], arm]["window_events"]) > 0
                            for arm in ("post", "trial")
                        )
                    )
                    if kind == "overlap":
                        twin = twins[r["group"], r["ratio"]]
                        shared = tuple(
                            hit and int(data[twin, arm]["window_events"]) > 0
                            for hit, arm in zip(flags[-1], ("post", "trial"))
                        )
                        ambiguous = [v + int(s) for v, s in zip(ambiguous, shared)]
                        unmasked.append(
                            tuple(hit and not s for hit, s in zip(flags[-1], shared))
                        )
                splits.append(
                    dict(
                        model=model,
                        bar=bar,
                        kind=kind,
                        dimension=dim,
                        value=val,
                        **paired(flags),
                        post_ambiguous=ambiguous[0],
                        trial_ambiguous=ambiguous[1],
                        twin_censored_gain=paired(unmasked)["gain"]
                        if unmasked
                        else None,
                        twin_censored_loss=paired(unmasked)["loss"]
                        if unmasked
                        else None,
                    )
                )
            for arm in ("post", "trial"):
                v = np.array([float(data[r["id"], arm]["window_peak"]) for r in subset])
                d = dict(
                    model=model,
                    bar=bar,
                    kind=kind,
                    arm=arm,
                    n=len(v),
                    **{
                        q: round(float(np.percentile(v, t)), 5)
                        for q, t in (("p10", 10), ("p50", 50), ("p90", 90))
                    },
                )
                distributions.append(d)
        for kind in (
            "lamp_twin",
            "lamp_reply",
            "lamp_quotes_name",
            "desk_talk",
            "media",
        ):
            subset = [r for r in rows if r["kind"] == kind]
            seconds = sum(r["seconds"] for r in subset)
            d = {"model": model, "bar": bar, "kind": kind, "seconds": seconds}
            for arm in ("post", "trial"):
                n = sum(int(data[r["id"], arm]["all_events"]) for r in subset)
                d[arm + "_events"] = n
                d[arm + "_per_h"] = round(n * 3600 / seconds, 3)
            negatives.append(d)
    for name, result in [
        ("paired", splits),
        ("controls", negatives),
        ("scores", scores),
        ("peak-distribution", distributions),
    ]:
        table(a.out / (name + ".tsv"), list(result[0]), result)
    bench_meta = []
    for r in rows:
        path = a.run / r["id"]
        bench_meta.append(
            dict(
                **r,
                **{
                    key + "_sha256": digest(path / (key + ".pcm"))
                    for key in ("mix", "post", "trial")
                },
            )
        )
    with (a.out / "scenes.jsonl").open("w") as f:
        for scene in bench_meta:
            f.write(json.dumps(scene, separators=(",", ":")) + "\n")
    caller_ids = {r["source_id"] for r in rows if "source_id" in r}
    with a.playlist.open() as f:
        callers = [
            r
            for r in csv.DictReader(f, delimiter="\t")
            if int(r["order"]) in caller_ids
        ]
    assert len(callers) == len(caller_ids) == 12
    keys = ["order", "provider", "voice", "style", "sha256"]
    table(
        a.out / "caller-sources.tsv", keys, [{k: r[k] for k in keys} for r in callers]
    )
    fields = ["id", "blocks", "eligible", "substituted", "fallback"]
    with (a.run / "aec-counts.tsv").open() as f:
        coverage = []
        for path, *values in csv.reader(f, delimiter="\t"):
            n, eligible, substituted, fallback = map(int, values)
            assert (
                0 <= substituted <= eligible <= n and eligible == substituted + fallback
            )
            coverage.append(
                dict(
                    zip(
                        fields,
                        [Path(path).name, n, eligible, substituted, fallback],
                        strict=True,
                    )
                )
            )
    assert len(coverage) == len(rows) and {c["id"] for c in coverage} == {
        r["id"] for r in rows
    }
    table(a.out / "reference.tsv", fields, sorted(coverage, key=lambda c: c["id"]))
    # Difference of two nonlinear AEC outputs: evidence of what adding the
    # caller changed; this is not an isolated estimate of the caller waveform.
    effects = []
    for r in rows:
        if r["kind"] != "overlap":
            continue
        twin = twins[r["group"], r["ratio"]]
        start = int(r["onset_ms"] * 16) + 128  # align the 8 ms delayed post-AEC path

        def opening(id_, arm, start):
            return (
                np.fromfile(
                    a.run / id_ / (arm + ".pcm"),
                    dtype="<i2",
                    count=10400,
                    offset=2 * start,
                ).astype(float)
                / 32768
            )

        d = {"id": r["id"], "ratio": r["ratio"]}
        for arm in ("post", "trial"):
            echo = opening(twin, arm, start)
            change = opening(r["id"], arm, start) - echo
            for x, name in [(echo, "lamp_only"), (change, "caller_change")]:
                d[f"{arm}_{name}_dbfs"] = round(
                    float(10 * np.log10(max(1e-12, float(np.mean(x * x))))), 3
                )
        effects.append(d)
    table(a.out / "opening-levels.tsv", list(effects[0]), effects)
    print(
        len(scores),
        "scores",
        len(splits),
        "paired rows",
        len(negatives),
        "control rows",
    )


if __name__ == "__main__":
    main()
