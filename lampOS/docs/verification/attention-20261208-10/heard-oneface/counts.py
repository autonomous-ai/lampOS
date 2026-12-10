"""Recount, with n/N, every figure the lampOS docs give for LAMP_EYES_SPEAKING_HEARD and _ONE_FACE.

    LAMP_VISION_EVALS=... python3 -I counts.py old OUT.json   # the original tools on replay-off/lips and replay-attention-{prod,lips}-0812-work
    LAMP_VISION_EVALS=... python3 -I counts.py new OUT.json   # the mirror on #9639's fixed replays (replay-fix-*, replay-attention-fix-*)

Imports lamp-vision-evals' own scoring (tools/attention_climb: oneface.py, oneface_v2.py, rules.py, desk.py,
score.py, data.py) and only calls its functions; nothing is written under lamp-vision-evals. Prints and saves counts
only: stretch counts, by-session counts, meeting ids, percentiles of the mouth's movement.
"""
import json, os, site, sys

sys.path.append(site.getusersitepackages())  # numpy lives in the user site; -I hides it

WHICH, OUT = sys.argv[1], sys.argv[2]
TOOLS = os.path.join(os.environ["LAMP_VISION_EVALS"], "tools")  # the lamp-vision-evals checkout
ROOT = TOOLS if WHICH == "old" else TOOLS + "/attention_fix_20261208/mirror"
os.chdir(ROOT + "/attention_climb")
sys.path.insert(0, ROOT + "/attention_climb")
import oneface as O  # noqa: E402
import oneface_v2 as V  # noqa: E402
import rules, score, data, desk  # noqa: E402

KEYS = ("talk_s", "caught_s", "silent_s", "false_s")

RULES = [
    ("today: product mirror", lambda rows, pre, heard, near: rules.apply(rows, pre, heard, base="mirror")),
    ("HEARD (#9796: heard + product or lips, gate 0.7 s late)",
     lambda rows, pre, heard, near: rules.apply(rows, pre, heard, **O.BASE)),
]
for fl in (0.0, 0.0005, 0.002, 0.004, 0.0138):
    RULES.append((f"ONE_FACE v2 floor {fl} turn 40",
                  lambda rows, pre, heard, near, fl=fl: V.one_face_v2(rows, pre, heard, near, fl, 40.0)))

ds, dpre, dnear, ami = O.load()
meetings = [r.split("/")[-1][:-2] for r in data.ami_recs()]
assert len(meetings) == len(ami)

grid = []
for rec in data.grid_recs():
    rows = data.rows(rec); tr = data.truth(rec)
    grid.append((tr, rows, rules.precompute(rows), [tuple(x) for x in tr["talk"]]))


def frac(a, b):
    return f"{a}/{b} ({100 * a / max(b, 1):.1f}%)"


out, lines = {}, []
lines.append(f"replays: {WHICH}; AMI close-ups {len(ami)} ({len(set(meetings))} meetings), held out "
             f"{', '.join(O.TEST)}; desk sessions {len(ds)}; GRID recordings {len(grid)}")
for name, rule in RULES:
    d, bs, tr, te = O.run(ds, dpre, dnear, ami, rule)
    per = {}
    for m, (test, truth, rows, pre, heard, nr) in zip(meetings, ami):
        score.add(per.setdefault(m, {}), score.score(truth, rows, rule(rows, pre, heard, nr)))
    rec = dict(desk=d, desk_by_session={k: list(v) for k, v in bs.items()},
               ami_chosen_from={k: tr[k] for k in KEYS}, ami_held_out={k: te[k] for k in KEYS},
               ami_by_meeting={m: {k: v[k] for k in KEYS} for m, v in sorted(per.items())})
    if not name.startswith("ONE_FACE"):
        g = {}
        for truth, rows, pre, heard in grid:
            score.add(g, score.score(truth, rows, rules.apply(rows, pre, heard, **(O.BASE if "HEARD" in name else dict(base="mirror")))))
        rec["grid"] = dict(talk=g["talk"], caught=g["caught"])
    out[name] = rec
    i0 = len(lines)
    sess = " ".join(f"{k.split('-')[0]} {c}/{t}" + (f" w{w}" if w else "") for k, (c, t, w, u) in bs.items())
    lines.append(name)
    lines.append(f"  desk talk caught {d['caught']}/{d['talk']}; silent wrong {d['wrong']} (+{d['unlabelled']} unlabelled)"
                 f"/{d['silent']} | {sess}")
    lines.append(f"  AMI held out (IS1009a+b): caught {frac(te['caught_s'], te['talk_s'])}, "
                 f"silent read speaking {frac(te['false_s'], te['silent_s'])}")
    lines.append(f"  AMI chosen from:          caught {frac(tr['caught_s'], tr['talk_s'])}, "
                 f"silent read speaking {frac(tr['false_s'], tr['silent_s'])}")
    for m in ("IS1009a", "IS1009b"):
        v = per[m]
        lines.append(f"    {m}: caught {frac(v['caught_s'], v['talk_s'])}, silent read speaking {frac(v['false_s'], v['silent_s'])}")
    if "grid" in rec:
        lines.append(f"  GRID sentences caught {rec['grid']['caught']}/{rec['grid']['talk']}")
    print("\n".join(lines[i0:]), flush=True)

# The mouth's movement in fit desk windows (oneface_v2.py's own loop), and how much of it the floors leave out.
sil, tal = [], []
for s, (steps, rows, h) in ds.items():
    for (t, f), p in zip(rows, dpre[s]):
        if not f or not p or not p.get("meshed") or f.get("reason") in V.REFUSE or f.get("turn") is None or f["turn"] > 40:
            continue
        at = int(round(t * 1e6)); step = desk.sim.A.step_at(steps, at)
        if not step:
            continue
        if step[1] == "talk":
            tal.append(p["act"])
        elif step[1] in desk.sim.A.SILENT_FACING and at - step[0] >= 2e6:
            sil.append(p["act"])
mv = dict(silent_n=len(sil), silent_p50=V.pct(sil, .5), silent_p90=V.pct(sil, .9), silent_p95=V.pct(sil, .95),
          talking_n=len(tal), talking_p10=V.pct(tal, .1), talking_p50=V.pct(tal, .5))
for fl in (0.002, 0.0138):
    mv[f"silent_under_{fl}"] = sum(1 for x in sil if x < fl)
    mv[f"talking_under_{fl}"] = sum(1 for x in tal if x < fl)
out["desk fit windows' movement"] = mv
lines.append(f"desk fit windows' movement: silent n {mv['silent_n']} p50 {mv['silent_p50']:.4f} p90 {mv['silent_p90']:.4f} "
             f"p95 {mv['silent_p95']:.4f}; talking n {mv['talking_n']} p10 {mv['talking_p10']:.4f} p50 {mv['talking_p50']:.4f}")
for fl in (0.002, 0.0138):
    lines.append(f"  under {fl} (left out by that floor): silent windows {frac(mv[f'silent_under_{fl}'], mv['silent_n'])}, "
                 f"talking windows {frac(mv[f'talking_under_{fl}'], mv['talking_n'])}")
lines.append(f"gate lateness: HEARD after={O.BASE['after']} s (0.7 s late), before={O.BASE['before']} s; "
             f"ONE_FACE v2 LATE={V.LATE} s, HOLD={V.HOLD} s")
print("\n".join(lines[-4:]), flush=True)
json.dump(out, open(OUT, "w"), indent=1)
open(OUT[:-5] + ".txt", "w").write("\n".join(lines) + "\n")
