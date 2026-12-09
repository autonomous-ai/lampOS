"""Stage table for retained s0's answered replies, from the joined timeline.

Every mark is placed on the question's clock: the holder's last voiced frame to
the end-of-turn decision (`reference_to_endpoint_ms`), plus each mark's distance
from that decision on the voice's monotonic clock. The line end that the
exchange's offsets count from is the answer packet less `first_answer_audio_ms`
(both describe the same first audio). First sound is the bus playout start from
`s0-event-playout.json`.
"""

import argparse
import json
import math
from pathlib import Path

ORDER = ("decision", "final_words", "verdict", "first_token", "first_phrase",
         "answer_packet", "speaker_write", "first_sound")


def nearest(values, q):
    values = sorted(values)
    return values[math.ceil(q * len(values)) - 1] if values else None


def table(joined, phrases, verdicts, events):
    phrase = {(r["play"], r["request"]): r for r in phrases["rows"]}
    verdict = {(r["play"], r["request"]): r for r in verdicts["rows"]}
    sound = {r["play"]: r for r in events["rows"]}
    rows = []
    for r in joined["replies"]:
        key = r["play"], r["request"]
        p = phrase.get(key)
        if not p or p["reason"] != "observed":
            continue
        m, o = r["marks_us"], r["route_offsets_ms"]
        end_us, end_ms = m["endpoint"], r["reference_to_endpoint_ms"]
        # Without a question reference the marks stay relative to the decision
        # (origin 0) and the row is left out of the from-last-voiced table.
        origin = 0.0 if end_ms is None else end_ms
        at = lambda us: None if us is None else round(origin + (us - end_us) / 1000, 1)
        line_end = (m["answer_packet"] - o["first_answer_audio_ms"] * 1000
                    if m["answer_packet"] is not None and o["first_answer_audio_ms"] is not None else None)
        after_line = lambda ms_: None if ms_ is None or line_end is None else at(line_end + ms_ * 1000)
        v = verdict.get(key)
        e = sound.get(r["play"])
        rows.append(dict(
            play=r["play"], request=r["request"], referenced=end_ms is not None,
            decision=round(origin, 1),
            final_words=after_line(o["words_ms"]),
            verdict=at(v["verdict_at_us"]) if v and v["reason"] == "observed" else None,
            first_token=after_line(o["chat_first_ms"]),
            first_phrase=at(p["first_output_phrase_us"]),
            answer_packet=at(m["answer_packet"]),
            speaker_write=at(m["speaker_write"]),
            first_sound=(round(e["reference_to_answer_start_ms"], 1)
                         if end_ms is not None and e and e.get("reference_to_answer_start_ms") is not None
                         else None),
        ))
    referenced = [r for r in rows if r["referenced"]]
    marks = {k: dict(n=len(v), p50_ms=nearest(v, .5), p90_ms=nearest(v, .9))
             for k in ORDER for v in [[r[k] for r in referenced if r[k] is not None]]}
    stages = {}
    for r in rows:
        prev, name = 0.0, "last_voiced"
        for k in ORDER:
            if not r["referenced"] and name == "last_voiced":
                prev, name = r["decision"], "decision"
                continue
            if r[k] is None:
                continue
            stages.setdefault(f"{name}->{k}", []).append(round(r[k] - prev, 1))
            prev, name = r[k], k
    return dict(segment="s0", replies=len(rows), referenced=len(referenced), marks_from_last_voiced=marks,
                stages={k: dict(n=len(v), p50_ms=nearest(v, .5), p90_ms=nearest(v, .9)) for k, v in stages.items()},
                rows=rows)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("joined", "phrases", "verdicts", "events"):
        p.add_argument(name, type=Path)
    a = p.parse_args()
    load = lambda path: json.loads(path.read_bytes())
    print(json.dumps(table(load(a.joined), load(a.phrases), load(a.verdicts), load(a.events)), separators=(",", ":")))
