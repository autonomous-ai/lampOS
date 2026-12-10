"""Time to start replying on one continuous lamp run (#9658), numbers only.

From the end of each played question (its play start plus the clip's last
voiced frame, on the lamp's clock) to the lamp's first answer playout. That is
the c baseline's 3.23 s measure and Friday's.

Inputs: a pulled folder with `bus/` (voice_turn, voice_timing, voice_playout,
voice_exchange, voice_said in the recorder's envelope) and the merge's
`*-endpoints.tsv` for it (`n`, `id`, `last_word_ms`, `play_start_lamp`,
`play_end_lamp`). The Friday kit's reviewed readers run unchanged:
`whole_answer.native_groups` reads the recording once for every play, and
`event_questions.measure` gives each play its basis and answer start. A play's
records end at the next play's start. A clip may be played more than once;
each play is its own row. Without `bus/voice_exchange.jsonl`, each play is
timed to the answered request's first positive playout instead, a cue
included, and the output says so.

    python3.12 -I reply_time.py PULLED ENDPOINTS.tsv > reply-time.json
"""

import csv
import json
from decimal import Decimal
import sys
from collections import Counter
from pathlib import Path

KIT = Path(__file__).resolve().parent.parent / "friday-acoustic-pairs-9658"
sys.path.insert(0, str(KIT))
from event_playout import delta_ns, pick_output  # noqa: E402
from event_questions import TOPICS, measure, ms, stats  # noqa: E402
from whole_answer import native_groups  # noqa: E402


def plays_of(lines):
    rows = csv.DictReader((s for s in lines if not s.startswith("#")), delimiter="\t")
    plays = {}
    for r in rows:
        n = int(r["n"])
        start, end = (int(Decimal(r[k]) * 1_000_000_000) for k in ("play_start_lamp", "play_end_lamp"))
        last = None if r["last_word_ms"] in ("", "-") else int(r["last_word_ms"])
        if n in plays:
            if (plays[n]["mac_start"], plays[n]["mac_end"]) != (start, end):
                raise ValueError(f"play {n} listed with two windows")
            continue
        if end <= start:
            raise ValueError(f"play {n} ends before it starts")
        plays[n] = dict(n=n, clip=r["id"], mac_start=start, mac_end=end, offset=0,
                        start=start // 1000, end=end // 1000, whole=True, last_word_ms=last)
    return sorted(plays.values(), key=lambda p: (p["mac_start"], p["n"]))


def first_sound(play, group, totals):
    """Without voice/exchange: the answered request's first positive playout,
    through the reviewed `pick_output` with no cue reported. It is the lamp's
    first reply sound, a cue included if one was played."""
    verdicts = group["voice/turn"]
    answers = [(h, b) for h, b in verdicts if b["verdict"] == "answered"]
    if not answers:
        return dict(basis="no_answer")
    if len(verdicts) != 1:
        return dict(basis="multiple_verdicts")
    header, verdict = answers[0]
    joined = dict(request=verdict["request"], session=None, cue_status="reported_absent",
                  route_offsets_ms={})
    basis, _, answer = pick_output(group, joined, header, totals)
    row = dict(basis=basis, verdict_ms=ms(delta_ns(play, header, header["at_us"])),
               request=verdict["request"], verdict_at_us=header["at_us"])
    scheduled = [(h, b) for h, b in group["voice/timing"]
                 if b["request"] == verdict["request"] and b["event"] == "scheduled"]
    if scheduled:
        h, b = scheduled[0]
        row["scheduled_ms"] = ms(delta_ns(play, h, b["first_audio_us"]))
    if answer:
        h, body = answer
        row["answer_start_ms"] = ms(delta_ns(play, h, body["start_us"]))
    return row


def read(pulled, endpoints):
    if not (pulled / "bus").is_dir():
        raise ValueError("pulled folder lacks bus/")
    plays = plays_of(endpoints)
    exchange = (pulled / "bus" / "voice_exchange.jsonl").is_file()
    topics = (*TOPICS, "voice/exchange") if exchange else TOPICS
    groups, totals = native_groups(pulled, plays, topics)
    rows = []
    for p, g in zip(plays, groups):
        m = measure(p, g, totals, True) if exchange else first_sound(p, g, totals)
        row = dict(play=p["n"], clip=p["clip"], basis=m.get("basis"),
                   answer_start_ms=m.get("answer_start_ms"),
                   request=m.get("request"), verdict_at_us=m.get("verdict_at_us"))
        if p["last_word_ms"] is not None:
            tail = ms(p["mac_end"] - p["mac_start"] - p["last_word_ms"] * 1_000_000)
            for k, out in (("answer_start_ms", "last_voiced_to_answer_start_ms"),
                           ("verdict_ms", "last_voiced_to_verdict_ms"),
                           ("scheduled_ms", "last_voiced_to_scheduled_ms")):
                if m.get(k) is not None:
                    row[out] = round(m[k] + tail, 6)
        rows.append(row)
    timed_rows = [r for r in rows if r.get("last_voiced_to_answer_start_ms") is not None]
    s = stats([r["last_voiced_to_answer_start_ms"] for r in timed_rows])
    stages = {}
    for name, a, b in (("last voiced -> turn decision", None, "last_voiced_to_verdict_ms"),
                       ("turn decision -> first sample scheduled", "last_voiced_to_verdict_ms", "last_voiced_to_scheduled_ms"),
                       ("scheduled -> first reply sound", "last_voiced_to_scheduled_ms", "last_voiced_to_answer_start_ms")):
        vals = [r[b] - (r[a] if a else 0) for r in timed_rows if r.get(b) is not None and (a is None or r.get(a) is not None)]
        stages[name] = stats(vals)
    return dict(plays=len(rows), measure="first answer playout" if exchange else
                "first reply sound, a cue included (no voice/exchange)", bases=dict(Counter(r["basis"] for r in rows)),
                last_voiced_to_answer_start=s, at_least_30=s["timed"] >= 30, stages_on_timed=stages, rows=rows)


if __name__ == "__main__":
    pulled, endpoints = Path(sys.argv[1]), Path(sys.argv[2])
    with endpoints.open() as e:
        out = read(pulled, e)
    json.dump(out, sys.stdout, indent=1)
    sys.stdout.write("\n")
