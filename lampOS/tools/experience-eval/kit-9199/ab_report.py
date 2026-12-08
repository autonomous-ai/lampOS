#!/usr/bin/env python3
"""The interleaved A/B report of row-9784.sh AB=1 (#9784): counts and times only.

    python3 ab_report.py DIR    reads DIR/<build>-ab-<A|B><pair>-<stamp>.json (run.py's block results, with their
                                .journal beside them), prints the report and writes DIR/ab-report.json

Per arm: bad moments known/unknown per row (bad_moments.score of each block, summed), per scene answered counts, the
Implicit block (wakes, turns, stray turns, cut_ins, yields), first answer audio p50/p90 (the journal's "first answer
audio N ms") and the A/C/E play-end -> speaker latency p50/p90, and the perk-up: lamp-name's heard-its-name line to
lamp-body's "gesture called" (the Lead 8 Dec: #9820 can hold the reflex up to 1 s). Then
bad_moments.compare(A blocks, B blocks), paired by pair number; with B at zero events it gives ratio_at_least.
Exit 0 when every pair has both arms on one build, else 2 (the report is still printed).
"""
import glob
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bad_moments  # noqa: E402
import score  # noqa: E402
from evaluation import pct, requests  # noqa: E402

# A called gesture this long after a wake still counts as its perk-up (#9820 holds it up to 1 s; 3 s leaves room).
PERK_CAP_S = 3.0
BLOCK = re.compile(r"^(\w+)-ab-([AB])(\d+)-\d{8}-\d{4}\.json$")
SCENE_ROWS = (("A", "calls_answered"), ("B", "call_then_pause_answered"), ("C", "follow_ups_answered"),
              ("E", "room_questions_answered"), ("D", "room_talk"))
IMPLICIT = ("wakes", "turns", "stray_turns", "not_turned", "cut_ins", "yields")


# #9820 c80b650f4f: with LAMP_BODY_CALL_NEEDS_LINE each hearing taken as a call says how long it was held.
HELD = re.compile(r"lamp-body: a name hearing taken as a call (\d+) ms after it")


def perk_ups(events):
    """Seconds each call was held before the body took it (#9820's line), else from each wake to the first unused
    'gesture called' within PERK_CAP_S after it. With neither line, none: the body takes a call at once by code."""
    held = [int(m[1]) / 1000 for e in events for m in [HELD.search(e[2])] if m]
    if held:
        return held
    called = sorted(e[0] for e in events if score.RX["body_called"].search(e[2]))
    out = []
    for w in sorted(e[0] for e in events if score.RX["wake"].search(e[2])):
        hit = next((t for t in called if 0 <= t - w <= PERK_CAP_S), None)
        if hit is not None:
            called.remove(hit)
            out.append(round(hit - w, 3))
    return out


def blocks(folder):
    found = []
    for path in glob.glob(os.path.join(folder, "*-ab-*.json")):
        m = BLOCK.match(os.path.basename(path))
        if m and not path.endswith(".plays.json"):
            found.append((int(m[3]), m[2], m[1], path))
    return sorted(found)


def arm_summary(items):
    out = {"blocks": [], "rows": {}, "scenes": {}, "implicit": dict.fromkeys(IMPLICIT, 0),
           "first_audio_ms": [], "ace_latency_s": [], "perk_up_s": [], "wakes": 0}
    for _, label, result, events in items:
        out["blocks"].append(label)
        for name, row in result["bad_moments"]["rows"].items():
            r = out["rows"].setdefault(name, {"known": 0, "unknown": 0})
            r["known"] += row["known_count"]
            r["unknown"] += row["unknown_count"]
        for scene, key in SCENE_ROWS:
            row = (result.get("rows") or {}).get(key) or {}
            s = out["scenes"].setdefault(scene, {"n": 0, "ok": 0, "late": 0, "held": 0, "not_heard": 0, "unknown": 0})
            for k in s:
                s[k] += row.get(k, 0) or 0
        for k in IMPLICIT:
            out["implicit"][k] += ((result.get("implicit") or {}).get(k) or {}).get("count", 0)
        out["first_audio_ms"] += [q["first_audio_ms"] for q in requests(events).values() if q["first_audio_ms"] is not None]
        out["ace_latency_s"] += [l["latency_s"] for l in result.get("lines", [])
                                 if l.get("scene") in ("A", "C", "E") and l.get("latency_s") is not None]
        out["perk_up_s"] += perk_ups(events)
        out["wakes"] += sum(1 for e in events if score.RX["wake"].search(e[2]))
    for k in ("first_audio_ms", "ace_latency_s", "perk_up_s"):
        xs = out.pop(k)
        out[k] = {"n": len(xs), "p50": pct(xs, .5), "p90": pct(xs, .9)}
    return out


