"""Select on the frozen bench, then qualify without changing the setting."""

import argparse
import csv
import json
from collections import defaultdict
from pathlib import Path

from summarize import table

MODELS = ("seven", "installed")
LAMP_ONLY = ("lamp_twin", "lamp_reply", "lamp_quotes_name", "quote_twin")


def read(p):
    with p.open() as f:
        return list(csv.DictReader(f, delimiter="\t"))


def save(p, rows):
    table(p, list(rows[0]), rows)


def choose(run, scores, out, diagnostics=()):
    manifest = {r["id"]: r for r in json.loads((run / "manifest.json").read_text())}
    old = Path(__file__).resolve().parent / "results/2026-12-01-guard/scores.tsv"
    expected = {(r["model"], r["id"]): r for r in read(old) if float(r["bar"]) == 0.9}
    main = []
    splits = []
    neg = []
    per_scene = []
    for m in MODELS:
        records = read(scores / (m + ".tsv"))
        by = defaultdict(dict)
        for r in records:
            by[r["setting"]][r["id"]] = r
            if r["setting"] in ("current", "bar-0.900"):
                arm = "post" if r["setting"] == "current" else "wake"
                original = expected[m, r["id"]]
                assert int(r["events"]) == int(original[arm + "_all_events"]) and int(
                    r["window"]
                ) == int(original[arm + "_window_events"])

        def hits(rows, keys):
            return {k for k in keys if int(rows[k]["window"]) > 0}

        categories = {
            kind: [k for k, v in manifest.items() if v["kind"] == kind]
            for kind in {v["kind"] for v in manifest.values()}
        }
        for setting, d in sorted(by.items()):
            assert set(d) == set(manifest)
            for key, v in d.items():
                per_scene.append(
                    {
                        "model": m,
                        "setting": setting,
                        "id": key,
                        "kind": manifest[key]["kind"],
                        "events": v["events"],
                        "window": v["window"],
                    }
                )
            row = {"model": m, "setting": setting}
            for kind in ("overlap", "quote_overlap", "clear"):
                keys = categories[kind]
                base = hits(by["current"], keys)
                candidate = hits(d, keys)
                row[kind + "_hits"] = len(candidate)
                row[kind + "_gain"] = len(candidate - base)
                row[kind + "_loss"] = len(base - candidate)
                if kind == "overlap":
                    original_gain = hits(by["bar-0.900"], keys) - base
                    row["original_gains_retained"] = len(original_gain & candidate)
                for dim in ("all", "voice", "side", "style", "ratio", "meters"):
                    groups = defaultdict(set)
                    for k in keys:
                        val = "all" if dim == "all" else manifest[k].get(dim)
                        if val is not None:
                            groups[val].add(k)
                    for val, group in groups.items():
                        a = base & group
                        b = candidate & group
                        splits.append(
                            {
                                "model": m,
                                "setting": setting,
                                "kind": kind,
                                "dimension": dim,
                                "value": val,
                                "n": len(group),
                                "current": len(a),
                                "heard": len(b),
                                "gain": len(b - a),
                                "loss": len(a - b),
                            }
                        )
            for kind in (*LAMP_ONLY, "desk_talk", "media"):
                keys = categories[kind]
                n = sum(int(d[k]["events"]) for k in keys)
                row[kind + "_events"] = n
                seconds = sum(manifest[k]["seconds"] for k in keys)
                neg.append(
                    {
                        "model": m,
                        "setting": setting,
                        "kind": kind,
                        "seconds": seconds,
                        "events": n,
                        "per_hour": round(n * 3600 / seconds, 3),
                    }
                )
            row["lamp_only_events"] = sum(row[k + "_events"] for k in LAMP_ONLY)
            main.append(row)
    save(out / "development.tsv", main)
    save(out / "development-controls.tsv", neg)
    save(out / "development-splits.tsv", splits)
    save(out / "development-scenes.tsv", per_scene)
    lookup = {(r["model"], r["setting"]): r for r in main}
    settings = sorted({r["setting"] for r in main} - {"current"})

    extra = defaultdict(int)
    if diagnostics:
        settings = ["history-0.950-post45", "history-0.980-post48"]
        if ("seven", "post-or-linear-0.950-post45") in lookup:
            settings.append("post-or-linear-0.950-post45")
        for phase in diagnostics:
            for model in MODELS:
                records = read(phase / (model + ".tsv"))
                for setting in settings:
                    rows = [r for r in records if r["setting"] == setting]
                    assert len(rows) == 48 and len({r["id"] for r in rows}) == 48
                    extra[model, setting] += sum(int(r["events"]) for r in rows)
    elif "history-post55" in settings:
        # Reproduce the first (0.90) transition-only choice before using the
        # subsequently added stricter candidates.
        settings = ["history-post55"]

    def rank(setting):
        s = lookup["seven", setting]
        i = lookup["installed", setting]
        # Always minimize total observed development self-wakes first. Among
        # ties maximize retained original gains, then paired net on both heads.
        return (
            s["lamp_only_events"]
            + i["lamp_only_events"]
            + extra["seven", setting]
            + extra["installed", setting],
            -s["original_gains_retained"],
            s["overlap_loss"] - s["overlap_gain"],
            i["overlap_loss"] - i["overlap_gain"],
            len(setting),
            setting,
        )

    selected = min(settings, key=rank)

    def single(model, setting):
        r = lookup[model, setting]
        return (
            r["lamp_only_events"] + extra[model, setting],
            -r["original_gains_retained"],
            r["overlap_loss"] - r["overlap_gain"],
            len(setting),
            setting,
        )

    receipt = {
        "per_model": {m: min(settings, key=lambda k: single(m, k)) for m in MODELS},
        "setting": selected,
        "seven": lookup["seven", selected],
        "installed": lookup["installed", selected],
    }
    if diagnostics:
        receipt["prior_playback_events"] = {m: extra[m, selected] for m in MODELS}
    (out / "selected.json").write_text(json.dumps(receipt, indent=2) + "\n")
    print(json.dumps(receipt))


