"""Print a voice invocation's stage records, numbers only (#9658).

Runs on the lamp, read-only, like the Friday kit's endpoint_tiers.py. Reads
/var/lib/lampOS/voice/sessions/INVOCATION/metadata/events-*.jsonl and prints one
JSON line per record of two kinds, with only these fields, each kept only if it
is a number:

  answer_stages: turn, at_us, decided_at_us, words_ms, cue_ms, chat_first_ms,
                 first_answer_audio_ms, and provider_clocks' http_posts,
                 stt_final_ready_us, post_poll_us, success_headers_us,
                 first_text_delta_us
  local_endpoint: at_us, includes_silence_wait_ms, silence_ms, speech_ms,
                  probability

The first line is the lamp's wall-minus-monotonic offset in µs. No words,
ids or other kinds leave. Usage:
    python3 -I stage_records.py INVOCATION [INVOCATION ...]
(the id from `systemctl show -p InvocationID --value lamp-voice`).
"""

import json
import re
import sys
import time
from pathlib import Path

ROOT = Path("/var/lib/lampOS/voice/sessions")
KEEP = {
    "answer_stages": ("turn", "at_us", "decided_at_us", "words_ms", "cue_ms", "chat_first_ms",
                      "first_answer_audio_ms"),
    "local_endpoint": ("at_us", "includes_silence_wait_ms", "silence_ms", "speech_ms", "probability"),
}
CLOCKS = ("http_posts", "stt_final_ready_us", "post_poll_us", "success_headers_us", "first_text_delta_us")


def number(value):
    return type(value) in (int, float) and value == value


def reduce(record):
    kind = record.get("kind")
    out = {"kind": kind}
    for field in KEEP[kind]:
        if number(record.get(field)):
            out[field] = record[field]
    clocks = record.get("provider_clocks")
    if kind == "answer_stages" and isinstance(clocks, dict):
        out["provider_clocks"] = {k: clocks[k] for k in CLOCKS if number(clocks.get(k))}
    return out


def walk(record, out):
    if isinstance(record, dict):
        if record.get("kind") in KEEP:
            out.append(reduce(record))
        for item in record.values():
            walk(item, out)
    elif isinstance(record, list):
        for item in record:
            walk(item, out)


def read(folder):
    out = []
    for path in sorted((folder / "metadata").glob("events-*.jsonl")):
        with path.open("rb") as stream:
            for line in stream:
                try:
                    walk(json.loads(line), out)
                except ValueError:
                    continue
    return out


if __name__ == "__main__":
    # The lamp's wall clock less its monotonic clock, so at_us can be placed
    # on the lamp's wall clock (as the c reads did).
    print(json.dumps({"wall_minus_monotonic_us": round((time.time() - time.monotonic()) * 1e6)}))
    for invocation in sys.argv[1:]:
        if not re.fullmatch("[a-f0-9]{32}", invocation):
            raise SystemExit("expected an invocation id")
        for row in read(ROOT / invocation):
            print(json.dumps(dict(row, invocation=invocation[:8])))
