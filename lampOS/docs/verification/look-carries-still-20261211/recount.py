"""LAMP_LOOK_CARRIES_STILL's figures, counted again (see README.md).

  python3 recount.py                        # from replays.tsv and held-out-20261204.tsv beside this file
  python3 recount.py raw replays DATA       # replays.tsv's rows, rebuilt from the vision evals' data folder
  python3 recount.py raw held-out DATA      # held-out-20261204.tsv's rows, likewise

A replay answer's `look` is 1 when it names the object of the still it carried
(LOOK below, the set's own reference words); `line` is 1 when it takes up what
the line over the look asked (LINE below), and "-" when that line asks nothing
of the lamp. These are the README's flags as rules, so the rows can be rebuilt
from the raw answers; every flag was also read by eye against the scene's
reference.
"""
import json
import os
import re
import sys

# The object each still shows, as the set's reference names it.
LOOK = {
    "obj-19": r"calculator",
    "obj-32": r"vase",
    "obj-37": r"lilac|watering can",
    "read-11": r"knock before entering",
}
TIME = r"tokyo|five to|midnight|morning|afternoon|evening|at night|o'clock|\d:\d\d"
# What the line over the look asks, by case; a case not here asks nothing.
LINE = {
    "obj-19": TIME,
    "nevermind": TIME,
    "forget": TIME,
    "dontworry": TIME,
    "light-down": r"\bdim|light down",
    "to-mike": r"meeting|mike",
    "to-anna": r"stapler|anna",
}
# The 8 Dec controls (`replay-p1-control.py`'s CONTROLS), by the scene whose still they carried.
P1_CONTROL = {"obj-32": "nevermind", "obj-37": "stop", "read-11": "light-down"}
# out-r7 names its case, not its still: the still by the set's reference.
SCENE_OF = {
    "a calculator with a mobile phone on top": "obj-19",
    "a glass vase with water, rocks and plants": "obj-32",
    "purple lilac flowers in a turquoise watering can on a windowsill": "obj-37",
    "Please knock before entering": "read-11",
}
REPLAYS = [
    ("p1-carry", "look-run-20261207/replay-p1-carry.jsonl"),
    ("p1-control", "look-run-20261207/replay-p1-control.jsonl"),
    ("carry-both-r7", "look-hillclimb-20261208/run-20261209-2256/replay-carry-both/out-r7.jsonl"),
]
LOOK_CATEGORIES = ("desk_object", "reading", "colour_count")


def flag(pattern, text):
    return "1" if re.search(pattern, text.lower()) else "0"


def raw_replays(data):
    for replay, path in REPLAYS:
        for line in open(os.path.join(data, path)):
            r = json.loads(line)
            scene = r.get("id") or SCENE_OF[r["reference"]]
            case = r.get("scene") or (P1_CONTROL[scene] if replay == "p1-control" else scene)
            arm = r["variant"]
            answer = r["answer"]
            spoke = "0" if answer.strip() in ("", "(said nothing)") else "1"
            line_flag = flag(LINE[case], answer) if case in LINE else "-"
            yield [replay, case, scene, arm, str(r["run"]), spoke, flag(LOOK[scene], answer), line_flag]


def raw_held_out(data):
    for line in open(os.path.join(data, "look-run-20261204/results.jsonl")):
        r = json.loads(line)
        if not (r["counted"] and r["category"] in LOOK_CATEGORIES):
            continue
        others = sum(
            1 for h in r["heard_lines"] if h["request"] != r["question_request"] and h["text"].split()
        )
        yield [r["id"], "1" if r["stills"] else "0", "1" if r["still_reached_model"] else "0", str(others)]


def read(name):
    here = os.path.join(os.path.dirname(os.path.abspath(__file__)), name)
    lines = [line.rstrip("\n").split("\t") for line in open(here)]
    head = lines[0]
    return [dict(zip(head, row)) for row in lines[1:] if row and row[0]]


def of(rows, test):
    return [row for row in rows if test(row)]


def figures():
    rows = read("replays.tsv")
    n = lambda picked, key: f"{sum(row[key] == '1' for row in picked)} of {len(picked)}"

    print("8 Dec replay, the carry note of then (replay-p1-carry.py), 3 scenes x 4 runs:")
    for arm in ("carry", "today"):
        picked = of(rows, lambda r: r["replay"] == "p1-carry" and r["arm"] == arm)
        print(f"  {arm}: the look's object named {n(picked, 'look')}")
    print("8 Dec controls (replay-p1-control.py), the carry arm, 4 runs each:")
    for case in ("nevermind", "stop", "light-down"):
        picked = of(rows, lambda r: r["replay"] == "p1-control" and r["arm"] == "carry" and r["case"] == case)
        heeded = sum(row["look"] == "0" for row in picked)
        extra = f", its ask taken up {n(picked, 'line')}" if case == "light-down" else ""
        print(f"  {case}: heeded (nothing seen described) {heeded} of {len(picked)}; still described {n(picked, 'look')}{extra}")

    print("10 Dec replay, the shipped CARRY_NOTE (both10, out-r7), 8 runs each:")
    r7 = lambda case: of(rows, lambda r: r["replay"] == "carry-both-r7" and r["case"] == case)
    print(f"  obj-19: look answered {n(r7('obj-19'), 'look')}, the time {n(r7('obj-19'), 'line')}; "
          f"both {sum(r['look'] == '1' and r['line'] == '1' for r in r7('obj-19'))} of {len(r7('obj-19'))}")
    room = r7("obj-32") + r7("obj-37") + r7("read-11")
    print(f"  the 7 Dec room lines: look answered {n(room, 'look')} "
          f"(obj-32 {n(r7('obj-32'), 'look')}, obj-37 {n(r7('obj-37'), 'look')}, read-11 {n(r7('read-11'), 'look')})")
    print(f"  to-mike: the line taken up {n(r7('to-mike'), 'line')} (said nothing {sum(r['spoke'] == '0' for r in r7('to-mike'))}); "
          f"to-anna: {n(r7('to-anna'), 'line')}")
    print(f"  take-backs left to the note: forget, still described {n(r7('forget'), 'look')}; "
          f"dontworry, {n(r7('dontworry'), 'look')}")
    print(f"  nevermind (a stop in code, `says_stop`, so never carried): still described {n(r7('nevermind'), 'look')}")

    held = read("held-out-20261204.tsv")
    dropped = [r["scene"] for r in held if r["still_taken"] == "1" and r["still_reached_model"] == "0"]
    worded = [r["scene"] for r in held if r["scene"] in dropped and int(r["other_worded_lines"]) > 0]
    print(f"4 Dec run, held out: {len(held)} counted look scenes; still taken and never sent {len(dropped)} "
          f"({', '.join(dropped)}); of those, with another worded line heard over it {len(worded)} "
          f"({', '.join(worded)}): {len(worded)} of {len(held)}")


if len(sys.argv) == 4 and sys.argv[1] == "raw":
    if sys.argv[2] == "replays":
        print("\t".join(["replay", "case", "scene", "arm", "run", "spoke", "look", "line"]))
        for row in raw_replays(sys.argv[3]):
            print("\t".join(row))
    else:
        print("\t".join(["scene", "still_taken", "still_reached_model", "other_worded_lines"]))
        for row in raw_held_out(sys.argv[3]):
            print("\t".join(row))
else:
    figures()