def report(folder):
    arms, builds = {"A": {}, "B": {}}, set()
    for pair, arm, build, path in blocks(folder):
        with open(path) as f:
            result = json.load(f)
        journal = path[:-5] + ".journal"
        events = []
        if os.path.exists(journal):
            with open(journal) as f:
                events = score.parse(f)
        arms[arm][pair] = (pair, f"{arm}{pair}", result, events)
        builds.add(build)
    pairs = sorted(arms["A"].keys() & arms["B"].keys())
    single = sorted(arms["A"].keys() ^ arms["B"].keys())
    out = {"pairs": len(pairs), "unpaired_blocks": single, "builds": sorted(builds),
           "A": arm_summary([arms["A"][p] for p in pairs]), "B": arm_summary([arms["B"][p] for p in pairs])}
    out["compare"] = bad_moments.compare([arms["A"][p][2]["bad_moments"] for p in pairs],
                                         [arms["B"][p][2]["bad_moments"] for p in pairs])
    out["ok"] = bool(pairs) and not single and len(builds) == 1
    return out


def text(r):
    lines = [f"AB pairs {r['pairs']} (unpaired {r['unpaired_blocks'] or 'none'}), build(s) {', '.join(r['builds']) or 'none'}"]
    for arm in ("A", "B"):
        a = r[arm]
        lines.append(f"arm {arm} blocks {' '.join(a['blocks']) or 'none'}")
        lines += [f"  bad {name:<26} known {v['known']}, unknown {v['unknown']}" for name, v in a["rows"].items()]
        lines += [f"  scene {s}: answered {v['ok']}/{v['n']}, late {v['late']}, held {v['held']}, not heard {v['not_heard']},"
                  f" unknown {v['unknown']}" for s, v in a["scenes"].items()]
        lines.append("  implicit: " + ", ".join(f"{k} {v}" for k, v in a["implicit"].items()))
        f, l, p = a["first_audio_ms"], a["ace_latency_s"], a["perk_up_s"]
        lines.append(f"  first answer audio p50 {f['p50']} ms, p90 {f['p90']} ms (n={f['n']});"
                     f" A/C/E play end -> speaker p50 {l['p50']} s, p90 {l['p90']} s (n={l['n']})")
        if p["n"]:
            lines.append(f"  perk-up (hearing held for its line, or heard its name -> gesture called) p50 {p['p50']} s, p90 {p['p90']} s"
                         f" (n={p['n']} of {a['wakes']} wakes)")
        else:
            # Stable lamp-body writes no line when it takes a call, and holds none (Sixth's HOLD, #9784).
            lines.append(f"  perk-up: no hold line, so taken at once by code (lamp-body name_in::turned, no switch);"
                         f" {a['wakes']} wakes, not-turned lines {a['implicit']['not_turned']}")
    c = r["compare"]
    extra = "".join(f", {k} {c[k]:.3g}" for k in ("ratio_at_least", "hours_for_hundredfold") if k in c)
    lines.append(f"compare (A baseline, B new): status {c['status']}, reason {c['reason']}, ratio {c['ratio']}, "
                 f"keep {c['keep']}, A total {c['baseline']['total']}, B total {c['new']['total']}{extra}")
    return "\n".join(lines)


def main(argv):
    if len(argv) != 2:
        print(__doc__)
        return 64
    r = report(argv[1])
    with open(os.path.join(argv[1], "ab-report.json"), "w") as f:
        json.dump(r, f, indent=1)
    print(text(r))
    return 0 if r["ok"] else 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
