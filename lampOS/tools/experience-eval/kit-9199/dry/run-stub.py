#!/usr/bin/env python3
"""DRY stub run.py for row-9784.sh AB=1 (#9784): plays nothing, reaches no lamp. Writes one block's result the way
run.py names it (EVAL_RESULTS/18407-<label>-<stamp>.json + .journal), scored by the kit's own bad_moments.score:
arm A has one held call (one bad moment), arm B none; 3 wakes each, the gesture 0.3 s (A) or 1.1 s (B) after."""
import argparse
import datetime
import json
import os
import sys
import time

sys.path.insert(0, os.environ["DRY_KIT"])
import bad_moments  # noqa: E402
import journal_counts  # noqa: E402

ap = argparse.ArgumentParser()
ap.add_argument("--label")
ap.add_argument("--switches")
ap.add_argument("--scenes")
ap.add_argument("--no-day-zone", action="store_true")
args = ap.parse_args()
if os.environ.get('SPEAKER_OWNER') == '1':
    root = os.environ['EVAL_SPEAKER_ROOT']
    assert json.loads(open(os.path.join(root, 'config.json')).read())['generation'] == os.environ['EVAL_SPEAKER_GENERATION']
    with open(os.path.join(os.environ['DRY_WORLD_DIR'], 'owner-blocks'), 'a') as stream:
        stream.write(args.label+'\n')
    time.sleep(float(os.environ.get('DRY_OWNER_BLOCK_S', '0')))
arm = args.label.split("-")[1][0]
out = os.environ["EVAL_RESULTS"]
os.makedirs(out, exist_ok=True)
base = os.path.join(out, f"18407-{args.label}-{datetime.datetime.now():%Y%m%d-%H%M}")
plan = [("A", 1.2), ("A", 1.4), ("B", 1.6), ("C", 1.1), ("E", 1.3)]
# #9861's arm adds scene F: one recall ask, request 9; B says the recall line first (1.6 s), its answer 2.5 s later.
recall = "F" in (args.scenes or "").split(",")
if recall:
    plan.append(("F", 3.5 if arm == "A" else 1.6))
lines = [{"utterance_id": i, "scene": s, "outcome": "held" if arm == "A" and i == 1 else "answered",
          "latency_s": None if arm == "A" and i == 1 else lat, "lamp_spoke_over_it": False} for i, (s, lat) in enumerate(plan)]
for line in lines:
    line["direct"] = line["outcome"] == "answered"
    if line["scene"] == "F":
        line["request_id"] = 9
result = {"mode": "played", "build": "18407", "label": args.label, "switches": args.switches, "lines": lines,
          "measurement": {"duration_s": 1800, "complete": True},
          "answer_correctness": {"qualification": "qualified", "lines": [
              {"utterance_id": l["utterance_id"], "verdict": "correct"} for l in lines if l["outcome"] == "answered"]},
          "measured_bad_moments": {"coverage": ["false_wake", "repeat"], "events": []},
          "rows": {k: {"n": sum(l["scene"] == s for l in lines), "ok": sum(l["scene"] == s and l["direct"] for l in lines),
                       "held": sum(l["scene"] == s and l["outcome"] == "held" for l in lines)}
                   for s, k in (("A", "calls_answered"), ("B", "call_then_pause_answered"), ("C", "follow_ups_answered"),
                                ("E", "room_questions_answered"), ("F", "recall_questions_answered"))},
          "implicit": {"wakes": {"count": 3}, "turns": {"count": 3}, "stray_turns": {"count": 0},
                       "cut_ins": {"count": 0}, "yields": {"count": 1 if arm == "B" else 0},
                       "recall_lines": {"count": 1 if arm == "B" and recall else 0}}}
result["bad_moments"] = bad_moments.score(result)
with open(base + ".json", "w") as f:
    json.dump(result, f)
t = time.time()
# Every line through run.py's own filter, as the lamp's journal JSON (Sixth's 17:50 HOLD: a kept-looking line written
# straight into .journal bypassed sanitize). A call began 300 ms before its wake line; the body's first move (stable's
# "step N gesture called") 0.2 s after the wake in A, 0.6 s in B (held 400 ms for the line, #9820).
body = 0.2 if arm == "A" else 0.6


def kept(unit, at, message):
    line = journal_counts.sanitize(json.dumps({
        "_SYSTEMD_UNIT": unit + ".service", "_PID": "2", "_BOOT_ID": "0" * 32,
        "__REALTIME_TIMESTAMP": str(int(at * 1_000_000)), "MESSAGE": message}))
    assert line, f"sanitize dropped {unit}: {message}"
    return line if line.endswith("\n") else line + "\n"


with open(base + ".journal", "w") as f:
    for i in range(3):
        w = t + 30 * i
        f.write(kept("lamp-name", w, "lamp-name: heard its name: score=0.950 began_ms_ago=300"))
        if arm == "B":
            f.write(kept("lamp-body", w + 0.4, "lamp-body: a name hearing taken as a call 400 ms after it, on the "
                                               "voice's line (LAMP_BODY_CALL_NEEDS_LINE)"))
        f.write(kept("lamp-body", w + body, "lamp-body: step 812 gesture called"))
        f.write(f"{w + 3:.6f} boot-{'0' * 32} lamp-voice[3]: lamp-voice second: request {i + 1} first answer audio "
                f"{1500 + 100 * i} ms after the words were heard\n")
    # Self-started skill runs: A (LAMP_SKILLS_ASK=skip) says a stretch over a talk; B asks the Policy, which holds it.
    if arm == "A":
        f.write(kept("lamp-skills", t + 95, "lamp-skills: skill:stretch: say: dropped (the asker stopped)"))
    else:
        f.write(kept("lamp-policy", t + 95, "lamp-policy: moment decision ask=7 about=addon act=unprompted choice=wait "
                                             "hold=talking by=rule shadow=false"))
        f.write(kept("lamp-policy", t + 99, "lamp-policy: moment decision ask=9 about=moment act=reminder choice=wait "
                                             "hold=talking by=rule shadow=false after 2 alike"))
    if recall:
        if arm == "B":
            f.write(kept("lamp-voice", t + 120, 'lamp-voice second: request 9: a recall is unanswered 1500 ms after the '
                                               'line with nothing said; said "Let me check." (LAMP_RECALL_CHECKING_LINE)'))
        for k, at in enumerate((0.0, 2.5) if arm == "B" else (0.0,)):
            f.write(kept("lamp-voice", t + 121 + at, f"lamp-voice second: request 9 piece {k} handed to the speaker: "
                                                    f"900 ms of audio"))
# DRY_SPK_MOVE=<label>: the bedtime cap lands inside that block (the speaker on card0 goes to 35%).
if os.environ.get("DRY_SPK_MOVE") == args.label:
    st = os.path.join(os.environ["DRY_WORLD_DIR"], "state.txt")
    with open(st) as f:
        state = f.read()
    with open(st, "w") as f:
        f.write(state.replace("speaker card0 [80%] [on]", "speaker card0 [35%] [on]"))
print(f"scenes {args.scenes}")
print(f"written {base}.json")

# Speaker-Mac controls changed from outside during this synthetic block.
suffix = '-remote' if os.environ.get('LAMP_SPEAKER') else ''
if os.environ.get('DRY_MAC_MUTE') == args.label:
    with open(os.path.join(os.environ['DRY_WORLD_DIR'], 'macmute' + suffix), 'w') as f:
        f.write('true')
if os.environ.get('DRY_MAC_MOVE') == args.label:
    with open(os.path.join(os.environ['DRY_WORLD_DIR'], 'macvol' + suffix), 'w') as f:
        f.write('24')
