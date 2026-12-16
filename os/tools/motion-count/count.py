#!/usr/bin/env python3
"""Jerks and stalls in a recording of the body's joints (the goal "at most 1 jerky or noisy move an
hour"). Reads files only: it talks to no lamp.

Record on the lamp (no words or pictures in these topics), copy DIR here, count, delete DIR:

    sudo lamp-bus record DIR body/joint_states body/gesture body/hand --seconds 3600
    python3 count.py DIR

A jerk: in one step (80 ms) the gap between where a joint is and where it was told to be changes by
more than STEP rad. A stick: the joint did not move while its command went on between STICK and STALL
rad: the servo's dead band under load (our test lamp, 15 Dec: the elbow holds until the command is 35 to
45 counts away, up to 2.5 s), counted with its length and size, never as a stall. A stall: the joint
did not move while its command went on more than STALL rad, past what the band holds.
Jerks and stalls within MERGE seconds are one moment; neither counts under a hand on the lamp.

NOT counted: noise (a clunk, a buzz), or anything faster than the 12.5 messages a second. STEP is not
yet checked against a person: only an hour a person marked at the desk says what they notice.

load(DIR) is shared with other counters of the same recordings (`lamp-bus record`'s files).
"""

import base64
import json
import sys
from pathlib import Path

STEP = 0.05  # rad, about 3 degrees; smooth motion on our test lamp changed the gap 0.031 at most in 60 s
STALL = 0.12  # rad, about 80 counts: clear of the dead band (largest hold seen 65 counts, 15 Dec)
STICK = 0.025  # rad, about 16 counts: a command that moved less is not a hold worth counting
GAP = 200_000  # us: two samples farther apart than this are not compared
MERGE = 2_000_000  # us


def load(directory):
    """{topic: [(at_us, payload, header)]}, each topic in time order. at_us is CLOCK_MONOTONIC."""
    topics = {}
    for path in sorted(Path(directory).glob("*.jsonl")):
        with path.open() as lines:
            for line in lines:
                entry = json.loads(line)
                if "header" not in entry:
                    continue  # the topic's declaration
                header = entry["header"]
                payload = json.loads(base64.b64decode(entry["payload_b64"]) or b"null")
                topics.setdefault(header["topic"], []).append((header["at_us"], payload, header))
    for messages in topics.values():
        messages.sort(key=lambda message: message[0])
    return topics


def events(joints):
    """[(at_us, joint, "jerk" | "stall")] from body/joint_states."""
    found = []
    held = {}  # joint -> (position, command) when it last moved
    before = None
    for at, state, _ in joints:
        rows = dict(zip(state["name"], zip(state["position"], state["commanded"])))
        if before is None or at - before[0] > GAP:
            held = dict(rows)
        else:
            for name, (position, command) in rows.items():
                was_position, was_command = before[1][name]
                if abs((position - command) - (was_position - was_command)) > STEP:
                    found.append((at, name, "jerk"))
                still_at, told = held[name]
                if position != still_at:
                    held[name] = (position, command)
                elif abs(command - told) > STALL:
                    found.append((at, name, "stall"))
                    held[name] = (position, command)
        before = (at, rows)
    return found


def sticks(joints):
    """[(at_us, joint, seconds, rad)]: a joint held still while its command went on STICK to STALL rad,
    said when it moves again (or the recording breaks): when it began, its length, the command's travel."""
    found = []
    held = {}  # joint -> [since_us, position, command when it began, widest travel, last_us]
    before = None
    for at, state, _ in joints:
        broken = before is None or at - before > GAP
        for name, position, command in zip(state["name"], state["position"], state["commanded"]):
            hold = held.get(name)
            if hold and (broken or position != hold[1]):
                if STICK <= hold[3] <= STALL:
                    found.append((hold[0], name, (hold[4] - hold[0]) / 1e6, hold[3]))
                hold = None
            if hold is None:
                held[name] = [at, position, command, 0.0, at]
            else:
                hold[3] = max(hold[3], abs(command - hold[2]))
                hold[4] = at
        before = at
    return found


def moments(found, pushes):
    """Events MERGE apart or closer, as one; those begun within MERGE of a hand's push left out."""
    merged = []
    for at, joint, kind in sorted(found):
        if merged and at - merged[-1]["to"] <= MERGE:
            merged[-1]["to"] = at
            merged[-1]["what"].add(f"{kind} {joint}")
        else:
            merged.append({"from": at, "to": at, "what": {f"{kind} {joint}"}})
    return [m for m in merged if not any(abs(m["from"] - push) <= MERGE for push in pushes)]


def count(directory):
    topics = load(directory)
    joints = topics.get("body/joint_states", [])
    seconds = sum(b[0] - a[0] for a, b in zip(joints, joints[1:]) if b[0] - a[0] <= GAP) / 1e6
    pushes = [at for at, hand, _ in topics.get("body/hand", []) if hand.get("pushed")]
    return seconds, moments(events(joints), pushes)


def stuck(directory):
    """The sticks of count's recording, those begun within MERGE of a hand's push left out."""
    topics = load(directory)
    pushes = [at for at, hand, _ in topics.get("body/hand", []) if hand.get("pushed")]
    return [s for s in sticks(topics.get("body/joint_states", [])) if not any(abs(s[0] - p) <= MERGE for p in pushes)]


def main(directory):
    seconds, found = count(directory)
    if not seconds:
        sys.exit("no body/joint_states to count")
    first = load(directory)["body/joint_states"][0][0]
    for moment in found:
        print(f"{(moment['from'] - first) / 1e6:9.1f} s  {', '.join(sorted(moment['what']))}")
    # No rate per hour: minutes of a resting lamp do not make an hour at the desk.
    stalls = sum(any(w.startswith("stall") for w in m["what"]) for m in found)
    jerks = sum(any(w.startswith("jerk") for w in m["what"]) for m in found)
    held = stuck(directory)
    for at, joint, length, rad in held:
        print(f"{(at - first) / 1e6:9.1f} s  stick {joint}: held {length:.1f} s while its command went {rad * 4096 / 6.2832:.0f} counts")
    size = f", longest {max(h[2] for h in held):.1f} s, largest {max(h[3] for h in held) * 4096 / 6.2832:.0f} counts" if held else ""
    print(f"{len(held)} sticks (held by the dead band{size}), {stalls} moments with a stall, {jerks} with a jerk, in {seconds / 60:.1f} min, not checked by a person (noise not counted)")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: count.py DIR")
    main(sys.argv[1])
