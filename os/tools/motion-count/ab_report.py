#!/usr/bin/env python3
"""ab-report.py OUTDIR: per run of swap-lamp.sh (w1 l1 w2 ...; body-alt: w1 c1 w2 ...): sticks (count, longest, largest), stalls, jerks, the elbow's temperature
at start and end, the highest load of the shoulder and elbow (1000 = full), the worst anti-tip figure. Not checked by a person."""
import base64, json, re, sys
sys.dont_write_bytecode = True
sys.path.insert(0, str(__import__("pathlib").Path(__file__).parent))
import count
from pathlib import Path
C = 4096 / 6.2832
RUNS = ["w1", "l1", "w2", "l2", "w3", "l3", "c1", "c2", "c3", "gw1", "gw2", "gw3", "gc1", "gc2", "gc3"]


def report(root, run):
    """The report line of one run folder of root, or None when there is no such run."""
    d = Path(root) / run
    if not d.is_dir():
        return None
    t = count.load(d); j = t["body/joint_states"]
    seconds, found = count.count(d)
    held = count.stuck(d)
    stalls = sum(any(w.startswith("stall") for w in m["what"]) for m in found)
    jerks = sum(any(w.startswith("jerk") for w in m["what"]) for m in found)
    temps = []
    for _, p, _ in t.get("diagnostics", []):
        for f in p.get("values", []):
            if f["key"] == "temperature_elbow":
                temps.append(int(f["value"]))
    load = [max(abs(x[1]["effort"][k]) for x in j) * 1000 for k in (1, 2)]
    tip = 0.0
    try:
        for line in open(d / "body.log"):
            m = re.search(r"at ([0-9.]+) mm of", line)
            if m: tip = max(tip, float(m.group(1)))
    except OSError:
        pass
    refused = sum(1 for l in open(d / "body.log") if re.search("dropped|refus", l, re.I)) if (d / "body.log").exists() else -1
    kind = "with lead" if run[0] in "lc" else "without  "
    return (f"{run} {kind}: sticks {len(held):3d} (longest {max([h[2] for h in held], default=0):.1f} s, largest {max([h[3] for h in held], default=0) * C:.0f} counts), stalls {stalls}, jerks {jerks}; elbow {temps[0] if temps else '?'} -> {temps[-1] if temps else '?'} C; highest load shoulder {load[0]:.0f} elbow {load[1]:.0f}; worst tip {tip:.1f} of 22 mm; refused {refused}")


if __name__ == "__main__":
    for name in RUNS:
        line = report(sys.argv[1], name)
        if line:
            print(line)
