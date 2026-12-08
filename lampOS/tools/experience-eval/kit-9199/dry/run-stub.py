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

ap = argparse.ArgumentParser()
ap.add_argument("--label")
ap.add_argument("--switches")
ap.add_argument("--scenes")
ap.add_argument("--no-day-zone", action="store_true")
args = ap.parse_args()
arm = args.label.split("-")[1][0]
out = os.environ["EVAL_RESULTS"]
os.makedirs(out, exist_ok=True)
base = os.path.join(out, f"18407-{args.label}-{datetime.datetime.now():%Y%m%d-%H%M}")
plan = [("A", 1.2), ("A", 1.4), ("B", 1.6), ("C", 1.1), ("E", 1.3)]
lines = [{"utterance_id": i, "scene": s, "outcome": "held" if arm == "A" and i == 1 else "answered",
          "latency_s": None if arm == "A" and i == 1 else lat, "lamp_spoke_over_it": False} for i, (s, lat) in enumerate(plan)]
for line in lines:
    line["direct"] = line["outcome"] == "answered"
result = {"mode": "played", "build": "18407", "label": args.label, "switches": args.switches, "lines": lines,
          "measurement": {"duration_s": 1800, "complete": True},
          "answer_correctness": {"qualification": "qualified", "lines": [
              {"utterance_id": l["utterance_id"], "verdict": "correct"} for l in lines if l["outcome"] == "answered"]},
          "measured_bad_moments": {"coverage": ["false_wake", "repeat"], "events": []},
          "rows": {k: {"n": sum(l["scene"] == s for l in lines), "ok": sum(l["scene"] == s and l["direct"] for l in lines),
                       "held": sum(l["scene"] == s and l["outcome"] == "held" for l in lines)}
                   for s, k in (("A", "calls_answered"), ("B", "call_then_pause_answered"), ("C", "follow_ups_answered"),
                                ("E", "room_questions_answered"))},
          "implicit": {"wakes": {"count": 3}, "turns": {"count": 3}, "stray_turns": {"count": 0},
                       "cut_ins": {"count": 0}, "yields": {"count": 1 if arm == "B" else 0}}}
result["bad_moments"] = bad_moments.score(result)
with open(base + ".json", "w") as f:
    json.dump(result, f)
t, lag, boot = time.time(), 0.4, "boot-" + "0" * 32
with open(base + ".journal", "w") as f:
    for i in range(3):
        w = t + 30 * i
        f.write(f"{w:.6f} {boot} lamp-name[1]: lamp-name: accepted-wake counts-only\n")
        if arm == "B":   # stable's lamp-body writes nothing when it takes a call; #9820 c80b650f4f says the ms held
            f.write(f"{w + lag:.6f} {boot} lamp-body[2]: lamp-body: a name hearing taken as a call {int(lag * 1000)} ms "
                    f"after it, on the voice's line (LAMP_BODY_CALL_NEEDS_LINE)\n")
        f.write(f"{w + 3:.6f} {boot} lamp-voice[3]: lamp-voice second: request {i + 1} first answer audio "
                f"{1500 + 100 * i} ms after the words were heard\n")
print(f"written {base}.json")
