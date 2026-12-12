# Numbers only (#10173, the PM's 11:3x ask): coreb's scene B per arm from its saved blocks (read-only): the questions'
# outcomes, and from each block's kept journal the bare calls' and joins' lines in scene B's time.
import collections, glob, json, os, re, sys
B = sys.argv[1]
pat = {
    "call let out (played: call)": re.compile(r"request \d+: its answer is played: call"),
    "call held with the look": re.compile(r"its answer is held back: only the lamp's name, looked at \(LAMP_NAME_ALONE_LOOKS\)"),
    "joined (LAMP_CALLED_NAME_JOINS)": re.compile(r"is said by the name of request \d+ \(LAMP_CALLED_NAME_JOINS\)"),
    "carried (LAMP_SECOND_NAME_CARRIES)": re.compile(r"is said by the name of request \d+ \(LAMP_SECOND_NAME_CARRIES\)"),
    "join refused: one face in view at each": re.compile(r"is not said by the name of request \d+: one face in"),
    "held back: held (other rule, sanitized)": re.compile(r"its answer is held back: held$"),
    "played: window / after the call": re.compile(r"its answer is played: (?:window|after the call|going on)"),
}
for f in sorted(glob.glob(os.path.join(B, "*-ab-*.json"))):
    if f.endswith(".plays.json"): continue
    r = json.load(open(f)); arm = "B" if "-ab-B" in f else "A"
    plays = r.get("plays") or []
    bt = [(p["t0"], p["t1"]) for p in plays if p.get("scene") == "B"]
    lo, hi = (min(a for a, _ in bt) + r.get("clock_offset_s", 0), max(b for _, b in bt) + r.get("clock_offset_s", 0) + 20) if bt else (0, 0)
    o = collections.Counter(l["outcome"] for l in r.get("lines", []) if l["scene"] == "B")
    c = collections.Counter()
    j = f[:-5] + ".journal"
    if os.path.exists(j):
        for line in open(j):
            m = re.match(r"^(\d+\.\d+) ", line); t = float(m[1]) if m else None
            if t is None or not (lo <= t <= hi): continue
            for k, rx in pat.items():
                if rx.search(line): c[k] += 1
    print(os.path.basename(f)[:24], "arm", arm, "B questions", sum(o.values()), dict(o))
    for k in pat: print("   ", k, c[k])
