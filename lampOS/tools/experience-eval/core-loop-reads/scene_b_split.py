# Numbers only (#10173): each scene-B call of a kept A/B run, split by what happened to it, by arm and voice. Reads
# the blocks' result JSON (its plays, lines and clock offset) and kept journal; writes nothing.
#   not heard          the call had no accepted wake (lamp-name under its bar): the hearing's
#   heard, held        heard, and the question after it held (by its kit's held_by when kept): the handling's
#   heard, other       heard, and the question not heard, late or unknown
#   answered           the question answered (with or without a wake on the call)
# A call is heard when an accepted wake's start (its line's time less began_ms_ago) falls in [call start - 0.5 s,
# call end + 0.5 s] on the journal's clock (play times + clock_offset_s).
import collections, glob, json, os, re, sys
VOICES = ["Samantha", "Daniel", "Karen", "Moira", "Fred", "Kathy", "Rishi", "Albert", "Ralph", "Junior"]
WAKE = re.compile(r"^(\d+\.\d+) .*lamp-name: (?:accepted-wake counts-only(?: began_ms_ago=(\d+))?|heard its name: score=[0-9.]+ began_ms_ago=(\d+))")
B = sys.argv[1]
tot = collections.defaultdict(collections.Counter)
byv = collections.defaultdict(collections.Counter)
byp = collections.defaultdict(collections.Counter)
held_by = collections.defaultdict(collections.Counter)
for f in sorted(glob.glob(os.path.join(B, "*-ab-*.json"))):
    if f.endswith(".plays.json"): continue
    r = json.load(open(f)); arm = "B" if "-ab-B" in f else "A"
    if "plays" not in r and os.path.exists(f[:-5] + ".plays.json"):  # a block stopped before its result: its checkpoint
        r = {**json.load(open(f[:-5] + ".plays.json")), "lines": r.get("lines", [])}
    off = r.get("clock_offset_s", 0)
    wakes = []
    j = f[:-5] + ".journal"
    for line in open(j) if os.path.exists(j) else []:
        m = WAKE.match(line)
        if m: wakes.append(float(m[1]) - int(m[2] or m[3] or 0) / 1000)
    questions = {l["i"]: l for l in r.get("lines", []) if l.get("scene") == "B" and l.get("role") == "question"}
    pauses = {p["i"]: p.get("pause_s") for p in r.get("plays", []) if p.get("scene") == "B" and p.get("role") == "question"}
    for p in r.get("plays", []):
        if p.get("scene") != "B" or p.get("role") != "call": continue
        a, b = p["t0"] + off, p["t1"] + off
        heard = any(a - 0.5 <= w <= b + 0.5 for w in wakes)
        q = questions.get(p["i"], {})
        outcome = q.get("outcome", "unknown")
        if outcome == "answered":
            kind = "answered"
        elif not heard:
            kind = "not heard"
        elif outcome == "held":
            kind = "heard, held"
            held_by[arm][q.get("held_by") or "untagged"] += 1
        else:
            kind = "heard, other"
        voice = q.get("voice") or p.get("voice") or VOICES[(p["i"] + 3) % len(VOICES)]
        tot[arm][kind] += 1
        byv[(arm, voice)][kind] += 1
        byp[(arm, pauses.get(p["i"]))][kind] += 1
KINDS = ["answered", "not heard", "heard, held", "heard, other"]
for arm in sorted(tot):
    print("ARM", arm, "calls", sum(tot[arm].values()), "|", " | ".join(f"{k} {tot[arm][k]}" for k in KINDS))
    if held_by[arm]: print("  held by:", ", ".join(f"{k} {n}" for k, n in held_by[arm].most_common()))
for (arm, voice), c in sorted(byv.items()):
    print("VOICE", arm, voice, " | ".join(f"{k} {c[k]}" for k in KINDS if c[k]))
for (arm, pause), c in sorted(byp.items(), key=lambda kv: (kv[0][0], kv[0][1] or 0)):
    print("PAUSE", arm, pause, " | ".join(f"{k} {c[k]}" for k in KINDS if c[k]))
