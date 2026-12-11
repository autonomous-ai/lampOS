"""Scene B by the measured gap after the bare call (#10173, the PM's c7627503646 point 5): numbers only.

Usage: python3 coreb_gaps.py <blocks folder>
For each scene-B question (and G room line) in each block: the gap from the call's end to the line's start (the
kit's own play times, <block>.plays.json), its outcome (<block>.json lines), and the words its request heard
against the words said (the kit's sanitized <block>.journal keeps "request N heard W words"). Prints counts only.
"""
import collections
import glob
import json
import os
import re
import sys

BLOCK = re.compile(r"^(\w+)-ab-([AB])(\d+)-\d{8}-\d{4}\.json$")
HEARD = re.compile(r"request (\d+) heard (\d+) words")
CUT_S = 2.5   # the coordinator's at-once window after a bare name (coordinator/open_name.rs)


def main(folder):
    bins = collections.defaultdict(collections.Counter)
    words = collections.defaultdict(list)
    for path in sorted(glob.glob(os.path.join(folder, "*-ab-*.json"))):
        m = BLOCK.match(os.path.basename(path))
        if not m or path.endswith(".plays.json"):
            continue
        arm, base = m[2], path[:-5]
        result = json.load(open(path))
        plays = json.load(open(base + ".plays.json"))["plays"] if os.path.exists(base + ".plays.json") else []
        heard = {}
        if os.path.exists(base + ".journal"):
            for text in open(base + ".journal", errors="replace"):
                for h in HEARD.finditer(text):
                    heard.setdefault(int(h[1]), int(h[2]))
        by = {(p["scene"], p["i"], p.get("role")): p for p in plays}
        for l in result.get("lines", []):
            s, i, role = l["scene"], l.get("i"), l.get("role")
            if (s, role) not in (("B", "question"), ("G", "room_line")):
                continue
            call, line = by.get((s, i, "call")), by.get((s, i, role))
            if not call or not line:
                bins[(arm, s, "no play times")]["n"] += 1
                continue
            gap = float(line["t0"]) - float(call["t1"])
            side = f"gap < {CUT_S} s" if gap < CUT_S else f"gap >= {CUT_S} s"
            c = bins[(arm, s, side)]
            c["n"] += 1
            c[l.get("outcome")] += 1
            rid = l.get("request_id")
            if rid is not None and rid in heard:
                words[(arm, s, side)].append((heard[rid], line.get("word_count")))
            elif l.get("outcome") != "not heard":
                c["words unread"] += 1
    for key in sorted(bins):
        arm, s, side = key
        c = bins[key]
        w = words.get(key, [])
        short = sum(1 for h, said in w if said and h < said)
        print(f"{arm} {s} {side}: " + ", ".join(f"{k} {v}" for k, v in sorted(c.items(), key=str))
              + (f"; words read for {len(w)}: fewer heard than said {short}, heard/said "
                 f"{sum(h for h, _ in w)}/{sum(said or 0 for _, said in w)}" if w else ""))
    gaps = collections.defaultdict(list)
    for path in sorted(glob.glob(os.path.join(folder, "*-ab-*.plays.json"))):
        m = BLOCK.match(os.path.basename(path).replace(".plays.json", ".json"))
        plays = json.load(open(path))["plays"]
        by = {(p["scene"], p["i"], p.get("role")): p for p in plays}
        for (s, i, role), p in by.items():
            if s == "B" and role == "question" and (s, i, "call") in by:
                gaps[m[2] if m else "?"].append(round(float(p["t0"]) - float(by[(s, i, "call")]["t1"]), 2))
    for arm, g in sorted(gaps.items()):
        g.sort()
        print(f"{arm} B gaps (s): n {len(g)}, min {g[0]}, median {g[len(g) // 2]}, max {g[-1]}")


if __name__ == "__main__":
    main(sys.argv[1])
