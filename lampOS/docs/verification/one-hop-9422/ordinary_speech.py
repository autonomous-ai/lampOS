"""Project native ElevenLabs first-byte and terminal records for one voice invocation."""
import argparse
import json
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from route_marks import ID, N, object_fields

PREFIX = re.compile(r"lamp-voice second: request " + N + r" ElevenLabs(?=[: ])")
PIECE = re.compile(
    r" piece " + N + ": " + N + " chars, sent " + N + " ms after the words were heard on "
    + r"(a new connection|a reused connection|the speech socket opened [0-9]{1,20} ms before)"
    + "; its first audio byte " + N + " ms after it went"
)
END = re.compile(
    ": " + N + " of " + N + " pieces began, " + N + " on a reused connection, "
    + N + " chars; the first piece's first audio byte " + N + " ms after it went, the slowest " + N + " ms"
)


def summarize(events):
    times = [stamp for stamp, _ in events]
    result = {"basis": "unresolved", "first_us": min(times), "last_us": max(times), "marks": len(events)}
    if len(events) < 2 or any(x >= y for x, y in zip(times, times[1:])):
        return result
    end = END.fullmatch(events[-1][1])
    if not end:
        return result
    begun, asked, reused, chars, first_ms, slowest = map(int, end.groups())
    if begun != asked or begun != len(events) - 1:
        return result
    pieces = {}
    for stamp, suffix in events[:-1]:
        match = PIECE.fullmatch(suffix)
        if not match:
            return result
        idx, size, sent, connection, elapsed = match.groups()
        idx = int(idx)
        if not 1 <= idx <= asked or idx in pieces or not int(size):
            return result
        pieces[idx] = stamp, int(size), int(sent), connection, int(elapsed)
    if (sum(p[1] for p in pieces.values()) != chars
            or sum(p[3] != "a new connection" for p in pieces.values()) != reused
            or pieces[1][4] != first_ms or max(p[4] for p in pieces.values()) != slowest):
        return result
    stamp, _, sent, connection, _ = pieces[1]
    return {**result, "basis": "speech_socket" if connection.startswith("the speech socket") else "http",
            "ordinary_pieces": asked, "piece1_journal_us": stamp, "words_to_piece1_send_ms": sent,
            "piece1_send_to_byte_ms": first_ms}


def project(lines, boot, invocation):
    if not all(ID.fullmatch(value) and int(value, 16) for value in (boot, invocation)):
        raise ValueError("invalid boot or invocation")
    groups = {}
    for line in lines:
        record = json.loads(line, object_pairs_hook=object_fields)
        if (record.get("_BOOT_ID"), record.get("_SYSTEMD_INVOCATION_ID"), record.get("_SYSTEMD_UNIT")) != (
            boot, invocation, "lamp-voice.service"
        ):
            continue
        message = record.get("MESSAGE")
        if not isinstance(message, str) or not (match := PREFIX.match(message)):
            continue
        pid, stamp = record.get("_PID"), record.get("__MONOTONIC_TIMESTAMP")
        if not all(isinstance(v, str) and re.fullmatch(r"[0-9]{1,20}", v) for v in (pid, stamp)):
            raise ValueError("missing process or clock")
        if int(pid) <= 1:
            raise ValueError("invalid worker PID")
        suffix = message[match.end():]
        # Keep unrecognized diagnostics opaque. Do not carry the message outside this read.
        safe = suffix if PIECE.fullmatch(suffix) or END.fullmatch(suffix) else ""
        groups.setdefault((int(pid), int(match[1])), []).append((int(stamp), safe))
    return {"boot": boot, "invocation": invocation, "rows": [
        {"pid": pid, "request": request, **summarize(events)}
        for (pid, request), events in sorted(groups.items())
    ]}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("boot")
    parser.add_argument("invocation")
    args = parser.parse_args()
    try:
        print(json.dumps(project(sys.stdin, args.boot, args.invocation), allow_nan=False))
    except (KeyError, ValueError, TypeError, AttributeError):
        sys.exit("incomplete ordinary speech journal")
