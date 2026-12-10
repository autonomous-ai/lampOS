"""Build Friday's frozen three-arm order, rotated in blocks of about three
cases (the first builder, 10 Dec 12:59): the voice restarts, behind the 10 Dec
guard, once a block, not once a case.

Primary: the 37 clips of the original 74-attempt order, each played once in
every arm. Clips go in groups of three (the last group four). A group's
clips play as three blocks, one per arm, each block the group rotated one
further (x y z, then y z x, then z x y), so no clip repeats in consecutive
cases and each clip's three plays sit about a block apart. The groups' arm
orders cycle through all six orders of the three arms, shuffled with a fixed
seed, and no arm's block follows a block of the same arm.

Reserve: the frozen 20 candidate reserve clips plus the next 4 eligible bank
questions, each played in both goal arms, end and pause: groups of three
clips, two blocks a group (end and pause, the first arm alternating, never
the arm just played).

Every case carries its `block`; a restart comes only where the block changes.
"""

import csv
import hashlib
import itertools
import json
import random
import sys
from pathlib import Path

BASE = Path(__file__).resolve().parent
ARMS = ("off", "end", "pause")
GOAL = ("end", "pause")
ORDER_SHA = "444a3be90a4daba811d4f47ddeec741a97ce8c0f4fbd3f7ee56b4ddd89f0a4ed"
RESERVE_SHA = "b066f1385feb95b20a62c2b4894f1a62731dad0f382d921a1fef613f0bb36593"
QUESTIONS_SHA = "1ec7cbb7cdd406c3bae8f0dd1ed5cba26184c73141d6c11a8450be46e2a403ac"
EXTRA = 4
SEED = 9658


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

    cases, blocks = [], []

    def block(arm, phase, clips_in_order, **extra):
        blocks.append(arm)
        for clip in clips_in_order:
            cases.append(dict(phase=phase, arm=arm, block=len(blocks), **extra, **clip))

    rng = random.Random(SEED)
    groups = [clips[i : i + 3] for i in range(0, 33, 3)] + [clips[33:]]
    orders = list(itertools.permutations(ARMS)) * 2  # 12 groups, each order twice
    rng.shuffle(orders)
    for group, arms in zip(groups, orders):
        if blocks and arms[0] == blocks[-1]:
            arms = arms[1:] + arms[:1]  # never the arm just played
        for r, arm in enumerate(arms):
            block(arm, "primary", group[r:] + group[:r])
    spare_groups = [spare[i : i + 3] for i in range(0, len(spare), 3)]
    for g, group in enumerate(spare_groups):
        arms = GOAL if g % 2 == 0 else GOAL[::-1]
        if arms[0] == blocks[-1]:
            arms = arms[::-1]
        for r, arm in enumerate(arms):
            block(arm, "reserve", group[r:] + group[:r], direct_rule=None)
    for n, case in enumerate(cases, 1):
        case["attempt"] = n
    check(cases)
    return [
        {k: c[k] for k in ("attempt", "block", "phase", "arm", "s0_play", "clip", "direct_rule")}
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
        if a["block"] == b["block"] and a["arm"] != b["arm"]:
            raise ValueError("a block holds two arms")
        if a["block"] != b["block"] and a["arm"] == b["arm"]:
            raise ValueError("an arm's block follows a block of the same arm")
    sizes = [sum(1 for c in cases if c["block"] == b) for b in {c["block"] for c in cases}]
    if min(sizes) < 3 or max(sizes) > 4:
        raise ValueError("a block is not three or four cases")


if __name__ == "__main__":
    json.dump(build(), sys.stdout, indent=1)
    print()
