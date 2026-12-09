"""Build Friday's frozen three-arm order, rotated case by case.

Primary: the 37 clips of the original 74-attempt order, each played once in
every arm. Clips go in triples (x, y, z); the nine cases of a triple are
x-A y-B z-C, x-B y-C z-A, x-C y-A z-B, so the arm sequence runs A B C, B C A,
C A B and each clip's three plays sit three cases apart. A triple's arm order
starts one arm later than the previous triple's. The last, single clip plays
in its rotation's order.

Reserve: the frozen 20 candidate reserve clips plus the next 4 eligible bank
questions, each played in both goal arms, end and pause, in pairs of clips
(x-P y-Q x-Q y-P) with the starting arm alternating between pairs.
"""

import csv
import hashlib
import json
import sys
from pathlib import Path

BASE = Path(__file__).resolve().parent
ARMS = ("off", "end", "pause")
GOAL = ("end", "pause")
ORDER_SHA = "444a3be90a4daba811d4f47ddeec741a97ce8c0f4fbd3f7ee56b4ddd89f0a4ed"
RESERVE_SHA = "b066f1385feb95b20a62c2b4894f1a62731dad0f382d921a1fef613f0bb36593"
QUESTIONS_SHA = "1ec7cbb7cdd406c3bae8f0dd1ed5cba26184c73141d6c11a8450be46e2a403ac"
EXTRA = 4


def pinned(name, digest):
    data = (BASE / name).read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"unexpected {name}")
    return data


def build():
    original = json.loads(pinned("friday-order.json", ORDER_SHA))
    reserve = json.loads(pinned("friday-reserve-proposal.json", RESERVE_SHA))
    bank = list(
        csv.DictReader(
            pinned("question-plays.tsv", QUESTIONS_SHA).decode().splitlines(),
            delimiter="\t",
        )
    )
    clips, seen = [], set()
    for row in original:
        if row["clip"] not in seen:
            seen.add(row["clip"])
            clips.append(
                dict(s0_play=row["s0_play"], clip=row["clip"], direct_rule=row["direct_rule"])
            )
    if len(clips) != 37:
        raise ValueError("expected 37 primary clips")
    used = seen | {r["clip"] for r in reserve}
    extra = [
        dict(s0_play=int(r["play"]), clip=r["clip"])
        for r in bank
        if int(r["play"]) > reserve[-1]["bank_play"] and r["clip"] not in used
    ][:EXTRA]
    spare = [dict(s0_play=r["bank_play"], clip=r["clip"]) for r in reserve] + extra
    if len(extra) != EXTRA or len({r["clip"] for r in spare}) != len(spare):
        raise ValueError("reserve clips are not distinct")

    cases = []
    groups = [clips[i : i + 3] for i in range(0, 33, 3)] + [clips[33:]]
    for g, group in enumerate(groups):
        shift = g % 3
        for rnd in range(3):
            for i, clip in enumerate(group):
                arm = ARMS[(shift + rnd + i) % 3]
                cases.append(dict(phase="primary", arm=arm, **clip))
    for g, start in enumerate(range(0, len(spare), 2)):
        x, y = spare[start : start + 2]
        p, q = GOAL if g % 2 == 0 else GOAL[::-1]
        for clip, arm in ((x, p), (y, q), (x, q), (y, p)):
            cases.append(dict(phase="reserve", arm=arm, direct_rule=None, **clip))
    for n, case in enumerate(cases, 1):
        case["attempt"] = n
    check(cases)
    return [
        {k: c[k] for k in ("attempt", "phase", "arm", "s0_play", "clip", "direct_rule")}
        for c in cases
    ]


def check(cases):
    primary = [c for c in cases if c["phase"] == "primary"]
    if len(primary) != 111 or len(cases) != 159:
        raise ValueError("unexpected case count")
    for clip in {c["clip"] for c in primary}:
        if sorted(c["arm"] for c in primary if c["clip"] == clip) != sorted(ARMS):
            raise ValueError("a primary clip misses an arm")
    for clip in {c["clip"] for c in cases if c["phase"] == "reserve"}:
        arms = [c["arm"] for c in cases if c["clip"] == clip]
        if sorted(arms) != sorted(GOAL):
            raise ValueError("a reserve clip misses a goal arm")
    for a, b in zip(cases, cases[1:]):
        if a["clip"] == b["clip"]:
            raise ValueError("a clip repeats in consecutive cases")


if __name__ == "__main__":
    json.dump(build(), sys.stdout, indent=1)
    print()
