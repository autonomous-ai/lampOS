#!/usr/bin/env python3
"""The pooled verdict for a talk night (#9697 goal 2; TALK-SAT c7595407792
with Amendments 1 and 2; the PM's ruling c7589902518), from per-block rows.

Word-free: it reads only a table of numbers and prints only numbers.

    python3 -I talk_verdict.py ROWS.tsv

ROWS.tsv has a header and one row a block, tab-separated:

    arm  block  minutes  replies  status  repeat_minutes  replies_in_repeat

minutes is the block's real length from its frames (Amendment 1); status is
`valid`, or `void:<floor>` (left out of hours and replies, and named);
repeat_minutes is how much of the block repeats sound already in the arm's
pool, and replies_in_repeat how many of its replies fell in that stretch.

Per arm, over its valid blocks:
- MET: hours >= 1.5 and replies / hours <= 1;
- NOT MET: replies / hours > 1, at any exposure;
- NOT ENOUGH EXPOSURE: hours < 1.5 and replies / hours <= 1 (reported,
  never claimed);
- the exact one-sided 95% Poisson upper bound on the rate, shown, not judged;
- leans_on_repeat: a MET that would not be one without the repeated minutes
  (fresh hours < 1.5), or a reply in a repeat, is said.
The goal is MET only when every arm is.
"""

import csv
import math
import sys

FLOOR_H = 1.5
TARGET = 1.0


def poisson_cdf(k, mu):
    term, total = math.exp(-mu), 0.0
    for i in range(k + 1):
        if i:
            term *= mu / i
        total += term
    return total


def upper95(k, hours):
    """The rate whose Poisson chance of k or fewer in `hours` is 0.05."""
    lo, hi = 0.0, 50.0 + 10 * k
    for _ in range(200):
        mid = (lo + hi) / 2
        if poisson_cdf(k, mid) > 0.05:
            lo = mid
        else:
            hi = mid
    return hi / hours


def verdict(hours, replies):
    rate = replies / hours if hours else None
    if rate is not None and rate > TARGET:
        return "NOT MET"
    if hours >= FLOOR_H - 1e-9:
        return "MET"
    return "NOT ENOUGH EXPOSURE"


def main(argv):
    if len(argv) != 2:
        raise SystemExit(__doc__)
    arms = {}
    with open(argv[1], newline="") as f:
        for row in csv.DictReader(f, delimiter="\t"):
            arms.setdefault(row["arm"], []).append(row)
    all_met = True
    for arm in sorted(arms):
        rows = arms[arm]
        valid = [r for r in rows if r["status"] == "valid"]
        voids = [f"{r['block']}({r['status'][5:]})" for r in rows if r["status"] != "valid"]
        minutes = sum(float(r["minutes"]) for r in valid)
        replies = sum(int(r["replies"]) for r in valid)
        repeat = sum(float(r["repeat_minutes"]) for r in valid)
        in_repeat = sum(int(r["replies_in_repeat"]) for r in valid)
        hours = minutes / 60
        v = verdict(hours, replies)
        all_met &= v == "MET"
        rate = f"{replies / hours:.2f}" if hours else "-"
        up = f"{upper95(replies, hours):.2f}" if hours else "-"
        leans = []
        if v == "MET" and (minutes - repeat) / 60 < FLOOR_H - 1e-9:
            leans.append(f"fresh_hours={(minutes - repeat) / 60:.3f}<1.5")
        if in_repeat:
            leans.append(f"replies_in_repeat={in_repeat}")
        for r in rows:
            print(f"  BLOCK {arm} {r['block']} minutes={float(r['minutes']):.3f} "
                  f"replies={r['replies']} status={r['status']} "
                  f"repeat_minutes={float(r['repeat_minutes']):.3f}")
        print(f"ARM {arm} hours={hours:.3f} replies={replies} an_hour={rate} "
              f"upper95={up} verdict={v} "
              f"leans_on_repeat={','.join(leans) or 'no'} void={','.join(voids) or '-'}")
    print(f"GOAL {'MET' if all_met else 'NOT MET'} (every arm MET on one profile)")


if __name__ == "__main__":
    main(sys.argv)
