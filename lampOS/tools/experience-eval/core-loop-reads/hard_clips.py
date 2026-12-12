# Numbers only (#9697, the PM's c7643251116 asks 2 and 3). Read-only: reads the runs' plays, playlist and name/step bus
# files, writes nothing. Best step near a play's start = the highest name/step score whose sound time
# (at_unix_ms - ago_ms) falls in [start - 0.3 s, start + 2.5 s] on the lamp's clock (start_ns + lamp_minus_mac_ns).
import base64, json, os, statistics
R = "/Users/autonomous/lamp-voice-data/heylamp-9697"
SPANS = [["lamp-b028", 1797034440000, 1797036120000, "~min", 7639728823], ["lamp-9adf", 1797034500000, 1797035220000, "~min,cut-by-next", 7639751243], ["lamp-9adf", 1797035220000, 1797037080000, "~min", 7640008301], ["lamp-9adf", 1797037200000, 1797038040000, "~min", 7640702975], ["lamp-b028", 1797039120000, 1797044280000, "cap,cut-by-next", 7641338763], ["lamp-9adf", 1797042780000, 1797052200000, "cap", 7642461611], ["lamp-74ff", 1797043740000, 1797051600000, "cap", 7642745706], ["lamp-b028", 1797044280000, 1797054300000, "cap", 7642891048]]
MISSES = {19, 28, 59, 86, 141, 159, 175, 210, 311}   # GOAL-RUN 1's step-credit misses (c7643072079)

def steps(path):
    out = []
    for line in open(path):
        e = json.loads(line)
        if "header" not in e: continue
        p = json.loads(base64.b64decode(e["payload_b64"]))
        out.append((e["header"]["at_unix_ms"] - int(p.get("ago_ms", 0)), float(p["score"])))
    return sorted(out)

def plays(path):
    rows = []
    for line in open(path):
        f = line.rstrip("\n").split("\t")
        if not f[0].isdigit(): continue
        start = (int(f[2]) + int(f[6])) / 1e6; end = (int(f[3]) + int(f[6])) / 1e6
        rows.append({"n": int(f[0]), "id": f[1], "start": start, "end": end})
    return rows

voice, way, level = {}, {}, {}
for line in open(os.path.join(R, "baseline/live-run-gr1-400/live-playlist.tsv")):
    f = line.rstrip("\n").split("\t")
    if f[0].isdigit():
        voice[f[1]] = "/".join(f[2].split("/")[:2]); way[f[1]] = f[6]; level[f[1]] = f[3]

def best(st, t):
    return max((s for at, s in st if t - 300 <= at <= t + 4000), default=0.0)

def run(pairs):
    out = {}
    for pl, bus in pairs:
        st = steps(bus)
        for p in plays(pl):
            p["best"] = best(st, p["start"]); out[p["id"]] = p
    return out

gr1 = run([(f"{R}/baseline/live-run-gr1-400/plays-gyw.tsv", f"{R}/baseline/live-run-gr1-400/gyw-early/bus/name_step.jsonl"),
           (f"{R}/baseline/live-run-gr1-400/plays-gyw2.tsv", f"{R}/baseline/live-run-gr1-400/gyw2-early/bus/name_step.jsonl")])
day = run([(f"{R}/live-run-day-400/plays-yw.tsv", f"{R}/live-run-day-400/yw/bus/name_step.jsonl")])
print("plays: GR1", len(gr1), "DAY", len(day))


# The hard clips (#9697, the PM's c7643686302 piece 3, for Hear): each clip's best step on DAY's yw and today's
# gyw+gyw2, and its class: "high" (>= 0.9 both days), "low both" (< 0.9 both: the detector's), "flip" (over on one
# day, under on the other: the moment's). Numbers and codes only.
BAR = 0.9
ids = sorted(set(day) | set(gr1), key=lambda i: (day.get(i) or gr1.get(i))["n"])
def cls(i):
    if i not in day or i not in gr1: return "one day only"
    a, b = day[i]["best"] >= BAR, gr1[i]["best"] >= BAR
    return "high" if a and b else "low both" if not (a or b) else "flip"
print("CLIP n id voice way level DAY today class")
for i in ids:
    d = f"{day[i]['best']:.3f}" if i in day else "-"; g = f"{gr1[i]['best']:.3f}" if i in gr1 else "-"
    print("CLIP", (day.get(i) or gr1.get(i))["n"], i, voice.get(i, "?"), way.get(i, "?"), level.get(i, "?"), d, g, cls(i))
import collections
for key, f in (("voice", voice), ("way", way), ("level", level)):
    c = collections.defaultdict(collections.Counter)
    for i in ids: c[f.get(i, "?")][cls(i)] += 1
    for k in sorted(c):
        o = c[k]; print("BY", key, k, "n", sum(o.values()), "high", o["high"], "low_both", o["low both"], "flip", o["flip"], "one_day", o["one day only"])
t = collections.Counter(cls(i) for i in ids)
print("TOTAL", len(ids), dict(t))
