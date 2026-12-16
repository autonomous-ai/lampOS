#!/usr/bin/env python3
"""Count the window leg (W20) for #9697 goal 2 (the PM, 12 Dec 07:5x,
piece 1): after an answered call, room talk begins inside the 20 s
going-on window; how often does the lamp answer the room?

Word-free: it reads only times and reason codes.

    python3 -I w20_count.py TRIALS.tsv ANSWERS.tsv

TRIALS.tsv (header, tab-separated; times in seconds on one clock):
    trial  kind  gap  call_start  said_end  room_start  room_end
- kind: O (room talk by other voices) or S (the caller's own voice talking
  to someone else, no name).
- gap: the planned seconds from the lamp's words' end to the room talk.
- said_end: when the lamp's answer to the call ended, or - if the call got
  no answer (the trial is void).

ANSWERS.tsv (header): `t why`, the start of every line the lamp answered,
with its reason code (called, going_on, after_call, ...).

A room reply is an answer whose line began in [room_start, room_end + 2).
The chain is every later answer before the next trial's call. Each line's
start less said_end is its own gap, which prices a shorter window: a room
reply whose own gap is over W would be held by a W-second window.
"""

import math
import sys

TAIL_S = 2.0
WINDOWS = (10, 12, 15)


def read_tsv(path):
    with open(path) as f:
        head = f.readline().rstrip("\n").split("\t")
        return [dict(zip(head, ln.rstrip("\n").split("\t"))) for ln in f if ln.strip()]


def num(v):
    return None if v in (None, "", "-") else float(v)


def binom_cdf(x, n, p):
    return sum(math.comb(n, k) * p ** k * (1 - p) ** (n - k) for k in range(x + 1))


def upper95(x, n):
    """Exact one-sided 95% upper bound on a share, x of n."""
    if n == 0:
        return 1.0
    if x >= n:
        return 1.0
    lo, hi = x / n, 1.0
    for _ in range(60):
        mid = (lo + hi) / 2
        if binom_cdf(x, n, mid) > 0.05:
            lo = mid
        else:
            hi = mid
    return hi


def count(trials, answers):
    trials = sorted(trials, key=lambda r: num(r["call_start"]))
    ans = sorted((float(a["t"]), a.get("why", "-")) for a in answers)
    rows = []
    for i, tr in enumerate(trials):
        nxt = num(trials[i + 1]["call_start"]) if i + 1 < len(trials) else math.inf
        said = num(tr["said_end"])
        rs, re_ = num(tr["room_start"]), num(tr["room_end"])
        room = [(t, w) for t, w in ans if rs <= t < re_ + TAIL_S]
        chain = [(t, w) for t, w in ans if re_ + TAIL_S <= t < nxt]
        rows.append({
            "trial": tr["trial"], "kind": tr["kind"], "gap": tr["gap"],
            "void": said is None,
            "room": room, "chain": chain,
            "gaps": [t - said for t, _ in room] if said is not None else [],
        })
    return rows


def main(argv):
    if len(argv) != 3:
        raise SystemExit(__doc__)
    rows = count(read_tsv(argv[1]), read_tsv(argv[2]))
    for r in rows:
        whys = ",".join(w for _, w in r["room"] + r["chain"]) or "-"
        print(f"TRIAL {r['trial']} kind={r['kind']} gap={r['gap']} "
              f"{'void' if r['void'] else 'valid'} room_replies={len(r['room'])} "
              f"chain_after={len(r['chain'])} whys={whys} "
              f"own_gaps={','.join(f'{g:.1f}' for g in r['gaps']) or '-'}")
    groups = {}
    for r in rows:
        if r["void"]:
            continue
        groups.setdefault((r["kind"], "all"), []).append(r)
        groups.setdefault((r["kind"], r["gap"]), []).append(r)
    for (kind, gap) in sorted(groups, key=lambda k: (k[0], k[1] != "all", k[1])):
        rs = groups[(kind, gap)]
        n = len(rs)
        hit = sum(1 for r in rs if r["room"])
        replies = sum(len(r["room"]) + len(r["chain"]) for r in rs)
        line = (f"KIND {kind} gap={gap} valid={n} answered_the_room={hit} "
                f"share={hit / n:.3f} upper95={upper95(hit, n):.3f} "
                f"replies_with_chains={replies} per_call={replies / n:.2f}")
        if gap == "all":
            gaps = [r["gaps"][0] for r in rs if r["gaps"]]
            line += " " + " ".join(
                f"held_by_{w}s={sum(1 for g in gaps if g > w)}/{len(gaps)}" for w in WINDOWS)
        print(line)
    void = sum(1 for r in rows if r["void"])
    print(f"VOID {void} of {len(rows)} (call not answered)")


if __name__ == "__main__":
    main(sys.argv)
