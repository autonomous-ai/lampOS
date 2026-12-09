"""Stage table from a trace-only join alone (no bus rerun), for a night's c.

Input: the joiner's JSON for `--holder-tsv - ENDPOINTS.tsv KINDS.tsv`, and the
same KINDS.tsv for each reply's first output phrase (the reviewed
`output_phrase.py` rule). Each reply with a line end and an answer packet is
placed from the question's last voiced frame: the export's
`reference_to_endpoint_ms`, then each mark's monotonic distance from the line
end. Numbers only.
"""

import argparse
import json
import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from c_stage_table import kinds  # noqa: E402

ORDER = ("line_end", "final_words", "chat_sent", "first_content", "first_phrase", "answer_packet", "speaker_write")


def nearest(values, q):
    values = sorted(values)
    return values[math.ceil(q * len(values)) - 1] if values else None


def table(joined, phrase_times):
    rows, skipped = [], 0
    for r in joined["replies"]:
        m = r["marks_us"]
        end_us, end_ms = m.get("endpoint"), r.get("reference_to_endpoint_ms")
        if end_us is None or end_ms is None or m.get("answer_packet") is None or not r.get("session") or any(
            w == "ambiguous_identity" or w.startswith("conflicting_") for w in r.get("warnings", [])
        ):
            skipped += 1
            continue
        at = lambda us: None if us is None else round(end_ms + (us - end_us) / 1000, 1)
        key = r["session"][:8], r["request"]
        packet = m["answer_packet"]
        inside = [t for t in phrase_times.get(key, []) if end_us <= t <= packet]
        rows.append(dict(
            play=r["play"], request=r["request"],
            line_end=round(end_ms, 1), final_words=at(m.get("final_words")), chat_sent=at(m.get("chat_sent")),
            first_content=at(m.get("first_text")), first_phrase=at(min(inside)) if inside else None,
            answer_packet=at(packet), speaker_write=at(m.get("speaker_write")),
        ))
    marks = {k: dict(n=len(v), p50_ms=nearest(v, .5), p90_ms=nearest(v, .9))
             for k in ORDER for v in [[r[k] for r in rows if r[k] is not None]]}
    stages = {}
    for r in rows:
        prev, name = 0.0, "last_voiced"
        for k in ORDER:
            if r[k] is None:
                continue
            stages.setdefault(f"{name}->{k}", []).append(round(r[k] - prev, 1))
            prev, name = r[k], k
    return dict(replies=len(rows), skipped=skipped, marks_from_last_voiced=marks,
                stages={k: dict(n=len(v), p50_ms=nearest(v, .5), p90_ms=nearest(v, .9)) for k, v in stages.items()})


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("joined", type=Path)
    p.add_argument("kinds", type=Path)
    a = p.parse_args()
    with a.kinds.open() as source:
        phrase_times, _ = kinds(source)
    print(json.dumps(table(json.loads(a.joined.read_bytes()), phrase_times), separators=(",", ":")))
