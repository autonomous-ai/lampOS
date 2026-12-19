#!/usr/bin/env python3
"""The interleaved A/B report of row-9784.sh AB=1 (#9784): counts and times only.

    python3 ab_report.py DIR    reads DIR/<build>-ab-<A|B><pair>-<stamp>.json (run.py's block results, with their
                                .journal beside them), prints the report and writes DIR/ab-report.json

Per arm: bad moments known/unknown per row (bad_moments.score of each block, summed), per scene answered counts, the
Implicit block (wakes, turns, stray turns, cut_ins, yields), first answer audio p50/p90 (the journal's "first answer
audio N ms") and the A/C/E play-end -> speaker latency p50/p90, the perk-up (First, #7570 16:49): the call's start (an
accepted wake's time less its began_ms_ago) to pai-body's first "gesture called", body turns without a line (stray
turns; B's not-turned), B's held-for-the-line ms (#9820 c80b650f4f), self-started skill runs (the Policy's moment
decisions, each skill say's outcome), each arm's pai-body exe sha (arms.txt) and the installed build. Then
bad_moments.compare(A blocks, B blocks), paired by pair number; with B at zero events it gives ratio_at_least.
Exit 0 when every pair has both arms on one build (with AB_BUILD_ARMS=1: each arm on its own one build), else 2 (the report is still printed).
"""
import glob
import json
import time
import os
import re
import math
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bad_moments  # noqa: E402
import score  # noqa: E402
from evaluation import pct, requests  # noqa: E402

# A called gesture this long after a wake still counts as its perk-up (#9820 holds it up to 1 s; 3 s leaves room).
PERK_CAP_S = 3.0
BLOCK = re.compile(r"^(\w+)-ab-([AB])(\d+)-\d{8}-\d{4}\.json$")
SCENE_ROWS = (("A", "calls_answered"), ("B", "call_then_pause_answered"), ("C", "follow_ups_answered"),
              ("E", "room_questions_answered"), ("D", "room_talk"), ("F", "recall_questions_answered"),
              ("G", "room_line_after_call"))
# The voice lane's rows (#9784 c7537861290, the 9 Dec split; #10173's goal, at most 25.0 a scene-hour): the scorer's
# known counts of these rows over the arm's exposure. A superset of the 9 Dec lane, which matched causes line by line:
# a name-alone reply over the question (goal 2's lane) is also counted as speaking over a person here.
VOICE_LANE = ("calls_not_answered", "speaking_over_person", "unprompted_room_answers")
IMPLICIT = ("wakes", "turns", "stray_turns", "not_turned", "cut_ins", "yields", "recall_lines", "name_alone_looked", "name_carried", "name_joined", "name_one_face_not_joined", "reminder_fixed")


# #9820 c80b650f4f: with PAI_BODY_CALL_NEEDS_LINE each hearing taken as a call says how long it was held.
HELD = re.compile(r"lamp-body: a name hearing taken as a call (\d+) ms after it")
BEGAN = re.compile(r"began_ms_ago=(\d+)")


def perk_ups(events):
    """Seconds from each call's start (an accepted wake's time less its began_ms_ago) to pai-body's first
    'gesture called' (the first body move, bus_out.rs tell_told) within PERK_CAP_S after the wake (First, #7570)."""
    called = sorted(e[0] for e in events if score.RX["body_called"].search(e[2]))
    out = []
    for e in sorted(e for e in events if score.RX["wake"].search(e[2])):
        w, began = e[0], BEGAN.search(e[2])
        hit = next((t for t in called if 0 <= t - w <= PERK_CAP_S), None)
        if hit is not None:
            called.remove(hit)
            out.append(round(hit - (w - int(began[1]) / 1000 if began else w), 3))
    return out


# Self-started skill runs (First, #7570 16:49): the Policy's moment decisions on what the lamp starts itself (B asks it:
# PAI_SKILLS_ASK=policy) and each skill say's outcome from the voice (both arms), as journal_counts keeps them.
MOMENT = re.compile(r"lamp-policy: moment decision .*? act=(\w+) choice=(\w+) .*?(?: after (\d+) alike)?$")
SAY = re.compile(r"lamp-skills: skill:[^:]+: say: (\w+)")


