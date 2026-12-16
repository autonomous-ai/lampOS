"""Project one voice invocation's native one-hop journal labels without exporting content."""
import argparse
from collections import Counter
import json
import re
import sys


ID = re.compile("[0-9a-f]{32}")
N = r"([0-9]{1,20})"
PREFIX = re.compile(r"lamp-voice second: request " + N + r" one hop(?=[ :])")
CLAIM = ": the line's socket answers it, its chat and speech at the relay"
NO_SOCKET = ": no line's socket for it; it is answered as before"
# relay_piece logs these fixed reasons when its first audio cannot be used.
SPEECH_FALLBACK = {
    f" piece: said as before ({why})"
    for why in ("no audio in time", "the relay could not make it", "the socket ended", "no audio")
}
HEAD = re.compile(r" chat round " + N + ": " + N + " bytes, " + N + " messages, " + N
                  + " tools; its answer began in " + N + " ms, HTTP " + r"([0-9]{3})")
PIECE = re.compile(" piece " + N + ": the relay's speech, its first audio " + N
                   + " ms after it was asked, " + N + " ms after the words")
END = re.compile(": " + N + r" chat round\(s\) on the socket; " + N
                 + r" piece\(s\) in the relay's speech, " + N + " as before")


def mark(suffix):
    if suffix == CLAIM:
        return ("claim",)
    if suffix == NO_SOCKET:
        return ("no_socket",)
    if suffix in SPEECH_FALLBACK:
        return ("speech_fallback",)
    if m := HEAD.fullmatch(suffix):
        return ("head", int(m[1]), int(m[6]))
    if m := PIECE.fullmatch(suffix):
        return ("piece", int(m[1]))
    if m := END.fullmatch(suffix):
        return ("end", *map(int, m.groups()))
    # Fallback diagnostics may contain provider text. Keep no suffix bytes.
    return ("other",)


def summarize(marks):
    kinds = [m[0] for m in marks]
    counts = Counter(kinds)
    if kinds == ["no_socket"]:
        return {"basis": "no_line_socket", "marks": len(marks)}
    result = {"basis": "unresolved", "marks": len(marks)}
    if (kinds[0] != "claim" or kinds[-1] != "end" or counts["claim"] != 1
            or counts["end"] != 1 or counts["no_socket"]):
        return result
    _, rounds, relay_pieces, ordinary_pieces = marks[-1]
    result.update(rounds=rounds, relay_pieces=relay_pieces, ordinary_pieces=ordinary_pieces)
    heads = [(m[1], m[2]) for m in marks if m[0] == "head"]
    pieces = [m[1] for m in marks if m[0] == "piece"]
    # Ordinary pieces such as cues can increment the tally without a fallback mark.
    if (counts["other"] or counts["speech_fallback"] > ordinary_pieces
            or len(pieces) != relay_pieces or len(heads) != rounds
            or any(i != n or not 200 <= status < 300 for n, (i, status) in enumerate(heads, 1))
            or any(i != n for n, i in enumerate(pieces, 1))):
        return result
    if rounds and relay_pieces and not ordinary_pieces and kinds[1] == "head":
        result["basis"] = "all_relay"
    elif ordinary_pieces and not relay_pieces:
        result["basis"] = "ordinary_speech"
    elif ordinary_pieces and relay_pieces:
        result["basis"] = "mixed_speech"
    return result


def object_fields(pairs):
    fields = {}
    for name, value in pairs:
        if name in fields:
            raise ValueError("duplicate journal field")
        fields[name] = value
    return fields


def project(lines, boot, invocation):
    if not all(ID.fullmatch(s) for s in (boot, invocation)):
        raise ValueError("invalid boot or invocation")
    requests = {}
    for line in lines:
        r = json.loads(line, object_pairs_hook=object_fields)
        if (r.get("_BOOT_ID") != boot or r.get("_SYSTEMD_INVOCATION_ID") != invocation
                or r.get("_SYSTEMD_UNIT") != "lamp-voice.service"):
            continue
        message = r.get("MESSAGE")
        if not isinstance(message, str) or not (m := PREFIX.match(message)):
            continue
        pid, ts = r.get("_PID"), r.get("__MONOTONIC_TIMESTAMP")
        if not all(isinstance(v, str) and re.fullmatch(r"[0-9]{1,20}", v) for v in (pid, ts)):
            raise ValueError("missing native process or time")
        if int(pid) <= 1:
            raise ValueError("invalid native process")
        key = (int(pid), int(m[1]))
        requests.setdefault(key, []).append((int(ts), mark(message[m.end():])))
    rows = []
    for (pid, request), events in sorted(requests.items()):
        times = [t for t, _ in events]
        result = summarize([m for _, m in events])
        if any(b <= a for a, b in zip(times, times[1:])):
            result["basis"] = "unresolved"
        rows.append({"pid": pid, "request": request, "first_us": min(times),
                     "last_us": max(times), **result})
    return {"boot": boot, "invocation": invocation, "rows": rows}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("boot")
    parser.add_argument("invocation")
    a = parser.parse_args()
    try:
        print(json.dumps(project(sys.stdin, a.boot, a.invocation), allow_nan=False))
    except (KeyError, ValueError, TypeError, AttributeError):
        sys.exit("incomplete journal input")
