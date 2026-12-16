#!/usr/bin/env python3
"""The unwanted-reply count for a real-use hour (#9697 goal 2, REAL-USE 1,
pre-registered c7623384444), from a table of answers and an optional tally.

Word-free: it reads times, why-codes and counts, and prints only numbers.

    python3 -I realuse_floor.py ANSWERS.tsv LINK_UP_MINUTES [TALLY.tsv]

ANSWERS.tsv has a header and one row per answer the lamp played, in any
order, tab-separated:

    t  why  present  faces

t is the answer's start in seconds (any fixed origin); why is the journal's
why-code (SIMPLE_CALLED, SIMPLE_GOING_ON, SIMPLE_HEARD_CALL,
SIMPLE_AFTER_THE_CALL, or a quiet-path code beginning `quiet`); present is 1
when `room/presence` said someone at that moment, else 0; faces is the
number of faces in view.

TALLY.tsv (optional) has a header `t` and one row per tick a person at the
desk made for a reply nobody asked for, on the same clock.

The word-free floor counts an answer as unwanted when it is:
- a call (SIMPLE_CALLED or a quiet-path open) with nobody present and no
  face in view;
- a SIMPLE_GOING_ON answer that goes on from an unwanted answer (the answer
  before it in time); or
- a SIMPLE_GOING_ON answer with nobody present.
A tally tick matched to an answer within 5 s makes that answer unwanted too;
each answer takes at most one tick, the nearest. Ticks with no answer within
5 s are printed and not counted. The rate is over the link-up minutes, with
the exact one-sided 95% Poisson upper bound.
"""

import csv
import math
import sys

MATCH_S = 5.0
CALLS = ("SIMPLE_CALLED",)


def upper95(k, hours):
    """The rate whose Poisson chance of k or fewer in `hours` is 0.05."""
    def cdf(mu):
        term, total = math.exp(-mu), 0.0
        for i in range(k + 1):
            if i:
                term *= mu / i
            total += term
        return total
    lo, hi = 0.0, 50.0 + 10 * k
    for _ in range(200):
        mid = (lo + hi) / 2
        if cdf(mid) > 0.05:
            lo = mid
        else:
            hi = mid
    return hi / hours


def is_call(why):
    return why in CALLS or why.startswith("quiet")


def floor_marks(answers):
    """For answers sorted by time, which are unwanted by the floor alone."""
    marks = []
    for i, a in enumerate(answers):
        alone = not a["present"] and a["faces"] == 0
        if is_call(a["why"]):
            marks.append(alone)
        elif a["why"] == "SIMPLE_GOING_ON":
            marks.append(not a["present"] or (i > 0 and marks[i - 1]))
        else:
            marks.append(False)
    return marks


def match_ticks(answers, ticks):
    """Each tick to the nearest answer within MATCH_S not yet taken."""
    taken, unmatched = set(), []
    for t in sorted(ticks):
        best = None
        for i, a in enumerate(answers):
            d = abs(a["t"] - t)
            if i not in taken and d <= MATCH_S and (best is None or d < best[0]):
                best = (d, i)
        if best is None:
            unmatched.append(t)
        else:
            taken.add(best[1])
    return taken, unmatched


def main(argv):
    if len(argv) not in (3, 4):
        raise SystemExit(__doc__)
    with open(argv[1], newline="") as f:
        answers = sorted(
            ({"t": float(r["t"]), "why": r["why"], "present": r["present"] == "1",
              "faces": int(r["faces"])} for r in csv.DictReader(f, delimiter="\t")),
            key=lambda a: a["t"])
    minutes = float(argv[2])
    ticks = []
    if len(argv) == 4:
        with open(argv[3], newline="") as f:
            ticks = [float(r["t"]) for r in csv.DictReader(f, delimiter="\t")]
    marks = floor_marks(answers)
    ticked, unmatched = match_ticks(answers, ticks)
    by_why = {}
    for a in answers:
        by_why[a["why"]] = by_why.get(a["why"], 0) + 1
    floor = sum(marks)
    unwanted = sum(1 for i, m in enumerate(marks) if m or i in ticked)
    hours = minutes / 60
    for why in sorted(by_why):
        print(f"  WHY {why} answers={by_why[why]}")
    print(f"  TALLY ticks={len(ticks)} matched={len(ticked)} unmatched={len(unmatched)} "
          f"ticked_not_floor={sum(1 for i in ticked if not marks[i])}")
    rate = f"{unwanted / hours:.2f}" if hours else "-"
    up = f"{upper95(unwanted, hours):.2f}" if hours else "-"
    print(f"HOUR answers={len(answers)} floor={floor} unwanted={unwanted} "
          f"link_up_minutes={minutes:.1f} an_hour={rate} upper95={up}")


if __name__ == "__main__":
    main(sys.argv)
