"""The first-piece PR's rule (#9658, the first builder's 09:07): open the
`LAMP_SECOND_FIRST_AT_MARK` PR only if chat's first content -> first piece
sent is >= 100 ms at p50 on the lamp. Numbers only.

Input: stage-window-v2's output, one JSON line each: a counts line, then
{"a": answer_stages: turn, words_ms, chat_first_ms, ...}, {"b": the request's
first speech piece: request, connection, first_audio_byte_ms,
sent_after_words_ms}, {"c": ...}. For each request with one `a` and one `b`:
first content -> first piece sent = words_ms + sent_after_words_ms -
chat_first_ms (both answer_stages offsets are from the line end; the piece is
sent that long after the final words). A request number seen more than once
(a restart in the window) is not joined, and is counted. p50 and p90 at the
nearest rank, the lower middle for an even count.

    python3.12 -I first_piece_rule.py stages-window-v2.jsonl
"""

import json
import math
import sys
from collections import Counter

RULE_MS = 100


def nearest(values, q):
    values = sorted(values)
    return values[math.ceil(q * len(values)) - 1] if values else None


def decide(lines):
    a, b = {}, {}
    seen_a, seen_b = Counter(), Counter()
    for line in lines:
        if not line.strip():
            continue
        r = json.loads(line)
        if "a" in r and r["a"].get("turn") is not None:
            seen_a[r["a"]["turn"]] += 1
            a[r["a"]["turn"]] = r["a"]
        elif "b" in r and r["b"].get("request") is not None:
            seen_b[r["b"]["request"]] += 1
            b[r["b"]["request"]] = r["b"]
    repeated = {k for k, n in seen_a.items() if n > 1} | {k for k, n in seen_b.items() if n > 1}
    values, why = [], Counter()
    for req, x in a.items():
        piece = b.get(req)
        if req in repeated:
            why["repeated_request"] += 1
        elif piece is None:
            why["no_speech_piece"] += 1
        elif None in (x.get("words_ms"), x.get("chat_first_ms"), piece.get("sent_after_words_ms")):
            why["a_time_missing"] += 1
        else:
            values.append(x["words_ms"] + piece["sent_after_words_ms"] - x["chat_first_ms"])
    p50 = nearest(values, 0.5)
    verdict = ("open the PR" if p50 is not None and p50 >= RULE_MS else
               "no PR" if p50 is not None else "nothing to judge")
    return dict(rule=f"first content -> first piece sent >= {RULE_MS} ms at p50", verdict=verdict,
                joined=len(values), p50_ms=p50, p90_ms=nearest(values, 0.9), not_joined=dict(why))


if __name__ == "__main__":
    with open(sys.argv[1]) as f:
        print(json.dumps(decide(f), indent=1))
