#!/usr/bin/env python3
"""Count how often the lamp looks at a person who talks to it (body goal 1).

Record on the lamp, then count the folder (it only reads):

    sudo lamp-bus --root /run/lampos-bus record DIR body/joint_states \\
        humans/faces/tracked voice/activity voice/state name/heard --seconds 900
    count.py DIR

One spoken turn is one `voice/activity` turn in which the person spoke: the voice says
it only while it is listening and can keep what it hears, so a television or talk the
lamp is not listening to is no turn here. Output is times and counts only. The raw
recording holds no words or pictures; delete it once counted.

A count from a recording of a person talking to a lamp is the measurement. A count from
the simulator or a played clip is not.
"""

from __future__ import annotations

import base64
import json
import statistics
import sys
from pathlib import Path

# gaze.rs `NEAR`: a face this near the middle (half-picture units) is looked at already.
NEAR_ACROSS, NEAR_DOWN = 0.15, 0.20
# sight.rs `LEAST_SIZE`: a smaller face is somebody across the room.
LEAST_SIZE = 0.15
WITHIN_US = 1_000_000  # the goal: turned to them within a second
BEFORE_US = 2_000_000  # how far back a face still says where the person was
KEEP_SHARE = 0.8  # of the looks while they talk, after the first second
MOVED_RAD = 0.02  # a commanded change this large is the head setting off
BACK_RAD = 0.05  # this near the pose before the turn is "let go"
LET_GO_WITHIN_US = 15_000_000
HEAD = ("base_yaw", "head_pitch")


def load(folder: Path) -> dict[str, list[tuple[int, dict]]]:
    """`lamp-bus record`'s files as {topic: [(monotonic at_us, payload), ...]}, in time order."""
    topics: dict[str, list[tuple[int, dict]]] = {}
    for path in sorted(Path(folder).glob("*.jsonl")):
        with path.open() as lines:
            for line in lines:
                row = json.loads(line)
                if "header" not in row:  # the declaration line
                    continue
                header = row["header"]
                payload = json.loads(base64.b64decode(row["payload_b64"]) or b"null")
                if payload is None:
                    continue
                topics.setdefault(header["topic"], []).append((header["at_us"], payload))
    for rows in topics.values():
        rows.sort(key=lambda row: row[0])
    return topics


def nearest_face(faces: dict) -> tuple[float, float] | None:
    """The face the body would look at: the largest near one, as (across, down) from the middle."""
    near = [f for f in faces.get("faces", []) if f["ymax"] - f["ymin"] >= LEAST_SIZE]
    if not near:
        return None
    face = max(near, key=lambda f: (f["xmax"] - f["xmin"]) * (f["ymax"] - f["ymin"]))
    return face["xmin"] + face["xmax"] - 1.0, face["ymin"] + face["ymax"] - 1.0


def centred(at: tuple[float, float]) -> bool:
    return abs(at[0]) <= NEAR_ACROSS and abs(at[1]) <= NEAR_DOWN


def turns(activity: list[tuple[int, dict]]) -> list[tuple[int, int]]:
    """(onset, last speech) of every turn in which the person spoke."""
    spoken: dict[tuple[str, int], list[int]] = {}
    for at_us, said in activity:
        if said["speaking"]:
            spoken.setdefault((said["session_id"], said["turn"]), []).append(at_us)
    return sorted((min(times), max(times)) for times in spoken.values())


def head(joints: dict) -> dict[str, float]:
    goals = joints.get("commanded") or joints["position"]
    return {name: goal for name, goal in zip(joints["name"], goals) if name in HEAD}


def one_turn(onset: int, end: int, faces: list, joints: list) -> dict:
    seen = [(at, nearest_face(f)) for at, f in faces]
    before = [face for at, face in seen if onset - BEFORE_US <= at <= onset]
    looks_before = len(before)
    before = [face for face in before if face]
    during = [(at, face) for at, face in seen if onset < at <= max(end, onset + WITHIN_US)]
    result: dict = {"onset_us": onset, "talk_s": round((end - onset) / 1e6, 2)}
    if not looks_before and not during:
        return result | {"kind": "no eyes"}
    if not before and not any(face for _, face in during):
        return result | {"kind": "out of view"}

    already = bool(before) and centred(before[-1])
    first = next((at for at, face in during if face and centred(face)), None)
    in_time = already or (first is not None and first - onset <= WITHIN_US)
    later = [face for at, face in during if at > onset + WITHIN_US]
    kept = sum(1 for face in later if face and centred(face)) / len(later) if later else None

    rest = [head(j) for at, j in joints if at <= onset]
    moved = None
    if rest:
        moved = next(
            (at for at, j in joints
             if onset < at <= onset + 5_000_000
             and any(abs(v - rest[-1][n]) > MOVED_RAD for n, v in head(j).items())),
            None,
        )
    let_go = None
    if rest and moved is not None:
        let_go = next(
            (at for at, j in joints
             if end < at <= end + LET_GO_WITHIN_US
             and all(abs(v - rest[-1][n]) <= BACK_RAD for n, v in head(j).items())),
            None,
        )
    return result | {
        "kind": "seen",
        "already": already,
        "within_1s": in_time,
        "centred_s": None if already or first is None else round((first - onset) / 1e6, 2),
        "moved_s": None if moved is None else round((moved - onset) / 1e6, 2),
        "kept": None if kept is None else round(kept, 2),
        "right": in_time and (kept is None or kept >= KEEP_SHARE),
        "let_go_s": None if let_go is None else round((let_go - end) / 1e6, 2),
        "turned": moved is not None,
    }


def count(topics: dict) -> dict:
    faces = topics.get("humans/faces/tracked", [])
    joints = topics.get("body/joint_states", [])
    rows = [one_turn(o, e, faces, joints) for o, e in turns(topics.get("voice/activity", []))]
    seen = [r for r in rows if r["kind"] == "seen"]

    def median(key: str) -> float | None:
        values = [r[key] for r in seen if r.get(key) is not None]
        return round(statistics.median(values), 2) if values else None

    return {
        "turns": len(rows),
        "no_eyes": sum(r["kind"] == "no eyes" for r in rows),
        "out_of_view": sum(r["kind"] == "out of view" for r in rows),
        "in_view": len(seen),
        "right": sum(r["right"] for r in seen),
        "within_1s": sum(r["within_1s"] for r in seen),
        "already_looking": sum(r["already"] for r in seen),
        "median_head_sets_off_s": median("moved_s"),
        "median_centred_s": median("centred_s"),
        "median_let_go_s": median("let_go_s"),
        "rows": rows,
    }


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    result = count(load(Path(sys.argv[1])))
    for row in result.pop("rows"):
        print(json.dumps(row))
    print(json.dumps(result))
    if result["turns"]:
        print(
            f"looked at you: {result['right']} of {result['turns']} turns "
            f"({100 * result['right'] / result['turns']:.0f}%); "
            f"talker out of view: {result['out_of_view']} of {result['turns']}; "
            f"no camera data: {result['no_eyes']}"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
