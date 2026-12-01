"""Compare the paired product-dial rows from turn_end_replay."""
from collections import Counter
import json
import math
import sys
from pathlib import Path


def waits(values):
    if not values:
        return None
    values = sorted(values)
    return dict(mean=round(sum(values) / len(values), 2),
                p50=values[math.ceil(0.5 * len(values)) - 1],
                p90=values[math.ceil(0.9 * len(values)) - 1])


def score(clips, rows):
    off_wait, on_wait = [], []
    off_cuts = on_cuts = faster_finished = missing_end = 0
    extra_checks = 0
    new_splits, earlier_unfinished = [], []
    for clip in clips:
        key = clip["id"]
        stock, late = (rows[key, arm] for arm in ("stock", "late"))
        extra_checks += len(late["verdicts"]) - len(stock["verdicts"])
        off, on = stock["turns"], late["turns"]
        # Identify a split by the last speech block before it. Moving an End
        # within the same pause leaves that speech boundary unchanged.
        def splits(turns):
            return Counter(t["end_ms"] - t["silence_ms"] for t in turns[:-1])
        a, b = splits(off), splits(on)
        off_cuts += a.total()
        on_cuts += b.total()
        if b - a:
            new_splits.append(key)
        if not off or not on:
            missing_end += 1
            if bool(off) != bool(on):
                raise ValueError(f"{key}: one arm missed the whole clip")
            continue
        sooner = on[-1]["end_ms"] < off[-1]["end_ms"]
        if clip["finished"]:
            off_wait.append(off[-1]["silence_ms"])
            on_wait.append(on[-1]["silence_ms"])
            faster_finished += sooner
        elif sooner:
            earlier_unfinished.append(key)
    return dict(clips=len(clips), finished_with_end=len(off_wait), missing_end=missing_end,
                off_ms=waits(off_wait), on_ms=waits(on_wait), faster_finished=faster_finished,
                off_splits=off_cuts, on_splits=on_cuts, extra_checks=extra_checks, new_splits=new_splits,
                earlier_unfinished=earlier_unfinished)


if __name__ == "__main__":
    clips = json.loads(Path(sys.argv[1]).read_text())
    rows = {}
    for filename in sys.argv[2:]:
        with open(filename) as stream:
            for line in stream:
                row = json.loads(line)
                if row["dials"] == "after":
                    key = (row["clip"], row["profile"])
                    if key in rows:
                        raise ValueError(f"duplicate {key}")
                    rows[key] = row
    for group in sorted({clip["group"] for clip in clips}):
        print(group, json.dumps(score([c for c in clips if c["group"] == group], rows)))