def skill_runs(events):
    """{'policy <act> <choice>': n (folded alike lines counted), 'say <outcome>': n}."""
    out = {}
    for e in events:
        m, s = MOMENT.search(e[2]), SAY.search(e[2])
        if m:
            k = f"policy {m[1]} {m[2]}"
            out[k] = out.get(k, 0) + 1 + int(m[3] or 0)
        elif s:
            k = f"say {s[1]}"
            out[k] = out.get(k, 0) + 1
    return out


def arm_exes(folder):
    """{arm: sorted pai-body exe sha12s} from row-9784.sh's arms.txt beside the blocks folder (its readbacks; lamp-body in runs
    from before the rename)."""
    out, arm = {"A": set(), "B": set()}, None
    try:
        with open(os.path.join(folder, "..", "arms.txt")) as f:
            for line in f:
                h = re.match(r"\S+ arm ([AB])\b", line)
                if h:
                    arm = h[1]
                elif arm and line.startswith(("pai-body ", "lamp-body ")):
                    out[arm].add(line.split()[2][:12])
    except OSError:
        pass
    return {k: sorted(v) for k, v in out.items()}


def installed_build(folder):
    try:
        with open(os.path.join(folder, "..", "state-before.txt")) as f:
            return next((l.strip() for l in f if l.startswith("build ")), "build unread")
    except OSError:
        return "build unread (no state-before.txt)"


def held_ms(events):
    """B only (#9820 c80b650f4f): the ms each hearing was held for the voice's line before the body took it."""
    return [int(m[1]) for e in events for m in [HELD.search(e[2])] if m]


def blocks(folder):
    found = []
    for path in glob.glob(os.path.join(folder, "*-ab-*.json")):
        m = BLOCK.match(os.path.basename(path))
        if m and not path.endswith(".plays.json"):
            found.append((int(m[3]), m[2], m[1], path))
    return sorted(found)


def recall_times(result, events):
    """#9861, scene F's answered asks: (first sound s, real answer s) each, from play end. With the recall line said
    for the request, its first piece is the line and the real answer is the next piece; else both are the first sound."""
    said = {int(m[1]) for e in events if (m := score.RX["recall_line"].search(e[2]))}
    audio = {q["id"]: sorted(q["audio"]) for q in requests(events).values() if q["audio"]}
    out = []
    for l in result.get("lines", []):
        first, rid = l.get("latency_s"), l.get("request_id")
        if l.get("scene") != "F" or first is None:
            continue
        a = audio.get(rid, [])   # ponytail: keyed by request number only; a pid restart mid-block could alias one
        real = first + (a[1][0] - a[0][0]) if rid in said and len(a) > 1 else None if rid in said else first
        out.append((first, real, rid in said))
    return out


