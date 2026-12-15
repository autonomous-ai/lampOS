"""Counts behind livegap.py's figures, with livegap.py's own `said` and nx/livematch imported unchanged.

    LAMP_VISION_EVALS=... NEW_QUIET=... NEW_QUIET_PROBS=... python -I -B guard_run.py livegap_counts.py "quiet 20:45" "quiet 06:20"

Prints, per run, n/N (alone talk caught, alone silent false, TV false) for: the mirror with the voice's parts
(union), the mirror with no voice line (the eyes' own spans alone), the lamp's own verdicts on its looks' frame
times, and the live bus row as scored.
"""
import os
import sys

names = sys.argv[1:]
sys.argv = ["livegap.py"]  # importing livegap runs its loop over argv: none
sys.path.insert(0, os.environ["LAMP_VISION_EVALS"] + "/data/attention-next-20261210/scripts")
import livegap as G  # noqa: E402

nx, L = G.nx, G.L
for name in names:
    ctx = nx.load(name)
    S = ctx["S"]
    rule = nx.Rule()
    m, _ = G.said(ctx, rule)
    nv, _ = G.said(ctx, rule, voice=False)
    per, d = L.match(ctx["rows"], L.bus_faces(ctx["cap"]))
    live_looks = [None if p is None or p[1] is None else (p[1].get("speaking") or {}).get("state", "unknown") for p in per]
    lt = S.per_second(ctx["rows"], live_looks, ctx["secs"])
    brows, bstates = S.live_bus()
    lb = S.per_second(brows, bstates, ctx["secs"])
    for label, ps in (("mirror, union with the voice's parts", m), ("mirror, own spans alone (no voice line)", nv),
                      ("lamp's own verdicts on its looks (frame times)", lt), ("live bus row as scored", lb)):
        c, _ = S.tally(ctx["secs"], ps)
        print(f"{name:12} {label:48} {nx.fmt(c)}", flush=True)
