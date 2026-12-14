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

Two optional columns (Amendments 7 and 8, c7616469517 and c7616508612):
- held_back: going-on lines the profile's decline held back in the block.
  The product number is replies + held_back, since without the decline
  those would have been answered, and the verdict reads it. Missing = 0.
- source: `sat` (the night's own blocks, the default) or a pooled leg's
  day, e.g. `today`. Every arm with a pooled leg also gets a `SAT-ALONE`
  line over its `sat` blocks only (Third's rule 3, c7615782187), said beside
  the pooled verdict and never judged in its place.
- held_simple: `voice/turn` held_back lines (the simple call holding a line
  not said to the lamp). Printed per block and per arm, never added to
  replies (c7626148181). Missing = not printed.
- ours: answers in the window of a lamp-made turn our own tests set (a
  schedule item a played request created, a timer set in a calls leg),
  the turn included (c7650307378). Given apart from replies, printed per
  block and per arm, never added: the room was still listened to, so the
  minutes stay. Missing = not printed.

Per arm, over its valid blocks:
- MET: hours >= 1.5 and replies / hours <= 1;
- NOT MET: replies / hours > 1, at any exposure;
- NOT ENOUGH EXPOSURE: hours < 1.5 and replies / hours <= 1 (reported,
  never claimed);
- the exact one-sided 95% Poisson upper bound on the rate, shown, not judged;
- leans_on_repeat: a MET that would not be one without the repeated minutes
  (fresh hours < 1.5), or a reply in a repeat, is said.
The goal is MET only when all three required arms (d, p, m) are present
and MET. Partial tables still show each observed arm, with missing arms
named in the goal line. Empty or malformed tables exit 2 before printing
any verdict; duplicate (arm, source, block) rows are refused.
Run separately for each verified build/profile: this table has no build
provenance, and the scorer cannot establish it from block numbers.
"""

import csv
import math
import sys

FLOOR_H = 1.5
TARGET = 1.0
REQUIRED_ARMS = {"d", "p", "m"}
REQUIRED_COLUMNS = {
    "arm", "block", "minutes", "replies", "status", "repeat_minutes",
    "replies_in_repeat",
}


def read_rows(path):
    """Validate the entire export before printing any partial results."""
    arms, seen = {}, set()
    with open(path, newline="") as f:
        reader = csv.DictReader(f, delimiter="\t")
        fields = reader.fieldnames or []
        if not REQUIRED_COLUMNS.issubset(fields) or len(fields) != len(set(fields)):
            raise ValueError("missing or duplicate columns")
        for row in reader:
            where = f"row {reader.line_num}"
            if None in row or any(value is None for value in row.values()):
                raise ValueError(f"{where}: wrong column count")
            if row["arm"] not in REQUIRED_ARMS or not row["block"].strip():
                raise ValueError(f"{where}: invalid arm or missing block")
            # Keep identity, printed codes and is_sat on the same values.
            if any(row.get(key, "") != row.get(key, "").strip() for key in ("block", "source")):
                raise ValueError(f"{where}: whitespace around block or source")
            status = row["status"]
            if status != "valid" and not (status.startswith("void:") and status[5:].strip()):
                raise ValueError(f"{where}: invalid status")
            values = {}
            for key in ("minutes", "repeat_minutes", "replies", "replies_in_repeat",
                        "held_back", "held_simple", "ours"):
                value = row.get(key)
                if key not in REQUIRED_COLUMNS and value in (None, ""):
                    values[key] = 0
                    continue
                try:
                    number = float(value) if key in ("minutes", "repeat_minutes") else int(value)
                    valid = math.isfinite(number) and number >= 0
                except (ValueError, OverflowError):
                    valid = False
                if not valid:
                    raise ValueError(f"{where}: invalid {key}")
                values[key] = number
            if status == "valid" and values["minutes"] == 0:
                raise ValueError(f"{where}: valid block has no exposure")
            if values["repeat_minutes"] > values["minutes"]:
                raise ValueError(f"{where}: repeat exposure exceeds block")
            if values["replies_in_repeat"] > values["replies"] + values["held_back"]:
                raise ValueError(f"{where}: repeat replies exceed block replies")
            key = (row["arm"], row.get("source") or "sat", row["block"])
            if key in seen:
                raise ValueError(f"{where}: duplicate block within arm and source")
            seen.add(key)
            arms.setdefault(row["arm"], []).append(row)
    if not arms:
        raise ValueError("no block rows")
    return arms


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


def held(r):
    return int(r.get("held_back") or 0)


def simple_held(r):
    v = r.get("held_simple")
    return None if v in (None, "") else int(v)


def ours(r):
    v = r.get("ours")
    return None if v in (None, "") else int(v)


def is_sat(r):
    return (r.get("source") or "sat") == "sat"


def main(argv):
    if len(argv) != 2:
        raise SystemExit(__doc__)
    try:
        arms = read_rows(argv[1])
    except (ValueError, csv.Error):
        # Do not echo a malformed cell: exports must stay word-free.
        sys.stderr.write("INVALID INPUT: check table schema, counts, exposure and duplicate blocks\n")
        return 2
    missing = sorted(REQUIRED_ARMS - arms.keys())
    all_met = not missing
    for arm in sorted(arms):
        rows = arms[arm]
        valid = [r for r in rows if r["status"] == "valid"]
        voids = [f"{r['block']}({r['status'][5:]})" for r in rows if r["status"] != "valid"]
        minutes = sum(float(r["minutes"]) for r in valid)
        answered = sum(int(r["replies"]) for r in valid)
        held_back = sum(held(r) for r in valid)
        replies = answered + held_back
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
                  f"replies={r['replies']} held_back={held(r)} status={r['status']} "
                  f"repeat_minutes={float(r['repeat_minutes']):.3f} "
                  f"source={r.get('source') or 'sat'}"
                  + (f" held_simple={simple_held(r)}" if simple_held(r) is not None else "")
                  + (f" ours={ours(r)}" if ours(r) is not None else ""))
        print(f"ARM {arm} hours={hours:.3f} replies={replies} an_hour={rate} "
              f"upper95={up} verdict={v} "
              f"leans_on_repeat={','.join(leans) or 'no'} void={','.join(voids) or '-'} "
              f"answered={answered} held_back={held_back}"
              + (f" held_simple={sum(simple_held(r) or 0 for r in valid)}"
                 if any(simple_held(r) is not None for r in valid) else "")
              + (f" ours={sum(ours(r) or 0 for r in valid)} (not counted)"
                 if any(ours(r) is not None for r in valid) else ""))
        alone = [r for r in valid if is_sat(r)]
        if len(alone) < len(valid):
            a_h = sum(float(r["minutes"]) for r in alone) / 60
            a_n = sum(int(r["replies"]) + held(r) for r in alone)
            a_rate = f"{a_n / a_h:.2f}" if a_h else "-"
            a_up = f"{upper95(a_n, a_h):.2f}" if a_h else "-"
            print(f"  SAT-ALONE {arm} hours={a_h:.3f} replies={a_n} an_hour={a_rate} "
                  f"upper95={a_up} (beside, not judged)")
    print(f"GOAL {'MET' if all_met else 'NOT MET'} (every arm MET on one profile)"
          + (f" missing_arms={','.join(missing)}" if missing else ""))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