def arm_summary(items):
    out = {"blocks": [], "rows": {}, "scenes": {}, "exposure_s": 0, "c_named": {"n": 0, "ok": 0}, "held_by": {}, "call_moved": {}, "by_voice": {}, "implicit": dict.fromkeys(IMPLICIT, 0),
           "first_audio_ms": [], "ace_latency_s": [], "perk_up_s": [], "held_ms": [], "wakes": 0, "skills": {},
           "recall_first_s": [], "recall_real_s": [], "recall_asks": 0, "recall_said": 0}
    for _, label, result, events in items:
        out["blocks"].append(label)
        out["exposure_s"] += result["bad_moments"].get("exposure_s") or 0
        # C's follow-ups said as fresh calls after a miss (#10173): each arm's mix is its own misses' doing.
        for l in result.get("lines", []):
            # #10173: which rule held each line meant for an answer, per scene (an untagged hold is "other").
            if l.get("outcome") == "held" and l.get("expect") == "answer":
                by = out["held_by"].setdefault(l["scene"], {})
                by[l.get("held_by") or "other"] = by.get(l.get("held_by") or "other", 0) + 1
            # #10173: lines meant for an answer by the kit's voice that said them: the wake's ground (weak voices) apart
            # from a rule's (every voice).
            if l.get("expect", "answer") == "answer" and l.get("voice"):
                v = out["by_voice"].setdefault(l["voice"], {})
                v[l.get("outcome", "unknown")] = v.get(l.get("outcome", "unknown"), 0) + 1
            # #10173 (point 6): each bare call (B, G): did the body move by 1 s after its end?
            if l.get("scene") in ("B", "G") and l.get("call_moved_within_1s") is not None:
                cm = out["call_moved"].setdefault(l["scene"], {"n": 0, "moved": 0})
                cm["n"] += 1
                cm["moved"] += bool(l["call_moved_within_1s"])
            if l.get("scene") == "C" and l.get("named"):
                out["c_named"]["n"] += 1
                out["c_named"]["ok"] += l.get("outcome") == "answered"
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
        out["held_ms"] += held_ms(events)
        for first, real, said in recall_times(result, events):
            out["recall_asks"] += 1
            out["recall_said"] += said
            out["recall_first_s"].append(first)
            if real is not None:
                out["recall_real_s"].append(real)
        for k, v in skill_runs(events).items():
            out["skills"][k] = out["skills"].get(k, 0) + v
        out["wakes"] += sum(1 for e in events if score.RX["wake"].search(e[2]))
    for k in ("first_audio_ms", "ace_latency_s", "perk_up_s", "held_ms", "recall_first_s", "recall_real_s"):
        xs = out.pop(k)
        out[k] = {"n": len(xs), "p50": pct(xs, .5), "p90": pct(xs, .9)}
    out["rates"] = rates(out["rows"], out["exposure_s"])
    return out


def rates(rows, exposure_s):
    """Known bad moments per scene-hour (the scorer's exposure), every row and the voice lane's, with the most the
    unknowns could add: the number #10173 reports against 25.0 whether or not the compare can give a verdict
    (Core Loop, 11 Dec: coreb's compare was undefined, c7621472803). None without exposure."""
    hours = exposure_s / 3600
    if hours <= 0:
        return None
    per = lambda n: round(n / hours, 2)
    lane = [rows.get(k, {"known": 0, "unknown": 0}) for k in VOICE_LANE]
    known, unknown = sum(r["known"] for r in lane), sum(r["unknown"] for r in lane)
    total = sum(r["known"] for r in rows.values())
    return {"scene_hours": round(hours, 3), "rows": {k: per(r["known"]) for k, r in rows.items()},
            "all_known": per(total), "voice_lane": {"known": known, "unknown": unknown, "per_hour": per(known),
                                                    "per_hour_at_most": per(known + unknown)}}


def sign_test(b, c):
    """Exact two-sided sign test (McNemar's exact form) on b and c discordant lines; None with none."""
    n = b + c
    if not n:
        return None
    tail = sum(math.comb(n, k) for k in range(min(b, c) + 1)) / 2 ** n
    return round(min(1.0, 2 * tail), 4)


# #10173 (c7640436605): a line meant for an answer is bad when not answered within 5 s of its end.
ANSWER_WITHIN_S = 5.0


def bad_line(line, kind):
    """#10173's one definition (c7640436605): a line is one bad moment when an answer line is not answered within
    ANSWER_WITHIN_S of its end (held, not heard, late, or answered later), a hold line is answered, or the lamp spoke
    over it and did not yield. None when unknown: an answered answer line with no latency_s (no first sound measured,
    or excluded as missing_question_start), unless spoken over without yielding, which is bad whatever its latency.
    An answer begun before its line ended (before_play_end) is within 5 s; a hold line answered late is bad."""
    if line.get("lamp_spoke_over_it") and not line.get("lamp_yielded"):
        return True
    answered = line.get("outcome") == "answered"
    if kind == "hold":   # answered at once or by a later request, as bad_moments counts a room answer (Sixth, P2)
        return line.get("outcome") in ("answered", "late")
    if not answered:
        return True
    if line.get("latency_exclusion") == "before_play_end":   # its answer began before the line ended: within 5 s
        return False
    latency = line.get("latency_s")
    return None if latency is None else latency > ANSWER_WITHIN_S


