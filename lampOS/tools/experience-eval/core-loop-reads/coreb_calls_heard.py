# Numbers only (#10173, the PM's 12:2x ask): of scene B's bare calls in a kept A/B run, how many lamp-name heard at
# its own bar (an accepted wake: `--least 0.9` on the product), by arm and by the kit's voice. Read-only.
# A call is heard when an accepted wake's start (its line's time less began_ms_ago) falls in [call start - 0.5 s,
# call end + 0.5 s] on the journal's clock (play times + the block's clock_offset_s).
import collections, glob, json, os, re, sys
VOICES = ["Samantha", "Daniel", "Karen", "Moira", "Fred", "Kathy", "Rishi", "Albert", "Ralph", "Junior"]
WAKE = re.compile(r"^(\d+\.\d+) .*lamp-name: (?:accepted-wake counts-only(?: began_ms_ago=(\d+))?|heard its name: score=[0-9.]+ began_ms_ago=(\d+))")
B = sys.argv[1]
tot = collections.defaultdict(lambda: [0, 0]); byv = collections.defaultdict(lambda: [0, 0])
for f in sorted(glob.glob(os.path.join(B, "*-ab-*.json"))):
    if f.endswith(".plays.json"): continue
    r = json.load(open(f)); arm = "B" if "-ab-B" in f else "A"; off = r.get("clock_offset_s", 0)
    wakes = []
    j = f[:-5] + ".journal"
    for line in open(j) if os.path.exists(j) else []:
        m = WAKE.match(line)
        if m: wakes.append(float(m[1]) - int(m[2] or m[3] or 0) / 1000)
    for p in r.get("plays", []):
        if p.get("scene") != "B" or p.get("role") != "call": continue
        a, b = p["t0"] + off, p["t1"] + off
        heard = any(a - 0.5 <= w <= b + 0.5 for w in wakes)
        v = VOICES[(p["i"] + 3) % len(VOICES)]
        tot[arm][0] += 1; tot[arm][1] += heard
        byv[(arm, v)][0] += 1; byv[(arm, v)][1] += heard
    print(os.path.basename(f)[:24], "arm", arm, "accepted wakes in the block", len(wakes))
for arm in sorted(tot): print("ARM", arm, "bare calls", tot[arm][0], "heard at the bar", tot[arm][1])
for (arm, v), (n, h) in sorted(byv.items()): print("VOICE", arm, v, f"{h}/{n}")
