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

    python3.12 -I reply_time.py PULLED ENDPOINTS.tsv [STAGES.jsonl] > reply-time.json

With STAGES (the voice's answer_stages, numbers only: the first builder's stage
read's {"a": …} rows), a play without voice/exchange is timed to the answer's
own first sound, a wait sound skipped through pick_output as for c, and cued
plays stay in; the first reply sound with the cue counted is given beside it
(the goal's measure for #9422 and Friday, the first builder 10 Dec 14:35).
"""

import csv
import json
import tempfile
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


def stage_rows(lines):
    """answer_stages rows, numbers only: the first builder's stage read ({"a": …})
    or the voice's own records (kind answer_stages)."""
    out = []
    for line in lines:
        if not line.strip():
            continue
        r = json.loads(line)
        if isinstance(r.get("a"), dict):
            r = r["a"]
        elif r.get("kind") != "answer_stages":
            continue
        out.append(r)
    return out


def first_sound(play, group, totals, stages=None):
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
    if stages is None:
        return row
    # The goal's measure (the first builder, 10 Dec 14:35): the answer's own first
    # sound, a wait sound skipped, cued plays kept; the first reply sound, the cue
    # counted, beside it. The play's stage is its request's, decided within 2 ms of
    # the bus verdict, giving pick_output the cue and answer offsets as for c.
    row["first_sound_start_ms"] = row.pop("answer_start_ms", None)
    mine = [s for s in stages if s.get("turn") == verdict["request"]
            and s.get("decided_at_us") is not None and abs(s["decided_at_us"] - header["at_us"]) <= 2000]
    if len(mine) != 1 or mine[0].get("first_answer_audio_ms") is None:
        row["basis"] = "no_answer_stages"
        return row
    row["cued"] = mine[0].get("cue_ms") is not None
    joined = dict(request=verdict["request"], session=None,
                  cue_status="present" if row["cued"] else "reported_absent",
                  route_offsets_ms={"cue_ms": mine[0].get("cue_ms"),
                                    "first_answer_audio_ms": mine[0]["first_answer_audio_ms"]})
    row["basis"], _, answer = pick_output(group, joined, header, totals)
    if answer:
        h, body = answer
        row["answer_start_ms"] = ms(delta_ns(play, h, body["start_us"]))
    return row


EPOCH_GAP_US = 10_000_000


def by_restart(pulled, topics, into):
    """One folder per voice run under `into`, and each run's start (µs, lamp
    wall clock). A voice restarted between blocks numbers its requests from 1
    again, and the reviewed `native_groups` counts requests across a whole
    recording. A run begins where `voice/timing`'s publisher boot changes: it
    publishes from the voice's start (a 100 ms state heartbeat), while
    `voice/turn` and `voice/playout` first publish only at a first answer, so
    their own first records say nothing of a restart (Reviewer 1's HOLD,
    c7573952981). Every record of every topic goes to the run under way at its
    wall time."""
    lines = {}
    timing_starts = {}
    for topic in topics:
        name = topic.replace("/", "_") + ".jsonl"
        declaration, records = None, []
        with (pulled / "bus" / name).open("rb") as stream:
            for line in stream:
                record = json.loads(line)
                if "declaration" in record:
                    declaration = line
                    continue
                wall = record["header"]["at_unix_ms"] * 1000
                if topic == "voice/timing":
                    boot = record["header"]["boot"]
                    timing_starts[boot] = min(timing_starts.get(boot, wall), wall)
                records.append((wall, line))
        lines[topic] = (name, declaration, records)
    runs = sorted(timing_starts.values()) or [0]

    def run_at(wall):
        return max((i for i, began in enumerate(runs) if began <= wall), default=0)

    for topic, (name, declaration, records) in lines.items():
        out = {}
        for i in range(len(runs)):
            folder = into / str(i) / "bus"
            folder.mkdir(parents=True, exist_ok=True)
            out[i] = (folder / name).open("wb")
            if declaration is not None:
                out[i].write(declaration)
        for wall, line in records:
            out[run_at(wall)].write(line)
        for f in out.values():
            f.close()
    return runs


def read(pulled, endpoints, stages=None):
    """`stages`: answer_stages rows (`stage_rows`), or None. With them, a play without
    voice/exchange is timed to the answer's first sound, a wait sound skipped."""
    if not (pulled / "bus").is_dir():
        raise ValueError("pulled folder lacks bus/")
    plays = plays_of(endpoints)
    exchange = (pulled / "bus" / "voice_exchange.jsonl").is_file()
    topics = (*TOPICS, "voice/exchange") if exchange else TOPICS
    with tempfile.TemporaryDirectory() as tmp:
        runs = by_restart(pulled, topics, Path(tmp))
        paired = []
        # A play belongs to the latest run begun by its start (a restart's
        # first records may come a little after the play it precedes).
        run = {id(p): max((i for i, r in enumerate(runs) if r <= p["start"] + EPOCH_GAP_US), default=None)
               for p in plays}
        for i in range(len(runs)):
            mine = [p for p in plays if run[id(p)] == i]
            if not mine:
                continue
            groups, totals = native_groups(Path(tmp) / str(i), mine, topics)
            paired += [(p, g, totals) for p, g in zip(mine, groups)]
        taken = {id(p) for p, _, _ in paired}
        rows = []
        for p in plays:
            if id(p) not in taken:
                rows.append(dict(play=p["n"], clip=p["clip"], basis="no_run"))
        for p, g, totals in sorted(paired, key=lambda x: x[0]["mac_start"]):
            rows.append(row_of(p, g, totals, exchange, stages))
    rows.sort(key=lambda r: r["play"])
    return summary(rows, exchange, stages is not None)


def row_of(p, g, totals, exchange, stages=None):
    m = measure(p, g, totals, True) if exchange else first_sound(p, g, totals, stages)
    row = dict(play=p["n"], clip=p["clip"], basis=m.get("basis"),
               answer_start_ms=m.get("answer_start_ms"),
               request=m.get("request"), verdict_at_us=m.get("verdict_at_us"))
    if "cued" in m:
        row["cued"] = m["cued"]
    if p["last_word_ms"] is not None:
        tail = ms(p["mac_end"] - p["mac_start"] - p["last_word_ms"] * 1_000_000)
        for k, out in (("answer_start_ms", "last_voiced_to_answer_start_ms"),
                       ("verdict_ms", "last_voiced_to_verdict_ms"),
                       ("scheduled_ms", "last_voiced_to_scheduled_ms"),
                       ("first_sound_start_ms", "last_voiced_to_first_sound_ms")):
            if m.get(k) is not None:
                row[out] = round(m[k] + tail, 6)
    return row


def summary(rows, exchange=False, from_stages=False):
    timed_rows = [r for r in rows if r.get("last_voiced_to_answer_start_ms") is not None]
    s = stats([r["last_voiced_to_answer_start_ms"] for r in timed_rows])
    stages = {}
    for name, a, b in (("last voiced -> turn decision", None, "last_voiced_to_verdict_ms"),
                       ("turn decision -> first sample scheduled", "last_voiced_to_verdict_ms", "last_voiced_to_scheduled_ms"),
                       ("scheduled -> first reply sound", "last_voiced_to_scheduled_ms", "last_voiced_to_answer_start_ms")):
        vals = [r[b] - (r[a] if a else 0) for r in timed_rows if r.get(b) is not None and (a is None or r.get(a) is not None)]
        stages[name] = stats(vals)
    measure = ("first answer playout" if exchange else
               "the answer's first sound, a wait sound skipped (from answer_stages)" if from_stages else
               "first reply sound, a cue included (no voice/exchange)")
    out = dict(plays=len(rows), measure=measure, bases=dict(Counter(r["basis"] for r in rows)),
               last_voiced_to_answer_start=s, at_least_30=s["timed"] >= 30, stages_on_timed=stages)
    if from_stages:
        # Beside the goal's measure: the first reply sound with a wait sound counted.
        out["last_voiced_to_first_sound"] = stats([r["last_voiced_to_first_sound_ms"] for r in rows
                                                    if r.get("last_voiced_to_first_sound_ms") is not None])
        out["cued"] = sum(1 for r in rows if r.get("cued"))
    out["rows"] = rows
    return out


if __name__ == "__main__":
    pulled, endpoints = Path(sys.argv[1]), Path(sys.argv[2])
    stages = None
    if len(sys.argv) > 3:
        with open(sys.argv[3]) as f:
            stages = stage_rows(f)
    with endpoints.open() as e:
        out = read(pulled, e, stages)
    json.dump(out, sys.stdout, indent=1)
    sys.stdout.write("\n")