def paired(pair_results):
    """#10173 (the PM's c7627503646 point 4): every scripted line plays in both arms of a pair, so compare per line.
    A line meant for an answer counts for an arm when answered; a hold line (D, G) counts against an arm when
    answered. Lines with an unknown outcome in either arm, or in one arm only, are counted apart, never guessed.
    The goal's row ("bad") judges each line by bad_line."""
    out = {}
    for kind in ("answer", "hold", "bad"):
        out[kind] = {"both": 0, "neither": 0, "a_only": 0, "b_only": 0, "unknown": 0, "unpaired": 0}
    for a_result, b_result in pair_results:
        def by_line(result):
            # Reviewer 3's P3 on #9784: a line scored "not heard" only because no request reached it
            # (in_the_calls_request False) is unknown when the block's journal capture is not known complete, as
            # architecture_report treats "not heard" in an incomplete block.
            complete = result.get("journal_capture_complete") is True
            return {(l["scene"], l.get("i"), l.get("role")):
                    (dict(l, outcome="unknown") if l.get("in_the_calls_request") is False and not complete
                     and l.get("outcome") == "not heard" else l)
                    for l in result.get("lines", [])}
        a, b = by_line(a_result), by_line(b_result)
        for key in set(a) | set(b):
            la, lb = a.get(key), b.get(key)
            kind = (la or lb).get("expect", "answer")
            row = out["hold" if kind == "hold" else "answer"]
            # A line played in one arm only (D's room talk plays as many lines as its time allows, the PM's point 2)
            # has no partner: unpaired, not unknown.
            if la is None or lb is None:
                row["unpaired"] += 1
                out["bad"]["unpaired"] += 1
                continue
            if "unknown" in (la.get("outcome"), lb.get("outcome")):
                row["unknown"] += 1
                out["bad"]["unknown"] += 1
                continue
            ya, yb = la.get("outcome") == "answered", lb.get("outcome") == "answered"
            row["both" if ya and yb else "neither" if not (ya or yb) else "a_only" if ya else "b_only"] += 1
            xa, xb = bad_line(la, kind), bad_line(lb, kind)
            if None in (xa, xb):
                out["bad"]["unknown"] += 1
                continue
            out["bad"]["both" if xa and xb else "neither" if not (xa or xb) else "a_only" if xa else "b_only"] += 1
    for row in out.values():
        row["p"] = sign_test(row["a_only"], row["b_only"])
    goal(out["bad"])
    return out


GOAL_RATIO = 0.86
# macOS novelty voices among the kit's ten: the goal's number is also given without their lines, beside the full one
# (#10173 c7642176705: STT's name words fail on them far more than on the rest). Never in its place.
NOVELTY_VOICES = ("Albert", "Junior")   # #10173: 25.0 against 29.0 (-14%), kept as a ratio of the two arms in one session


def goal(row):
    """#10173's number: bad moments per 100 known paired lines in each arm, B over A, and whether it is met (B at most
    0.86 x A and the sign test on the discordant lines p < 0.05 in B's favour). Unknown lines are given as the bound."""
    n = row["both"] + row["neither"] + row["a_only"] + row["b_only"]
    bad_a, bad_b = row["both"] + row["a_only"], row["both"] + row["b_only"]
    row["n"] = n
    row["per100_a"] = round(100 * bad_a / n, 1) if n else None
    row["per100_b"] = round(100 * bad_b / n, 1) if n else None
    row["ratio"] = round(bad_b / bad_a, 3) if bad_a else None
    row["met"] = bool(row["ratio"] is not None and row["ratio"] <= GOAL_RATIO
                      and row["b_only"] < row["a_only"] and row["p"] < 0.05)


