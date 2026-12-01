"""Compare switch-off and switch-on JSONL files from turn_end_replay."""
from collections import Counter
import json
import math
from pathlib import Path
import sys


def load(path):
    rows = {}
    with Path(path).open() as stream:
        for line in stream:
            row = json.loads(line)
            if row["dials"] == "after":
                key = row["clip"]
                if key in rows:
                    raise ValueError(f"duplicate clip {key}")
                rows[key] = row["turns"]
    return rows


def report(keys, before, after):
    waits = [[], []]
    faster = 0
    flushes = []
    splits = [0, 0]
    new = []
    for key in keys:
        boundaries = []
        ends = []
        for index, turns in enumerate([before[key], after[key]]):
            if not turns:
                raise ValueError(f"{key}: missing final End")
            waits[index].append(turns[-1]["silence_ms"])
            ends.append(turns[-1]["end_ms"])
            cuts = Counter(t["end_ms"] - t["silence_ms"] for t in turns[:-1])
            boundaries.append(cuts)
            splits[index] += cuts.total()
        if boundaries[1] - boundaries[0]:
            new.append(key)
        faster += ends[1] < ends[0]
        last = after[key][-1]
        if "called_flush_at_ms" in last:
            flushes.append(last["end_ms"] - last["called_flush_at_ms"])
    def percentiles(samples):
        ordered = sorted(samples)
        return [ordered[math.ceil(len(ordered)*q) - 1] for q in (0.5, 0.9)]
    return dict(lines=len(keys), off_p50_p90=percentiles(waits[0]), on_p50_p90=percentiles(waits[1]),
                faster=faster, flushed=len(flushes),
                lead_ms=percentiles(flushes) if flushes else [], internal_splits=splits, new_splits=new)


if __name__ == "__main__":
    before, after = map(load, sys.argv[1:3])
    if before.keys() != after.keys():
        raise ValueError("unpaired inputs")
    groups = {
        "A": [k for k in before if k.startswith("A")],
        "C seeds": [k for k in before if k.endswith(".seed")],
        "C follows": [k for k in before if k.startswith("C") and not k.endswith(".seed")],
        "B": [k for k in before if k.startswith("B")],
        "A/C": [k for k in before if k.startswith(("A", "C"))],
        "opening calls": [k for k in before if k.startswith("A") or k.endswith(".seed")],
        "all": list(before),
    }
    for label, keys in groups.items():
        if keys:
            print(label, json.dumps(report(keys, before, after)))
