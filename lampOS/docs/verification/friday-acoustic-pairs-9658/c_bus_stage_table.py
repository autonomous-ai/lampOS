"""Bus-only stage table for retained c, from an event_questions.py rerun.

Every mark is in ms from the played question's last voiced frame. Bus marks:
the answered verdict and the first positive playout, both on the play-end clock.
The exchange's offsets count from the line end. On s0 the verdict came within
2 ms of the final words (26 replies), so the line end is placed at the verdict
less `words_ms`. Marks only the session journal has (the decision itself, the
chat request sent and the first output phrase) are not on the bus.
"""

import argparse
import json
import math
from pathlib import Path

ORDER = ("line_end", "final_words", "first_token", "answer_packet", "first_sound")


def nearest(values, q):
    values = sorted(values)
    return values[math.ceil(q * len(values)) - 1] if values else None


def table(report):
    rows = []
    for r in report["rows"]:
        if not (r.get("whole") and r.get("answer_start_ms") is not None
                and r.get("last_voiced_to_answer_start_ms") is not None):
            continue
        tail = r["last_voiced_to_play_end_ms"]
        row = dict(play=r["play"], request=r["request"],
                   first_sound=round(r["answer_start_ms"] + tail, 1))
        if r.get("verdict_ms") is not None and r.get("words_ms") is not None:
            line_end = r["verdict_ms"] + tail - r["words_ms"]
            row.update(
                line_end=round(line_end, 1),
                final_words=round(line_end + r["words_ms"], 1),
                first_token=None if r.get("chat_first_ms") is None else round(line_end + r["chat_first_ms"], 1),
                answer_packet=round(line_end + r["first_answer_audio_ms"], 1),
            )
        rows.append(row)
    if len(rows) != 107:
        raise ValueError("expected 107 timed replies")
    marks = {k: dict(n=len(v), p50_ms=nearest(v, .5), p90_ms=nearest(v, .9))
             for k in ORDER for v in [[r[k] for r in rows if r.get(k) is not None]]}
    stages = {}
    for r in rows:
        prev, name = 0.0, "last_voiced"
        for k in ORDER:
            if r.get(k) is None:
                continue
            stages.setdefault(f"{name}->{k}", []).append(round(r[k] - prev, 1))
            prev, name = r[k], k
    return dict(segment="c", replies=len(rows), marks_from_last_voiced=marks,
                stages={k: dict(n=len(v), p50_ms=nearest(v, .5), p90_ms=nearest(v, .9)) for k, v in stages.items()})


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("rerun", type=Path, help="event_questions.py output with verdict_ms and the exchange offsets")
    a = p.parse_args()
    print(json.dumps(table(json.loads(a.rerun.read_bytes())), separators=(",", ":")))