def report(folder):
    arms, builds, arm_builds = {"A": {}, "B": {}}, set(), {"A": set(), "B": set()}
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
        arm_builds[arm].add(build)
    pairs = sorted(arms["A"].keys() & arms["B"].keys())
    single = sorted(arms["A"].keys() ^ arms["B"].keys())
    out = {"pairs": len(pairs), "unpaired_blocks": single, "builds": sorted(builds),
           "A": arm_summary([arms["A"][p] for p in pairs]), "B": arm_summary([arms["B"][p] for p in pairs])}
    out["compare"] = bad_moments.compare([arms["A"][p][2]["bad_moments"] for p in pairs],
                                         [arms["B"][p][2]["bad_moments"] for p in pairs])
    out["paired"] = paired([(arms["A"][p][2], arms["B"][p][2]) for p in pairs])

    def no_novelty(result):
        return {**result, "lines": [l for l in result.get("lines", []) if l.get("voice") not in NOVELTY_VOICES]}
    if any(l.get("voice") for p in pairs for l in arms["A"][p][2].get("lines", [])):
        out["paired_no_novelty"] = paired([(no_novelty(arms["A"][p][2]), no_novelty(arms["B"][p][2])) for p in pairs])
    out["installed"] = installed_build(folder)
    for arm, shas in arm_exes(folder).items():
        out[arm]["body_exe"] = shas
    # #10671: AB_BUILD_ARMS=1 compares two whole builds, one per arm (each arm's blocks all on its own build).
    one_each = (os.environ.get("AB_BUILD_ARMS") == "1" and all(len(v) == 1 for v in arm_builds.values())
                and arm_builds["A"] != arm_builds["B"])
    out["ok"] = bool(pairs) and not single and (len(builds) == 1 or one_each)
    return out


