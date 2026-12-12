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


def main():
    out = sys.stdout
    out.write("trial\tkind\tgap\tvoice\tcall_clip\troom_clip\n")
    for row in plan():
        out.write("\t".join(str(x) for x in row) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
