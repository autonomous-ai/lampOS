"""Where the time goes in each timed reply of the follow-ups run (#9658),
numbers only.

Joins reply_time.py's rows (the bus: each play's turn decision, its request and
its first reply sound from the question's last voiced frame) to the voice's own
records the first builder read on the lamp (fu-stages.jsonl):
  a: answer_stages (turn, decided_at_us, words_ms, chat_first_ms,
     first_answer_audio_ms, provider_clocks), offsets from the line end;
  b: each request's first speech piece (connection, first_audio_byte_ms);
  c: local_endpoint (at_us, includes_silence_wait_ms when present).
A play's `a` is the record whose turn is the play's request and whose
decided_at_us is within 2 ms of the bus decision (the c join's rule).

    python3.12 -I stage_split.py fu-reply-time.json fu-stages.jsonl > fu-stages-split.json
"""

import json
import sys

sys.path.insert(0, __import__("pathlib").Path(__file__).resolve().parent.parent.joinpath(
    "friday-acoustic-pairs-9658").as_posix())
from event_questions import stats  # noqa: E402

STAGES = (
    ("last voiced -> line end (end-of-speech wait)", "wait"),
    ("line end -> final words", "words"),
    ("line end -> chat posted (lamp)", "posted"),
    ("chat posted -> first content (relay and model)", "model"),
    ("first content -> first answer audio packet", "speech"),
    ("first content -> first piece sent (lamp)", "piece"),
    ("first speech piece: first audio byte", "tts"),
    ("first answer audio packet -> first reply sound", "sound"),
)


def records(lines):
    a, b = [], {}
    for line in lines:
        r = json.loads(line)
        if "a" in r:
            a.append(r["a"])
        elif "b" in r:
            b.setdefault(r["b"]["request"], r["b"])  # the request's first piece
    return a, b


def split(reply, lines):
    a, b = records(lines)
    out = []
    for row in reply["rows"]:
        total = row.get("last_voiced_to_answer_start_ms")
        if total is None or row.get("verdict_at_us") is None:
            continue
        match = [x for x in a if x.get("turn") == row["request"]
                 and x.get("decided_at_us") is not None and abs(x["decided_at_us"] - row["verdict_at_us"]) <= 2000]
        got = dict(play=row["play"], total=total, joined=len(match) == 1)
        decision = row["last_voiced_to_verdict_ms"]
        if len(match) == 1:
            x = match[0]
            got["wait"] = decision
            got["words"] = x.get("words_ms")
            clocks = x.get("provider_clocks") or {}
            if clocks.get("post_poll_us") is not None:
                got["posted"] = round((clocks["post_poll_us"] - x["decided_at_us"]) / 1000, 3)
            if x.get("chat_first_ms") is not None:
                if "posted" in got:
                    got["model"] = x["chat_first_ms"] - got["posted"]
                if x.get("first_answer_audio_ms") is not None:
                    got["speech"] = x["first_answer_audio_ms"] - x["chat_first_ms"]
            if x.get("first_answer_audio_ms") is not None:
                got["sound"] = round(total - decision - x["first_answer_audio_ms"], 3)
            piece = b.get(row["request"])
            if piece:
                got["tts"] = piece["first_audio_byte_ms"]
                got["connection"] = piece["connection"]
                sent = piece.get("sent_after_words_ms")
                if sent is not None and x.get("words_ms") is not None and x.get("chat_first_ms") is not None:
                    # Both answer_stages offsets are from the line end; the
                    # piece was sent this long after the final words.
                    got["piece"] = x["words_ms"] + sent - x["chat_first_ms"]
        out.append(got)
    table = {name: stats([g[k] for g in out if g.get(k) is not None]) for name, k in STAGES}
    return dict(timed=len(out), joined=sum(g["joined"] for g in out), total=stats([g["total"] for g in out]),
                stages=table, connections={c: sum(1 for g in out if g.get("connection") == c)
                                           for c in ("reused", "new", "socket")}, rows=out)


if __name__ == "__main__":
    with open(sys.argv[1]) as f:
        reply = json.load(f)
    with open(sys.argv[2]) as f:
        lines = [l for l in f if l.strip() and not l.startswith('{"counts"')]
    json.dump(split(reply, lines), sys.stdout, indent=1)
    sys.stdout.write("\n")
