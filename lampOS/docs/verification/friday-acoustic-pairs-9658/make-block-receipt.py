"""Bind one observed Friday arm and its local lamp ledger to offline scoring files."""

import argparse
import hashlib
import json
from pathlib import Path
import sys


def source_file(path):
    raw = path.read_bytes()
    return json.loads(raw), {
        "file": str(path.resolve()),
        "sha256": hashlib.sha256(raw).hexdigest(),
    }


def receipt(
    score, order, block, planned_arm, actual_arm, kit, room_file, facts_file=None
):
    scheduled = {
        r["clip"]: r for r in order if r["block"] == block and r["arm"] == planned_arm
    }
    if not scheduled:
        raise ValueError("no such planned block and arm")
    plays, unplayed = score.ledger(kit, "s0")
    room, descriptor = source_file(room_file)
    if (room["segment"], room["scorer"], room["played"], room["unplayed"]) != (
        "s0",
        "5657c4f81",
        len(plays),
        unplayed,
    ):
        raise ValueError("room export and executed ledger disagree")
    groups = score.bus_by_play(kit / "s0", plays)
    expected = {
        (head["boot"], head["seq"], body["request"], play["n"], play["id"])
        for play, group in zip(plays, groups, strict=True)
        for head, body in group["voice/turn"]
        if body.get("verdict") == "answered"
    }
    reported = [
        (r["boot"], r["verdict_seq"], r["request"], r["play"], r["clip"])
        for r in room["answered"]
        if r.get("play") is not None
    ]
    if len(reported) != len(set(reported)) or set(reported) != expected:
        raise ValueError("room verdict identity or play differs from native bus")
    result = {"plays": [], "room": descriptor}
    for play in plays:
        planned = scheduled.get(play["id"])
        if planned is None:
            raise ValueError("recorded clip outside the selected block and planned arm")
        result["plays"].append(
            {
                "local_play": play["n"],
                "attempt": planned["attempt"],
                "clip": play["id"],
                "arm": actual_arm,
            }
        )
    attempts = [r["attempt"] for r in result["plays"]]
    if attempts != sorted(set(attempts)):
        raise ValueError(
            "a repeated or reordered clip cannot identify the frozen schedule"
        )
    if facts_file is not None:
        data, result["facts"] = source_file(facts_file)
        if "room_sha256" in data and data["room_sha256"] != descriptor["sha256"]:
            raise ValueError("quality export came from different room bytes")
        bound_keys = {(r[0], r[2], r[3], r[1]) for r in reported}
        local_keys = {(r[2], r[3], r[1]) for r in reported}
        if any(
            (f["request"], f["play"], f["verdict_seq"]) not in local_keys
            or (
                "boot" in f
                and (f["boot"], f["request"], f["play"], f["verdict_seq"])
                not in bound_keys
            )
            for f in data["rows"]
        ):
            raise ValueError("quality verdict does not belong to this recording")
    return result


if __name__ == "__main__":
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("scorer_dir", type=Path)
    args.add_argument("order", type=Path)
    args.add_argument("block", type=int)
    args.add_argument("planned_arm", choices=("off", "on"))
    args.add_argument("observed_arm", choices=("off", "on", "unknown"))
    args.add_argument("block_kit", type=Path)
    args.add_argument("room", type=Path)
    args.add_argument("facts", type=Path, nargs="?")
    a = args.parse_args()
    sys.path.insert(0, str(a.scorer_dir.resolve()))
    if (
        hashlib.sha256((a.scorer_dir / "score.py").read_bytes()).hexdigest()
        != "96838866cf348f09f0049c5e79b2db42adda4cffc9b039a0cc72e19417a4dad0"
    ):
        raise SystemExit("expected scorer 5657c4f81")
    import score

    result = receipt(
        score,
        json.loads(a.order.read_text()),
        a.block,
        a.planned_arm,
        None if a.observed_arm == "unknown" else a.observed_arm,
        a.block_kit,
        a.room,
        a.facts,
    )
    print(json.dumps(result, indent=2))