def text(r):
    lines = [f"AB pairs {r['pairs']} (unpaired {r['unpaired_blocks'] or 'none'}), build(s) {', '.join(r['builds']) or 'none'};"
             f" installed: {r.get('installed', 'build unread')} (B's lamp-body is #9820 on lamp-voice @5b1b06abb3)"]
    for arm in ("A", "B"):
        a = r[arm]
        lines.append(f"arm {arm} blocks {' '.join(a['blocks']) or 'none'}")
        lines += [f"  bad {name:<26} known {v['known']}, unknown {v['unknown']}" for name, v in a["rows"].items()]
        rt = a.get("rates")
        if rt:
            vl = rt["voice_lane"]
            lines.append(f"  per scene-hour ({rt['scene_hours']} scene-h): all rows known {rt['all_known']}; voice lane"
                         f" ({' + '.join(VOICE_LANE)}) known {vl['known']} = {vl['per_hour']}/h, with its {vl['unknown']}"
                         f" unknown at most {vl['per_hour_at_most']}/h")
        else:
            lines.append("  per scene-hour: no exposure")
        lines += [f"  scene {s}: answered {v['ok']}/{v['n']}, late {v['late']}, held {v['held']}, not heard {v['not_heard']},"
                  f" unknown {v['unknown']}" for s, v in a["scenes"].items() if s not in ("F", "G") or v["n"]]
        if a["c_named"]["n"]:
            lines.append(f"  scene C named after a miss: answered {a['c_named']['ok']}/{a['c_named']['n']}"
                         " (within scene C above)")
        if a["by_voice"]:
            lines.append("  lines meant for an answer, by voice: " + "; ".join(
                f"{v} " + ", ".join(f"{k} {n}" for k, n in sorted(o.items())) for v, o in sorted(a["by_voice"].items())))
        if a["call_moved"]:
            lines.append("  bare call, body moved by 1 s after it: " + ", ".join(
                f"scene {s} {v['moved']}/{v['n']} (no move {v['n'] - v['moved']})" for s, v in sorted(a["call_moved"].items())))
        for s, by in sorted(a["held_by"].items()):
            lines.append(f"  scene {s} held, by rule: " + ", ".join(f"{k} {v}" for k, v in sorted(by.items(), key=lambda kv: (-kv[1], kv[0]))))
        lines.append("  implicit: " + ", ".join(f"{k} {v}" for k, v in a["implicit"].items()))
        f, l, p = a["first_audio_ms"], a["ace_latency_s"], a["perk_up_s"]
        lines.append(f"  first answer audio p50 {f['p50']} ms, p90 {f['p90']} ms (n={f['n']});"
                     f" A/C/E play end -> speaker p50 {l['p50']} s, p90 {l['p90']} s (n={l['n']})")
        h = a["held_ms"]
        lines.append(f"  perk-up (call start -> first body move, 'gesture called') p50 {p['p50']} s, p90 {p['p90']} s"
                     f" (n={p['n']} of {a['wakes']} wakes)")
        lines.append(f"  body turns without a line: stray turns {a['implicit']['stray_turns']}, not turned (B's hold let go)"
                     f" {a['implicit']['not_turned']}; held for the line p50 {h['p50']} ms, p90 {h['p90']} ms (n={h['n']})")
        if a["recall_asks"]:
            rf, rr = a["recall_first_s"], a["recall_real_s"]
            lines.append(f"  recall asks (F, answered {a['recall_asks']}, recall line on {a['recall_said']}): first sound p50"
                         f" {rf['p50']} s, p90 {rf['p90']} s (n={rf['n']}); real answer p50 {rr['p50']} s, p90 {rr['p90']} s"
                         f" (n={rr['n']})")
        lines.append("  self-started skill runs: " + (", ".join(f"{k} {v}" for k, v in sorted(a["skills"].items())) or "none"))
        lines.append(f"  pai-body exe {', '.join(a.get('body_exe') or []) or 'unread'}")
    c = r["compare"]
    extra = "".join(f", {k} {c[k]:.3g}" for k in ("ratio_at_least", "hours_for_hundredfold") if k in c)
    lines.append(f"compare (A baseline, B new): status {c['status']}, reason {c['reason']}, ratio {c['ratio']}, "
                 f"keep {c['keep']}, A total {c['baseline']['total']}, B total {c['new']['total']}{extra}")
    for kind, what in (("answer", "lines meant for an answer, answered"), ("hold", "hold lines (D, G), answered (bad)")):
        pr = (r.get("paired") or {}).get(kind)
        if pr:
            lines.append(f"paired per line, {what}: both {pr['both']}, neither {pr['neither']}, A only {pr['a_only']},"
                         f" B only {pr['b_only']}, unknown {pr['unknown']}, unpaired {pr.get('unpaired', 0)}; sign test p {pr['p']}")
    g = (r.get("paired") or {}).get("bad")
    if g:
        lines.append(f"goal #10173, bad moments per 100 paired lines: A {g['per100_a']}, B {g['per100_b']}, B/A {g['ratio']}"
                     f" (target <= {GOAL_RATIO}); bad in A only {g['a_only']}, B only {g['b_only']}, sign test p {g['p']};"
                     f" {'MET' if g['met'] else 'not met'} (n {g['n']}, unknown {g['unknown']}, unpaired {g['unpaired']})")
    g = (r.get("paired_no_novelty") or {}).get("bad")
    if g:
        lines.append(f"goal #10173 without {' and '.join(NOVELTY_VOICES)} (beside, not instead): A {g['per100_a']},"
                     f" B {g['per100_b']}, B/A {g['ratio']}; A only {g['a_only']}, B only {g['b_only']}, p {g['p']};"
                     f" {'MET' if g['met'] else 'not met'} (n {g['n']}, unknown {g['unknown']}, unpaired {g['unpaired']})")
    return "\n".join(lines)


def main(argv):
    if len(argv) != 2:
        print(__doc__)
        return 64
    r = report(argv[1])
    # A run writes its report once, into a new folder. A later read of a kept folder (by a newer kit) never replaces
    # it: it is written beside it, by the time it was read (Core Loop overwrote coreb's on 12 Dec 08:26, #10173).
    path = os.path.join(argv[1], "ab-report.json")
    if os.path.exists(path):
        path = os.path.join(argv[1], time.strftime("ab-report.reread-%Y%m%d-%H%M%S.json"))
    with open(path, "x") as f:
        json.dump(r, f, indent=1)
    print(text(r))
    if not path.endswith("/ab-report.json"):
        print(f"(kept: the folder's own ab-report.json; this read is {os.path.basename(path)})")
    return 0 if r["ok"] else 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
