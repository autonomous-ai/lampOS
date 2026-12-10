"""Print one voice invocation's end-of-turn quiet waits, numbers only.

Reads the session records under /var/lib/lampOS/voice/sessions/INVOCATION/metadata/
(the voice's `events-N.jsonl`) and
returns each `local_endpoint` record's `includes_silence_wait_ms`: about 400
after a complete verdict, 1,200 for an uncertain one, about 2,000 when held
for incomplete or unfinished words. No words, kinds or other fields leave.

`endpoint_tiers.py INVOCATION [SINCE]`: with SINCE (unix seconds), only the
records from then on, by their `at_us` on this machine's monotonic clock (a
block's cases share one invocation, so each case reads from its own start).
"""

import json
import re
import sys
import time
from pathlib import Path

ROOT = Path("/var/lib/lampOS/voice/sessions")


def waits(record, out, since_us=None):
    if isinstance(record, dict):
        value = record.get("includes_silence_wait_ms")
        at = record.get("at_us")
        if (record.get("kind") == "local_endpoint" and type(value) is int and value >= 0
                and (since_us is None or (type(at) is int and at >= since_us))):
            out.append(value)
        for item in record.values():
            waits(item, out, since_us)
    elif isinstance(record, list):
        for item in record:
            waits(item, out, since_us)


def read(folder, since_us=None):
    out = []
    for path in sorted((folder / "metadata").glob("events-*.jsonl")):
        with path.open("rb") as stream:
            for line in stream:
                try:
                    waits(json.loads(line), out, since_us)
                except ValueError:
                    continue
    return out


if __name__ == "__main__":
    invocation = sys.argv[1]
    if not re.fullmatch("[a-f0-9]{32}", invocation):
        raise SystemExit("expected an invocation id")
    since_us = None
    if len(sys.argv) > 2:
        if not sys.argv[2].isdigit():
            raise SystemExit("expected unix seconds")
        # The lamp's monotonic µs at that wall time: its wall clock less its monotonic one.
        since_us = round((int(sys.argv[2]) - (time.time() - time.monotonic())) * 1e6)
    print(json.dumps({"quiet_ms": read(ROOT / invocation, since_us)}))
