"""Print one voice invocation's end-of-turn quiet waits, numbers only.

Reads the session records under /var/lib/lampOS/voice/sessions/INVOCATION/metadata/
(the voice's `events-N.jsonl`) and
returns each `local_endpoint` record's `includes_silence_wait_ms`: about 400
after a complete verdict, 1,200 for an uncertain one, about 2,000 when held
for incomplete or unfinished words. No words, kinds or other fields leave.
"""

import json
import re
import sys
from pathlib import Path

ROOT = Path("/var/lib/lampOS/voice/sessions")


def waits(record, out):
    if isinstance(record, dict):
        value = record.get("includes_silence_wait_ms")
        if record.get("kind") == "local_endpoint" and type(value) is int and value >= 0:
            out.append(value)
        for item in record.values():
            waits(item, out)
    elif isinstance(record, list):
        for item in record:
            waits(item, out)


def read(folder):
    out = []
    for path in sorted((folder / "metadata").glob("events-*.jsonl")):
        with path.open("rb") as stream:
            for line in stream:
                try:
                    waits(json.loads(line), out)
                except ValueError:
                    continue
    return out


if __name__ == "__main__":
    invocation = sys.argv[1]
    if not re.fullmatch("[a-f0-9]{32}", invocation):
        raise SystemExit("expected an invocation id")
    print(json.dumps({"quiet_ms": read(ROOT / invocation)}))
