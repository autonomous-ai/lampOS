"""Stage table from the voice's own `answer_stages` offsets, for a c whose trace
has no `final_stt_words` / `chat_sent` / `first_answer_text` records.

Inputs: the merge's `c-endpoints.tsv` (each matched play's `local_endpoint`:
`ms_after_last_word`, `at_us`, `owner_turn`, `session`) and `c-kinds.tsv`.
Each matched endpoint is paired with the one `answer_stages` record of the
same session and turn whose `decided_at_us` is within 2 ms of the endpoint's
`at_us`. That record's offsets are from the same line end (coordinator.rs,
`"from":"line_end"`): `words_ms` (final words), `chat_first_ms` (chat's first
content) and `first_answer_audio_ms` (first answer audio packet). Each is placed
from the question's last word by adding `ms_after_last_word`. Numbers only.
"""

import argparse
import csv
import json
import math
import sys
from collections import defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from c_stage_table import COLUMNS, fields_of, number  # noqa: E402

OFFSETS = ("words_ms", "chat_first_ms", "first_answer_audio_ms")


def nearest(values, q):
    values = sorted(values)
    return values[math.ceil(q * len(values)) - 1] if values else None


def stats(values):
    return dict(n=len(values), p50_ms=nearest(values, .5), p90_ms=nearest(values, .9))


def stage_records(lines):
    found = defaultdict(list)
    rows = csv.DictReader((s for s in lines if s.strip() and not s.startswith("#")), delimiter="\t")
    if rows.fieldnames != COLUMNS:
        raise ValueError("unexpected K TSV header")
    for e in rows:
        if e["row"] != "K" or e["kind"] != "answer_stages":
            continue
        f = fields_of(e["fields"])
        if f.get("from", "line_end") != "line_end":
            continue
        turns = {number(f[k]) for k in ("turn", "owner.turn") if k in f}
        if len(turns) != 1 or None in turns or number(f.get("decided_at_us")) is None:
            continue
        found[e["session"][:8], turns.pop()].append(
            dict(decided=number(f["decided_at_us"]), **{k: number(f.get(k)) for k in OFFSETS}))
    return found


def table(endpoint_lines, kind_lines):
    found = stage_records(kind_lines)
    eps = [r for r in csv.DictReader((s for s in endpoint_lines if not s.startswith("#")), delimiter="\t")
           if r["flag"] == "match"]
    paired, unpaired = [], 0
    for r in eps:
        at, turn = number(r["at_us"]), number(r["owner_turn"])
        near = [s for s in found.get((r["session"][:8], turn), []) if at is not None and abs(s["decided"] - at) <= 2000]
        if len(near) != 1:
            unpaired += 1
            continue
        paired.append((float(r["ms_after_last_word"]), near[0]))
    out = dict(endpoints_matched=len(eps), paired=len(paired), unpaired=unpaired,
               end_wait_last_word_to_line_end=stats([w for w, _ in paired]))
    for k in OFFSETS:
        out[f"line_end_to_{k[:-3]}"] = stats([s[k] for _, s in paired if s[k] is not None])
        out[f"last_word_to_{k[:-3]}"] = stats([w + s[k] for w, s in paired if s[k] is not None])
    both = [(s["chat_first_ms"] - s["words_ms"]) for _, s in paired
            if s["chat_first_ms"] is not None and s["words_ms"] is not None]
    out["final_words_to_chat_first"] = stats(both)
    after = [(s["first_answer_audio_ms"] - s["chat_first_ms"]) for _, s in paired
             if s["first_answer_audio_ms"] is not None and s["chat_first_ms"] is not None]
    out["chat_first_to_first_answer_audio"] = stats(after)
    return out


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("endpoints", type=Path)
    p.add_argument("kinds", type=Path)
    a = p.parse_args()
    with a.endpoints.open() as e, a.kinds.open() as k:
        print(json.dumps(table(e, k), separators=(",", ":")))