def qualify(run, scores, out):
    receipt = json.loads((out / "selected.json").read_text())
    selected = receipt["setting"]
    scenes = json.loads((run / "manifest.json").read_text())
    secs = sum(r["seconds"] for r in scenes)
    linear = sum(r["linear_seconds"] for r in scenes)
    assert linear >= 3600
    routes = {r["id"]: (run / r["id"] / "linear-route.u8").read_bytes() for r in scenes}
    totals = []
    events = []
    summary = []
    for m in MODELS:
        data = read(scores / (m + ".tsv"))
        by = defaultdict(list)
        for r in data:
            by[r["setting"]].append(r)
        for setting, rows in sorted(by.items()):
            assert {r["id"] for r in rows} == {r["id"] for r in scenes} and len(
                rows
            ) == len(scenes)
            n = sum(int(r["events"]) for r in rows)
            totals.append(
                {
                    "model": m,
                    "setting": setting,
                    "preselected": int(selected == setting),
                    "preselected_per_model": int(receipt["per_model"][m] == setting),
                    "seconds": secs,
                    "reply_seconds": round(sum(r["reply_seconds"] for r in scenes), 3),
                    "linear_seconds": round(linear, 3),
                    "events": n,
                    "per_wall_hour": round(n * 3600 / secs, 3),
                }
            )
            for r in rows:
                summary.append(dict(model=m, **r))
        for r in read(scores / (m + "-events.tsv")):
            end = int(r["sound_ms"]) // 10
            route = routes[r["id"]]
            events.append(
                dict(
                    model=m,
                    **r,
                    linear_at_onset=int(1 in route[max(0, end - 8) : end]),
                    linear_in_prior_2030ms=int(1 in route[max(0, end - 203) : end]),
                )
            )
    save(out / "validation.tsv", totals)
    save(out / "validation-scenes.tsv", summary)
    table(
        out / "validation-events.tsv",
        [
            "model",
            "id",
            "setting",
            "sound_ms",
            "score",
            "linear_at_onset",
            "linear_in_prior_2030ms",
        ],
        events,
    )
    save(out / "validation-inputs.tsv", scenes)
    print([r for r in totals if r["preselected"]])


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("action", choices=["choose", "qualify"])
    for name in ("run", "scores", "out"):
        p.add_argument(name, type=Path)
    p.add_argument("--diagnostics", nargs="+", type=Path, default=[])
    a = p.parse_args()
    a.out.mkdir(exist_ok=True, parents=True)
    if a.action == "choose":
        choose(a.run, a.scores, a.out, a.diagnostics)
    else:
        qualify(a.run, a.scores, a.out)


if __name__ == "__main__":
    main()
