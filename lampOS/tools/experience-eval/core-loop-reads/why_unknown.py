# Run from the kit folder of core-loop/kit-heldby-p3: python3 -B -I why_unknown.py BLOCKS. Read-only (reads the blocks'
# .journal and .json, writes nothing). For each B question and G room line scored unknown, prints numbers only: the
# arm, scene, index, and every request whose start or input end falls from the call's start to 3 s after the line's
# end: its owner (call, line or other), its start and input end in s from the line's start, its words, its first
# verdict, and the call's own word count.
import json, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import evaluation, reporting, score
for base in reporting.saved_bases(sys.argv[1]):
    data = json.load(open(str(base) + ".json"))
    if "plays" not in data or not isinstance(data.get("clock_offset_s"), (int, float)):
        continue
    events = score.parse(open(str(base) + ".journal").read().splitlines())
    r = score.score_played(events, data["plays"], data["clock_offset_s"], uncertainty=data.get("clock_uncertainty_s", .001))
    slots = evaluation._plays(data["plays"], data["clock_offset_s"])
    reqs = evaluation.with_heard_starts(evaluation.requests(events))
    owners = evaluation.ownership(reqs, slots, data.get("clock_uncertainty_s", .001))
    arm = "B" if "-B" in base.name else "A"
    by = {(s["play"]["scene"], s["play"]["i"], s["role"]): s for s in slots}
    for l in r["lines"]:
        if l["scene"] not in ("B", "G") or l["outcome"] != "unknown":
            continue
        line = by.get((l["scene"], l["i"], l.get("role")))
        call = by.get((l["scene"], l["i"], "call"))
        if line is None or call is None:
            print(arm, l["scene"], l["i"], "no slots"); continue
        a = line["a"]
        print(arm, l["scene"], l["i"], "call", round(call["a"] - a, 2), round(call["b"] - a, 2), "words", call["play"].get("word_count"),
              "line ends", round(line["b"] - a, 2), "uncertainty", data.get("clock_uncertainty_s"))
        for key, q in reqs.items():
            t0, t1 = q["began"], q["input_end"]
            if not any(x is not None and call["a"] - 0.5 <= x <= line["b"] + 3 for x in (t0, t1)):
                continue
            o = owners[key]
            who = "call" if o["owner"] == call["index"] else "line" if o["owner"] == line["index"] else (o["status"] + ":" + str(o["reason"]))
            v = q["verdicts"][0][1] if q["verdicts"] else None
            print("   req", who, "start", None if t0 is None else round(t0 - a, 2), "input_end", None if t1 is None else round(t1 - a, 2),
                  "words", q["words"], "verdict", v)
