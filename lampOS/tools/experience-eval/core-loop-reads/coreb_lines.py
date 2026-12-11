"""coreb per line (#10173, the PM's c7627503646 points 1 and 7): numbers only, from a run's saved block results.

Usage: python3 coreb_lines.py <blocks folder>   (the folder holding <build>-ab-<A|B><n>-<date>-<time>.json)
Reads each block's "lines" (scene, i, role, outcome, expect, lamp_spoke_over_it, lamp_yielded) and "implicit"
counts. Prints no text, no journal line, no word: scene letters, indexes, voice names (the kit's own `say` voices)
and counts.
"""
import collections
import glob
import json
import os
import re
import sys

BLOCK = re.compile(r"^(\w+)-ab-([AB])(\d+)-\d{8}-\d{4}\.json$")
VOICES = ["Samantha", "Daniel", "Karen", "Moira", "Fred", "Kathy", "Rishi", "Albert", "Ralph", "Junior"]
# run.py at e5d94db9c2 (coreb's kit 694501fb3e4e): each scene's voice by its index.
SHIFT = {"A": 0, "B": 3, "E": 1, "F": 7, "G": 2}


def voice(line):
    s, i = line["scene"], line.get("i")
    if i is None:
        return "?"
    if s == "C":
        return VOICES[((i if line.get("role") == "seed" else i // 5) + 5) % 10]
    return VOICES[(i + SHIFT[s]) % 10] if s in SHIFT else "?"


def main(folder):
    blocks = {}
    for path in sorted(glob.glob(os.path.join(folder, "*-ab-*.json"))):
        m = BLOCK.match(os.path.basename(path))
        if m and not path.endswith(".plays.json"):
            blocks[(m[2], int(m[3]))] = json.load(open(path))
    print("blocks:", ", ".join(f"{a}{n}" for a, n in sorted(blocks)))
    # 1. joins fired and the look, per arm
    imp = collections.defaultdict(collections.Counter)
    for (arm, _), r in blocks.items():
        for k, v in (r.get("implicit") or {}).items():
            imp[arm][k] += (v or {}).get("count", 0) if isinstance(v, dict) else (v or 0)
    keys = ("name_alone_looked", "name_carried", "name_joined", "name_one_face_not_joined", "wakes", "turns")
    for arm in sorted(imp):
        print(f"implicit {arm}: " + ", ".join(f"{k} {imp[arm][k]}" for k in keys))
    # outcomes per scene, role and arm
    out = collections.defaultdict(collections.Counter)
    for (arm, _), r in blocks.items():
        for l in r.get("lines", []):
            out[(l["scene"], l.get("role"), arm)][l.get("outcome")] += 1
    for (s, role, arm), c in sorted(out.items()):
        print(f"outcomes {s} {role} {arm}: " + ", ".join(f"{k} {v}" for k, v in sorted(c.items(), key=str)))
    # 1. the 2x2 per scripted line, pair by pair: answered in A? in B? (unknown kept apart)
    pairs = sorted({n for _, n in blocks})
    table = collections.defaultdict(collections.Counter)
    for n in pairs:
        if ("A", n) not in blocks or ("B", n) not in blocks:
            print(f"pair {n}: unpaired, skipped")
            continue
        def by_key(r):
            return {(l["scene"], l.get("i"), l.get("role")): l.get("outcome") for l in r.get("lines", [])}
        a, b = by_key(blocks[("A", n)]), by_key(blocks[("B", n)])
        for key in sorted(set(a) | set(b), key=str):
            oa, ob = a.get(key), b.get(key)
            cell = ("unpaired" if oa is None or ob is None else "unknown" if "unknown" in (oa, ob)
                    else f"A{'+' if oa == 'answered' else '-'} B{'+' if ob == 'answered' else '-'}")
            table[key[0]][cell] += 1
    for s in sorted(table):
        print(f"2x2 {s}: " + ", ".join(f"{k} {v}" for k, v in sorted(table[s].items())))
    # 7. per voice, the lines meant for an answer: answered/n per arm
    per = collections.defaultdict(lambda: collections.defaultdict(collections.Counter))
    for (arm, _), r in blocks.items():
        for l in r.get("lines", []):
            if l.get("expect") == "answer":
                c = per[voice(l)][arm]
                c["n"] += 1
                c["ok"] += l.get("outcome") == "answered"
                c["unknown"] += l.get("outcome") == "unknown"
    for v in sorted(per):
        print(f"voice {v}: " + "; ".join(f"{arm} {per[v][arm]['ok']}/{per[v][arm]['n']} (unknown {per[v][arm]['unknown']})"
                                        for arm in sorted(per[v])))
    # spoke over a person: scene x outcome per arm, and how many yielded
    over = collections.defaultdict(collections.Counter)
    for (arm, _), r in blocks.items():
        for l in r.get("lines", []):
            if l.get("lamp_spoke_over_it") is True:
                over[arm][(l["scene"], l.get("outcome"), "yielded" if l.get("lamp_yielded") else "kept on")] += 1
    for arm in sorted(over):
        print(f"spoke over {arm}: " + ", ".join(f"{s}/{o}/{y} {v}" for (s, o, y), v in sorted(over[arm].items(), key=str)))


if __name__ == "__main__":
    main(sys.argv[1])
