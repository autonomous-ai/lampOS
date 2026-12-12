#!/usr/bin/env python3
"""Goal 2's yes or no for shipping the words rule (#9697, the PM's
c7642228002 and c7643649006): on talk legs, does any answer come from a
path the product lacks? Registered in c7642249536 and c7643476817.

Word-free: it reads only times, reason codes and path codes.

    python3 -I newpath_read.py LEGS.tsv ANSWERS.tsv [FOREIGN.tsv]

LEGS.tsv (header, tab-separated; times as seconds on one clock, or ISO 8601
stamps with their offset, as the Counts helper's exporter writes them):
    leg  start  end
- the leg's valid span(s); a leg may have several rows.

ANSWERS.tsv (header): `t  leg  why  path  c0`
- t: the start of the answered line; leg: which talk leg it fell in.
- why: the reason (called, going_on, after_call, ...), or for a request that
  spoke with no verdict of its own (the Counts helper's ORPHAN rows,
  c7646011030): `orphan`, `continuation` (a later piece of an answer
  counted already), or `lamp_turn` (a turn whose kind the journal names: a
  timer, reminder, notice or the lamp's news). Ruled in c7646063347.
- path: the rule's path for a call (`line`, `line_high`, `segment`, `late`,
  `more_whole`, ...), or - for a follow-up.
- c0: 1 if the product's stand-in would have called the line (a hearing of
  0.9 or more in [start - 0.3 s, start + 2.5 s]; the PM's c7643221012),
  else 0; - for a follow-up.

FOREIGN.tsv (header, optional): `start  end`, another rig's played asks in
the room (#8309). Without it, answers it would place are `unplaced`.

Each answer is one of:
- room_call: a call whose line began in [ask start - 0.5, ask end + 2.5]
  of another rig's ask: a call heard, the room's sound, never a cost.
- product: a call the product would also have made (c0 = 1): shown, not
  deciding.
- new_path: a call c0 would not have made: the rule's own opening. Any one
  of these is a NO.
- unplaced: a would-be new_path when no FOREIGN table was given; the
  verdict is then given both ways.
- orphan: a reply no verdict let out and no kind names (GOAL-RUN 1's
  request 483): as a NO as new_path, and kept apart so builds compare.
- lamp_turn: shown, not deciding. A `continuation` is no answer of its own
  and is left out.
An orphan or a lamp turn opens a chain like a call: a follow-up after an
orphan is the orphan's cost (a NO), and one after the lamp's own turn is a
person answering the lamp, wanted (#9697 c7646332549), so it is shown as
`lamp_turn`, not deciding. Meant, not an accident (Reviewer 3's P3 on
#10370).
All times in one run must be one form, seconds or ISO stamps: a mix would
compare two clocks, and is refused.
A follow-up (going_on, after_call) takes the class of the call that opened
its chain (the last call in the same leg before it); with none, it is
new_path when the window was opened by nothing this table holds.
"""

import datetime
import sys

BEFORE_S = 0.5
AFTER_S = 2.5
FOLLOW = {"going_on", "after_call"}
CONTINUATION = "continuation"


def read_tsv(path):
    with open(path) as f:
        head = f.readline().rstrip("\n").split("\t")
        return [dict(zip(head, ln.rstrip("\n").split("\t"))) for ln in f if ln.strip()]


def secs(value):
    """A time as seconds: a number as given, an ISO 8601 stamp by its epoch."""
    try:
        return float(value)
    except ValueError:
        return datetime.datetime.fromisoformat(value).timestamp()


def one_form(values):
    """Whether every time is the same form: all numbers, or all stamps."""
    forms = set()
    for value in values:
        try:
            float(value)
            forms.add("seconds")
        except ValueError:
            forms.add("stamp")
    return len(forms) <= 1


def in_legs(t, spans):
    return any(a <= t < b for a, b in spans)


def classify(answers, foreign):
    """Each answer's class, in time order within its leg."""
    out = []
    opener = {}
    for row in sorted(answers, key=lambda r: (r["leg"], secs(r["t"]))):
        t = secs(row["t"])
        if row["why"] in FOLLOW:
            cls = opener.get(row["leg"], "new_path")
        elif row["why"] == "orphan":
            cls = "orphan"
        elif row["why"] == "lamp_turn":
            cls = "lamp_turn"
        elif foreign is not None and any(
            s - BEFORE_S <= t <= e + AFTER_S for s, e in foreign
        ):
            cls = "room_call"
        elif row["c0"] == "1":
            cls = "product"
        elif foreign is None:
            cls = "unplaced"
        else:
            cls = "new_path"
        if row["why"] not in FOLLOW:
            opener[row["leg"]] = cls
        out.append((row, cls))
    return out


def main(argv):
    if len(argv) not in (2, 3):
        sys.stderr.write(__doc__)
        return 2
    spans = {}
    for row in read_tsv(argv[0]):
        spans.setdefault(row["leg"], []).append((secs(row["start"]), secs(row["end"])))
    foreign = None
    if len(argv) == 3:
        foreign = [(secs(r["start"]), secs(r["end"])) for r in read_tsv(argv[2])]
    times = [v for r in read_tsv(argv[0]) for v in (r["start"], r["end"])]
    times += [r["t"] for r in read_tsv(argv[1])]
    if len(argv) == 3:
        times += [v for r in read_tsv(argv[2]) for v in (r["start"], r["end"])]
    if not one_form(times):
        sys.stderr.write("times mix seconds and ISO stamps: two clocks; refused\n")
        return 2
    answers = [
        r
        for r in read_tsv(argv[1])
        if r["why"] != CONTINUATION and r["leg"] in spans and in_legs(secs(r["t"]), spans[r["leg"]])
    ]
    classes = ("new_path", "orphan", "unplaced", "product", "room_call", "lamp_turn")
    counts = {leg: dict.fromkeys(classes, 0) for leg in spans}
    for row, cls in classify(answers, foreign):
        counts[row["leg"]][cls] += 1
        print(f"ANSWER\tleg={row['leg']}\tt={secs(row['t']):.2f}\twhy={row['why']}\tpath={row['path']}\tclass={cls}")
    for leg in sorted(spans):
        mins = sum(b - a for a, b in spans[leg]) / 60
        c = counts[leg]
        print(f"LEG\t{leg}\tvalid_min={mins:.2f}\t" + "\t".join(f"{k}={c[k]}" for k in classes))
    total = {k: sum(c[k] for c in counts.values()) for k in classes}
    print("ALL\t" + "\t".join(f"{k}={total[k]}" for k in classes))
    if total["new_path"] or total["orphan"]:
        print("VERDICT\tNO: an answer by a path the product lacks, or by none")
    elif total["unplaced"]:
        print(f"VERDICT\tYES if the {total['unplaced']} unplaced are another rig's calls; NO if not")
    else:
        print("VERDICT\tYES: no answer by a path the product lacks")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
