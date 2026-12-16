#!/usr/bin/env python3
"""Visible holds in a recording of the body's joints: how long a joint stands still while it is being told to move.
Reads files only: it talks to no lamp.

    python3 visible_hold.py DIR [DIR ...]      DIR = a `lamp-bus record` folder with body/joint_states

A visible hold: the measured joint stays within STILL counts of where the hold began for HOLD seconds or more, while its
COMMAND moves TRAVEL counts or more over the hold. Per run it prints, for the elbow and the shoulder: the number of holds, the
time spent in holds against the time recorded, the longest hold, and the gap between command and joint at the moment each hold
lets go (median and worst), in counts (4096 to a turn).

It measures against the COMMAND (`commanded` in body/joint_states), which with the arm lead is the scene's path plus the lead.
The first version of this measure (15 Dec, a scratchpad script lost in a laptop restart) measured against the scene's own path,
which a recording does not hold: to count that, the body would have to publish the path it was given beside the command. So the
numbers here are LOOSER than the 15 Dec figures ("elbow still 24-25 s of 65 s without the lead, 3-5 s with") and are only
comparable with themselves: same code, same recordings, both sides of an A/B. Not checked by a person.
"""

import sys
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).parent))
import count

COUNTS = 4096 / 6.2832  # counts per radian
STILL = 1.5  # counts: the joint has not moved if it is within this of where the hold began
HOLD = 0.24  # s: a still shorter than this is not a hold
TRAVEL = 15.0  # counts: the command must move at least this far during the hold
JOINTS = ("elbow", "shoulder")


def holds(joints, name):
    """[(start_us, seconds, travel counts, gap counts at release)] for one joint of body/joint_states messages."""
    found = []
    start = None  # [at, position, low command, high command, last at, last command, last position]
    before = None

    def close():
        if start and start[4] - start[0] >= HOLD * 1e6 and start[3] - start[2] >= TRAVEL:
            found.append((start[0], (start[4] - start[0]) / 1e6, start[3] - start[2], abs(start[5] - start[6])))

    for at, state, _ in joints:
        i = state["name"].index(name)
        position = state["position"][i] * COUNTS
        command = state["commanded"][i] * COUNTS
        broken = before is not None and at - before > count.GAP
        if start and (broken or abs(position - start[1]) > STILL):
            close()
            start = None
        if start is None:
            start = [at, position, command, command, at, command, position]
        else:
            start[2] = min(start[2], command)
            start[3] = max(start[3], command)
            start[4], start[5], start[6] = at, command, position
        before = at
    close()
    return found


def report(directory):
    joints = count.load(directory).get("body/joint_states", [])
    seconds = sum(b[0] - a[0] for a, b in zip(joints, joints[1:]) if b[0] - a[0] <= count.GAP) / 1e6
    out = []
    for name in JOINTS:
        found = holds(joints, name)
        gaps = sorted(h[3] for h in found)
        out.append(
            f"{name}: {len(found)} holds, still {sum(h[1] for h in found):.1f} s of {seconds:.0f}, "
            f"longest {max((h[1] for h in found), default=0):.1f} s, "
            f"gap at release median {gaps[len(gaps) // 2] if gaps else 0:.0f} worst {gaps[-1] if gaps else 0:.0f} counts"
        )
    return " | ".join(out)


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    for directory in sys.argv[1:]:
        print(f"{Path(directory).name}: {report(directory)}")
