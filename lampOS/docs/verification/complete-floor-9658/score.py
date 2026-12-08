"""Compare 400/350 ms turn_end_replay profiles on exactly the same clips."""

import argparse
import gzip
import json
import statistics
from collections import Counter
from pathlib import Path


def boundaries(turns):
    # Identify a pause by the end of detected speech, which is independent
    # of the selected silence floor. Score the final detected End separately.
    return Counter(t["end_ms"] - t["silence_ms"] for t in turns[:-1])


def score(clips, lines, group=None):
    pairs = {"stock": {}, "trial": {}}
    for line in lines:
        row = json.loads(line)
        if row["dials"] != "after":
            continue
        arm = pairs[row["profile"]]
        if row["clip"] in arm:
            raise ValueError("duplicate clip in arm")
        arm[row["clip"]] = row["turns"]
    ids = {clip["id"] for clip in clips}
    if len(ids) != len(clips) or any(set(arm) != ids for arm in pairs.values()):
        raise ValueError("unmatched replay inputs")
    counts = Counter()
    finished_waits = {arm: [] for arm in pairs}
    gains = []
    for clip in clips:
        if group is not None and clip["group"] != group:
            continue
        before, after = (pairs[arm][clip["id"]] for arm in ("stock", "trial"))
        counts["clips"] += 1
        if not before or not after:
            counts["missing_endpoint"] += 1
            continue
        old, new = boundaries(before), boundaries(after)
        counts["stock_splits"] += old.total()
        counts["trial_splits"] += new.total()
        counts["added_boundaries"] += (new - old).total()
        counts["removed_boundaries"] += (old - new).total()
        counts["clips_with_new_splits"] += bool(new - old)
        gain = before[-1]["end_ms"] - after[-1]["end_ms"]
        if clip.get("finished", True):
            finished_waits["stock"].append(before[-1]["silence_ms"])
            finished_waits["trial"].append(after[-1]["silence_ms"])
            gains.append(gain)
        else:
            counts["unfinished_clips"] += 1
            counts["unfinished_ending_earlier"] += gain > 0
    return {
        "counts": dict(counts),
        "finished": len(gains),
        "finished_ending_earlier": sum(g > 0 for g in gains),
        "finished_ending_later": sum(g < 0 for g in gains),
        "median_paired_gain_ms": statistics.median(gains) if gains else None,
        "mean_paired_gain_ms": round(statistics.mean(gains), 2) if gains else None,
        "median_wait_ms": {
            arm: statistics.median(waits) if waits else None
            for arm, waits in finished_waits.items()
        },
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest", type=Path)
    parser.add_argument("replay", type=Path)
    parser.add_argument("--group", help="Restrict the summary to one manifest group.")
    args = parser.parse_args()
    clips = json.loads(args.manifest.read_text())
    if args.group is not None and args.group not in {c.get("group") for c in clips}:
        parser.error("group absent from manifest")
    opener = gzip.open if args.replay.suffix == ".gz" else open
    with opener(args.replay, "rt") as log:
        print(json.dumps(score(clips, log, args.group), indent=2))
