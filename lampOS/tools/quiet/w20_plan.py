#!/usr/bin/env python3
"""The W20 leg's fixed trial order (#9697 goal 2; registered in
c7640709843, clips in c7643660134), so the card plays exactly what
w20_count.py counts.

    python3 -I w20_plan.py > PLAN.tsv

2 kinds x 3 gaps x 6 voices = 36 trials, shuffled once with seed 1212:
- every trial plays the call clip of its voice V (`call_V<v>.wav`);
- kind S then plays that voice's own room talk (`S_V<v>.wav`, one per
  voice, reused across the gaps);
- kind O plays a meeting cut of other voices (`O_<k>.wav`, 18 cuts, each
  used once).
Columns: trial  kind  gap  voice  call_clip  room_clip. The card fills in
the times w20_count.py reads (call_start, said_end, room_start, room_end).
A trial whose call gets no answer is played again once at the end, with
the same row.

    python3 -I w20_plan.py --f > F-PLAN.tsv

The F set for #9012's bar 2 (c7648425907): 6 voices x 4 gaps x 2
follow-ups = 48 trials, shuffled once with seed 1213. Each plays the call
clip of its voice, then, after the gap, that voice's own follow-up to the
lamp (`F_V<v>_<k>.wav`, k = 1 or 2). The same columns, kind F.
"""

import random
import sys

SEED = 1212
KINDS = ("O", "S")
GAPS = (2, 6, 12)
VOICES = range(1, 7)


def plan():
    rows = []
    cut = 0
    for kind in KINDS:
        for gap in GAPS:
            for v in VOICES:
                if kind == "S":
                    room = f"S_V{v}.wav"
                else:
                    cut += 1
                    room = f"O_{cut}.wav"
                rows.append((kind, gap, v, f"call_V{v}.wav", room))
    random.Random(SEED).shuffle(rows)
    return [(i + 1, *row) for i, row in enumerate(rows)]


F_SEED = 1213
F_GAPS = (2, 6, 12, 18)


def f_plan():
    rows = [
        ("F", gap, v, f"call_V{v}.wav", f"F_V{v}_{k}.wav")
        for gap in F_GAPS
        for v in VOICES
        for k in (1, 2)
    ]
    random.Random(F_SEED).shuffle(rows)
    return [(i + 1, *row) for i, row in enumerate(rows)]


def main(argv=()):
    out = sys.stdout
    out.write("trial\tkind\tgap\tvoice\tcall_clip\troom_clip\n")
    for row in f_plan() if "--f" in argv else plan():
        out.write("\t".join(str(x) for x in row) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
