"""Last voiced frame -> first answer audio packet, from the voice's own trace,
when no bus topics were recorded (#9422's trial). Numbers only.

Inputs: the player's plays TSV(s) (n, id, start_ns, end_ns, lamp_minus_mac_ns),
last_voiced.py's table, and stage_records.py's output (its first line is the
lamp's wall-minus-monotonic offset). Each `answer_stages` record's decision
(decided_at_us) is placed on the lamp's wall clock and given to the play whose
end it follows, before the next play starts. One decision in a play's window
is timed; none or more than one is not (`no_decision`, `several_decisions`).
The value is the decision plus first_answer_audio_ms (both from the line end)
less the clip's last voiced frame: a few tens of ms short of the first reply
sound, which needs the bus. The output says so.

    python3.12 -I trace_reply_time.py last-voiced.tsv stages.jsonl plays-b2.tsv [plays-b3.tsv ...]
"""

import csv
import json
import sys
from collections import Counter

sys.path.insert(0, __import__("pathlib").Path(__file__).resolve().parent.parent.joinpath(
    "friday-acoustic-pairs-9658").as_posix())
from event_questions import stats  # noqa: E402


def read(voiced, stage_lines, plays_files):
    last = {r["id"]: r["last_word_ms"] for r in csv.DictReader(voiced, delimiter="\t")}
    offset, decisions = None, []
    for line in stage_lines:
        r = json.loads(line)
        if "a" in r and isinstance(r["a"], dict):  # the first builder's read: {"a": answer_stages}
            r = dict(r["a"], kind="answer_stages")
        if "wall_minus_monotonic_us" in r:
            offset = r["wall_minus_monotonic_us"]
        elif r.get("kind") == "answer_stages" and r.get("decided_at_us") is not None:
            decisions.append(r)
    if offset is None:
        raise ValueError("stage records lack the clock offset line")
    plays = []
    for f in plays_files:
        for r in csv.DictReader(f, delimiter="\t"):
            o = int(r["lamp_minus_mac_ns"])
            plays.append(dict(n=r["n"], id=r["id"], start=(int(r["start_ns"]) + o) // 1000,
                              end=(int(r["end_ns"]) + o) // 1000))
    plays.sort(key=lambda p: p["start"])
    rows = []
    for i, p in enumerate(plays):
        stop = plays[i + 1]["start"] if i + 1 < len(plays) else None
        inside = [d for d in decisions
                  if p["end"] <= d["decided_at_us"] + offset and (stop is None or d["decided_at_us"] + offset < stop)]
        row = dict(n=p["n"], id=p["id"])
        if len(inside) != 1:
            row["basis"] = "no_decision" if not inside else "several_decisions"
        elif inside[0].get("first_answer_audio_ms") is None:
            row["basis"] = "no_answer_audio"
        elif last.get(p["id"]) in (None, "-"):
            row["basis"] = "no_last_voiced"
        else:
            d = inside[0]
            last_voiced = p["start"] + int(last[p["id"]]) * 1000
            row["basis"] = "timed"
            row["last_voiced_to_first_answer_audio_ms"] = round(
                (d["decided_at_us"] + offset - last_voiced) / 1000 + d["first_answer_audio_ms"], 3)
        rows.append(row)
    values = [r["last_voiced_to_first_answer_audio_ms"] for r in rows if "last_voiced_to_first_answer_audio_ms" in r]
    return dict(measure="last voiced frame -> first answer audio packet (trace, not the speaker event)",
                plays=len(rows), bases=dict(Counter(r["basis"] for r in rows)),
                last_voiced_to_first_answer_audio=stats(values), at_least_30=len(values) >= 30, rows=rows)


if __name__ == "__main__":
    with open(sys.argv[1]) as v, open(sys.argv[2]) as s:
        files = [open(f) for f in sys.argv[3:]]
        out = read(v, [l for l in s if l.strip()], files)
    json.dump(out, sys.stdout, indent=1)
    sys.stdout.write("\n")
