"""The reader's endpoints TSV from the frozen player's plays and the clips'
last voiced frames, numbers only.

    python3.12 -I endpoints.py plays-fg144.tsv last-voiced.tsv > fu-endpoints.tsv

plays-fg144.tsv (the player's): n, id, start_ns, end_ns, lamp_minus_mac_ns, ...
on the Mac's clock, with the player's own clock offset for each play.
last-voiced.tsv (last_voiced.py's): id, sha256, ms, last_word_ms.

Each play's start and end go to the lamp's clock with its own offset. A play
whose clip has no last voiced frame keeps `-`, and is not timed. `flag` is
`match`, or `length_differs` when the play's length is more than 100 ms off
the clip's (that play is still listed; its tail counts from the play's end).
"""

import csv
import sys


def main(plays, voiced, out):
    clips = {r["id"]: r for r in csv.DictReader(voiced, delimiter="\t")}
    out.write("n\tid\tlast_word_ms\tplay_start_lamp\tplay_end_lamp\tflag\n")
    for r in csv.DictReader(plays, delimiter="\t"):
        clip = clips.get(r["id"])
        if clip is None:
            raise ValueError(f"play {r['n']}: clip {r['id']} has no last-voiced row")
        offset = int(r["lamp_minus_mac_ns"])
        start, end = int(r["start_ns"]) + offset, int(r["end_ns"]) + offset
        if end <= start:
            raise ValueError(f"play {r['n']} ends before it starts")
        flag = "match" if abs((end - start) / 1e6 - int(clip["ms"])) <= 100 else "length_differs"
        out.write(f"{int(r['n'])}\t{r['id']}\t{clip['last_word_ms']}\t"
                  f"{start // 1_000_000_000}.{start % 1_000_000_000:09d}\t"
                  f"{end // 1_000_000_000}.{end % 1_000_000_000:09d}\t{flag}\n")


if __name__ == "__main__":
    with open(sys.argv[1]) as p, open(sys.argv[2]) as v:
        main(p, v, sys.stdout)
