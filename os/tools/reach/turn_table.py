"""Add the version 2 `turn_cases` to pose-table.json from a version 2 map (PR 2 of #7513).

    python3 turn_table.py MAP_V2.json [--table pose-table.json]

Each case: a pose (map counts: shoulder, elbow, pitch) and a turn (yaw, roll), with the answers every reader must give:
`outside_0` / `outside_48` (turn_outside at no margin and at the 48-count margin) and `yaw_0`, `yaw_48`, `roll_0`, `roll_48`
(turn_limits: [low, high] or null). The cases: the stand with the turn at home and far round each way, the same at a high and a low
pitch, a run's end at the margin, and the folded pose. This file is the Python reference writing of the rules, apart from the page
guard's (`reach-guard.js`) and the body's (`reach_map.rs`), which must agree with it by `test_reach.py`.
"""
from __future__ import annotations

import argparse
import json

MAPPED = ("shoulder", "elbow", "pitch")


def nearest(axis: list[float], value: float) -> int:
    at = 0
    for i in range(1, len(axis)):
        if abs(axis[i] - value) < abs(axis[at] - value):
            at = i
    return at


def safe_at(m: dict, pose: dict) -> bool:
    runs = m["safe_pitch_runs"][nearest(m["axes"]["shoulder"], pose["shoulder"])][nearest(m["axes"]["elbow"], pose["elbow"])]
    p = pose["pitch"]
    return m["axes"]["pitch"][0] <= p <= m["axes"]["pitch"][-1] and any(lo <= p <= hi for lo, hi in runs)


def turn_runs(m: dict, pose: dict, joint: str) -> list:
    t = m["turn"]
    table = t["safe_yaw_runs"] if joint == "yaw" else t["safe_roll_runs"]
    return table[nearest(t["axes"]["shoulder"], pose["shoulder"])][nearest(t["axes"]["elbow"], pose["elbow"])][nearest(t["axes"]["pitch"], pose["pitch"])]


def turn_limits(m: dict, pose: dict, turn: dict, joint: str, shrink: float):
    if "turn" not in m or not safe_at(m, pose):
        return None
    at = turn[joint]
    for lo, hi in turn_runs(m, pose, joint):
        if lo <= at <= hi:
            return [min(at, lo + shrink), max(at, hi - shrink)]
    return None


def turn_outside(m: dict, pose: dict, turn: dict, shrink: float) -> bool:
    if "turn" not in m:
        return False
    if not safe_at(m, pose):
        return True
    return not all(any(lo + shrink <= turn[j] <= hi - shrink for lo, hi in turn_runs(m, pose, j)) for j in ("yaw", "roll"))


def cases(m: dict) -> list[dict]:
    home = m["turn"]["home"]
    stand = {"shoulder": 2657.0, "elbow": 2602.0, "pitch": 1772.0}
    poses = {"stand": stand, "stand_pitch_down_60deg": {**stand, "pitch": 1772.0 + 683.0}, "stand_pitch_up_20deg": {**stand, "pitch": 1772.0 - 228.0},
             "arm_low": {**stand, "shoulder": 2400.0, "elbow": 2300.0}, "folded": {"shoulder": 2048.0, "elbow": 2047.0, "pitch": 1950.0}}
    out = []
    for name, pose in poses.items():
        turns = {"home": dict(home), "yaw_right_90": {**home, "yaw": home["yaw"] + 1024.0}, "yaw_left_90": {**home, "yaw": home["yaw"] - 1024.0},
                 "roll_right_60": {**home, "roll": home["roll"] + 683.0}, "roll_left_60": {**home, "roll": home["roll"] - 683.0}}
        # A run's end at the margin: the yaw run at home's end, 40 counts in (inside at 0, outside at 48), when there is one.
        run = turn_limits(m, pose, home, "yaw", 0.0)
        if run:
            turns["yaw_run_end_40_in"] = {**home, "yaw": run[1] - 40.0}
        for tname, turn in turns.items():
            out.append({"name": f"{name}/{tname}", "pose": pose, "turn": turn,
                        "outside_0": turn_outside(m, pose, turn, 0.0), "outside_48": turn_outside(m, pose, turn, 48.0),
                        **{f"{j}_{s}": turn_limits(m, pose, turn, j, float(s)) for j in ("yaw", "roll") for s in (0, 48)}})
    return out


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("map")
    ap.add_argument("--table", default="pose-table.json")
    args = ap.parse_args()
    m = json.load(open(args.map))
    if m.get("version") != 2 or "turn" not in m:
        ap.error("not a version 2 map")
    table = json.load(open(args.table))
    table["turn_cases"] = cases(m)
    table["turn_about"] = ("Version 2 (the turn block): turn_outside at 0 and 48 counts of margin, and turn_limits for the yaw and the roll at 0 and 48, "
                           "each [low, high] in map counts or null; poses and turns in the map's counts.")
    json.dump(table, open(args.table, "w"), indent=1)
    print(f"{len(table['turn_cases'])} turn cases written to {args.table}")


if __name__ == "__main__":
    main()
