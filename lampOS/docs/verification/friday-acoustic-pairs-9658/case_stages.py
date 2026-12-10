"""Print one voice invocation's answer stages since a time, numbers only.

Reads the session records under /var/lib/lampOS/voice/sessions/INVOCATION/metadata/
(the voice's `events-N.jsonl`), like endpoint_tiers.py, and returns each
`answer_stages` record from SINCE on with only these numbers: turn,
decided_at_us, cue_ms, first_answer_audio_ms (offsets from the line end). The
first-answer measure uses them to skip a wait sound ("cue") and time the
answer's own first sound, without `voice/exchange` (the first builder, 10 Dec
13:34). No words, kinds or other fields leave.

    python3 -I case_stages.py INVOCATION SINCE      (SINCE: unix seconds)
"""

import json
import re
import sys
import time
from pathlib import Path

ROOT = Path("/var/lib/lampOS/voice/sessions")
FIELDS = ("turn", "decided_at_us", "cue_ms", "first_answer_audio_ms")


def stages(record, out, since_us):
    if isinstance(record, dict):
        if record.get("kind") == "answer_stages":
            at = record.get("at_us")
            if type(at) is int and at >= since_us:
                out.append({k: record.get(k) if type(record.get(k)) is int else None for k in FIELDS})
        for item in record.values():
            stages(item, out, since_us)
    elif isinstance(record, list):
        for item in record:
            stages(item, out, since_us)


def read(folder, since_us):
    out = []
    for path in sorted((folder / "metadata").glob("events-*.jsonl")):
        with path.open("rb") as stream:
            for line in stream:
                try:
                    stages(json.loads(line), out, since_us)
                except ValueError:
                    continue
    return out


if __name__ == "__main__":
    invocation, since = sys.argv[1], sys.argv[2]
    if not re.fullmatch("[a-f0-9]{32}", invocation) or not since.isdigit():
        raise SystemExit("expected an invocation id and unix seconds")
    # The lamp's monotonic µs at that wall time: its wall clock less its monotonic one.
    since_us = round((int(since) - (time.time() - time.monotonic())) * 1e6)
    print(json.dumps({"stages": read(ROOT / invocation, since_us)}))
