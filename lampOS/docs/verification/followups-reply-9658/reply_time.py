"""Time to start replying on one continuous lamp run (#9658), numbers only.

From the end of each played question (its play start plus the clip's last
voiced frame, on the lamp's clock) to the lamp's first answer playout. That is
the c baseline's 3.23 s measure and Friday's.

Inputs: a pulled folder with `bus/` (voice_turn, voice_timing, voice_playout,
voice_exchange, voice_said in the recorder's envelope) and the merge's
`*-endpoints.tsv` for it (`n`, `id`, `last_word_ms`, `play_start_lamp`,
`play_end_lamp`). The Friday kit's reviewed readers run unchanged:
`whole_answer.native_groups` reads the recording once for every play, and
`event_questions.measure` gives each play its basis and answer start. A play's
records end at the next play's start. A clip may be played more than once;
each play is its own row.

    python3.12 -I reply_time.py PULLED ENDPOINTS.tsv > reply-time.json
"""

import csv
import json
import sys
from collections import Counter
from pathlib import Path

KIT = Path(__file__).resolve().parent.parent / "friday-acoustic-pairs-9658"
sys.path.insert(0, str(KIT))
from event_questions import TOPICS, measure, ms, stats  # noqa: E402
from whole_answer import native_groups  # noqa: E402


def plays_of(lines):
    rows = csv.DictReader((s for s in lines if not s.startswith("#")), delimiter="\t")
    plays = {}
    for r in rows:
        n = int(r["n"])
        start, end = round(float(r["play_start_lamp"]) * 1e9), round(float(r["play_end_lamp"]) * 1e9)
        last = None if r["last_word_ms"] in ("", "-") else int(r["last_word_ms"])
        if n in plays:
            if (plays[n]["mac_start"], plays[n]["mac_end"]) != (start, end):
                raise ValueError(f"play {n} listed with two windows")
            continue
        if end <= start:
            raise ValueError(f"play {n} ends before it starts")
        plays[n] = dict(n=n, clip=r["id"], mac_start=start, mac_end=end, offset=0,
                        start=start // 1000, end=end // 1000, whole=True, last_word_ms=last)
    return sorted(plays.values(), key=lambda p: (p["mac_start"], p["n"]))


def read(pulled, endpoints):
    if not (pulled / "bus").is_dir():
        raise ValueError("pulled folder lacks bus/")
    plays = plays_of(endpoints)
    groups, totals = native_groups(pulled, plays, (*TOPICS, "voice/exchange"))
    rows = []
    for p, g in zip(plays, groups):
        m = measure(p, g, totals, True)
        row = dict(play=p["n"], clip=p["clip"], basis=m.get("basis"),
                   answer_start_ms=m.get("answer_start_ms"))
        if m.get("answer_start_ms") is not None and p["last_word_ms"] is not None:
            tail = ms(p["mac_end"] - p["mac_start"] - p["last_word_ms"] * 1_000_000)
            row["last_voiced_to_answer_start_ms"] = round(m["answer_start_ms"] + tail, 6)
        rows.append(row)
    timed = [r["last_voiced_to_answer_start_ms"] for r in rows if r.get("last_voiced_to_answer_start_ms") is not None]
    s = stats(timed)
    return dict(plays=len(rows), bases=dict(Counter(r["basis"] for r in rows)),
                last_voiced_to_answer_start=s, at_least_30=s["timed"] >= 30, rows=rows)


if __name__ == "__main__":
    pulled, endpoints = Path(sys.argv[1]), Path(sys.argv[2])
    with endpoints.open() as e:
        out = read(pulled, e)
    json.dump(out, sys.stdout, indent=1)
    sys.stdout.write("\n")
