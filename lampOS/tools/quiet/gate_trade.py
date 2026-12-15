#!/usr/bin/env python3
"""The same-caller gate's trade (#9697 goal 2, c7647692718): for each
candidate rule that holds more `going_on` lines, how many answers to the
room it holds against how many wanted follow-ups it loses.

Word-free: it reads only codes, lengths and gaps.

    python3 -I gate_trade.py LINES.tsv

LINES.tsv (header, tab-separated), one row per `going_on` line, answered or
held:
    side  gate  len_ms  face  gap_ms
- side: `room` (an answer to talk nobody said to the lamp: the bed, a
  meeting) or `wanted` (a follow-up the caller said).
- gate: the gate's counts line, as a code: `let_out` (cosine at or over the
  bar), `held`, `no_own_print`, `caller_not_come`, `no_caller_print`,
  `no_prints`.
- len_ms: the line's length; face: `turned`, `not_turned` or `unknown`;
  gap_ms: from the end of the lamp's words to the line's start.

The candidates, each on top of today's gate (which already holds `held`):
- `unprinted_not_turned`: hold a line with no print of its own when no face
  is turned to the lamp;
- `unprinted_short`: hold one shorter than the 600 ms length bar;
- `unprinted_either`: hold one that is either;
- `unprinted_all`: hold every line with no print (the bound).
A candidate signs for goal 2 only with the PM's word on the trade; the
table gives it: room answers held, wanted lost, and both as shares.
"""

import sys

LENGTH_BAR_MS = 600
UNPRINTED = {"no_own_print", "caller_not_come", "no_caller_print", "no_prints"}


def read_tsv(path):
    with open(path) as f:
        head = f.readline().rstrip("\n").split("\t")
        return [dict(zip(head, ln.rstrip("\n").split("\t"))) for ln in f if ln.strip()]


def unprinted(row):
    return row["gate"] in UNPRINTED


def not_turned(row):
    return row["face"] == "not_turned"


def short(row):
    return float(row["len_ms"]) < LENGTH_BAR_MS


CANDIDATES = (
    ("today", lambda row: False),
    ("unprinted_not_turned", lambda row: unprinted(row) and not_turned(row)),
    ("unprinted_short", lambda row: unprinted(row) and short(row)),
    ("unprinted_either", lambda row: unprinted(row) and (not_turned(row) or short(row))),
    ("unprinted_all", unprinted),
)


def trade(rows):
    """Per candidate: (room held, room total, wanted lost, wanted total)."""
    room = [r for r in rows if r["side"] == "room"]
    wanted = [r for r in rows if r["side"] == "wanted"]
    out = []
    for name, holds in CANDIDATES:
        # Lines today's gate holds are held under every candidate.
        held = lambda r, holds=holds: r["gate"] == "held" or holds(r)
        out.append((name, sum(map(held, room)), len(room), sum(map(held, wanted)), len(wanted)))
    return out


def share(n, d):
    return f"{n / d:.0%}" if d else "-"


def main(argv):
    if len(argv) != 1:
        sys.stderr.write(__doc__)
        return 2
    rows = read_tsv(argv[0])
    print("GATES\t" + "\t".join(
        f"{side}:{gate}={sum(1 for r in rows if r['side'] == side and r['gate'] == gate)}"
        for side in ("room", "wanted")
        for gate in ("let_out", "held", *sorted(UNPRINTED))
    ))
    for name, rh, rn, wl, wn in trade(rows):
        print(f"RULE\t{name}\troom_held={rh}/{rn} ({share(rh, rn)})\twanted_lost={wl}/{wn} ({share(wl, wn)})")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
