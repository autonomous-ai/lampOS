"""Stage table for retained c's 107 timed replies, from the holder's trace v2.1.

Inputs:
- `c-event-questions.json`, pinned: the 107 timed whole questions and their
  bus first-sound times from the played question's last voiced frame;
- the joiner's trace-only JSON for c, from
  `node tools/experience-eval/join-timeline.mjs --json --holder-tsv - c-endpoints.tsv c-kinds.tsv`;
- `c-kinds.tsv`, for the coordinator's first output phrase;
- optionally, a rerun of `event_questions.py` that adds each answered verdict's
  `verdict_at_us` (bus header, voice monotonic clock). Its rows must equal the
  pinned archive's once that one field is removed.

Each timed reply is matched to exactly one joined reply with the same play and
request. Every trace mark is placed on the question's clock through the
joiner's own line end: `reference_to_endpoint_ms` (last voiced frame to line
end, from the holder's export) plus the mark's monotonic distance from that
line end. First sound stays the bus measurement of the archived 3.23 s median.
The first output phrase uses the reviewed `output_phrase.py` rule: the
earliest unfinished transcript keyed to that session and turn, between the line
end and the answer packet.
"""

import argparse
import csv
import hashlib
import json
import math
import re
from collections import Counter, defaultdict
from pathlib import Path

QUESTIONS_SHA = "514ad82ab54b7032d508d80a1d9a7b9072fe6d95cbbdc52b12291a4bddbcb3cb"
COLUMNS = ["row", "session", "slot", "at_us", "wall", "kind", "fields"]
# Marks in the order a reply passes them, each in ms from the last voiced frame.
MARKS = ("line_end", "final_words", "decision", "chat_sent", "first_content",
         "first_phrase", "answer_packet", "first_sound")
LABELS = {
    "line_end": "end-of-speech wait (last voiced frame to line end)",
    "final_words": "final transcript",
    "decision": "answered verdict (bus)",
    "chat_sent": "chat request sent",
    "first_content": "chat's first content",
    "first_phrase": "first output phrase",
    "answer_packet": "first answer audio packet",
    "first_sound": "first sound (speaker playout)",
}


def nearest(values, q):
    values = sorted(values)
    return values[math.ceil(q * len(values)) - 1] if values else None


def fields_of(text):
    out = {}
    for pair in text.split():
        key, sep, value = pair.partition("=")
        if not sep:
            continue
        if key in out:
            raise ValueError("duplicate TSV field")
        out[key] = value
    return out


def number(raw):
    return int(raw) if raw is not None and re.fullmatch(r"[0-9]+", raw) else None


def kinds(lines):
    """Keyed first-phrase times and decision times by (session prefix, turn)."""
    phrases, decided = defaultdict(list), defaultdict(set)
    rows = csv.DictReader((s for s in lines if s.strip() and not s.startswith("#")), delimiter="\t")
    if rows.fieldnames != COLUMNS:
        raise ValueError("unexpected K TSV header")
    for event in rows:
        if event["row"] != "K" or not re.fullmatch(r"[a-zA-Z0-9_-]{8}", event["session"]):
            continue
        f = fields_of(event["fields"])
        ids = {number(f[k]) for k in ("turn", "owner.turn", "request") if k in f}
        if len(ids) != 1 or None in ids:
            continue
        key = event["session"], ids.pop()
        if event["kind"] == "transcript" and f.get("finished", "").lower() == "false":
            at = number(event["at_us"])
            if at is not None:
                phrases[key].append(at)
        elif event["kind"] == "answer_stages" and number(f.get("decided_at_us")) is not None:
            decided[key].add(number(f["decided_at_us"]))
    return phrases, decided


def table(questions, joined, phrase_times, decided, rerun=None):
    if hashlib.sha256(questions).hexdigest() != QUESTIONS_SHA:
        raise ValueError("unexpected c question rows")
    if joined["room_export_present"] is not False:
        raise ValueError("expected the trace-only join")
    timed = [
        r for r in json.loads(questions)["rows"]
        if r.get("whole") and r.get("answer_start_ms") is not None
        and r.get("last_voiced_to_answer_start_ms") is not None
    ]
    if len(timed) != 107:
        raise ValueError("expected 107 timed replies")
    verdicts = {}
    if rerun is not None:
        again = json.loads(rerun)["rows"]
        stripped = [{k: v for k, v in r.items() if k != "verdict_at_us"} for r in again]
        if stripped != json.loads(questions)["rows"]:
            raise ValueError("the rerun differs from the archived c rows")
        verdicts = {(r["play"], r.get("request")): r.get("verdict_at_us") for r in again}
    replies = defaultdict(list)
    for reply in joined["replies"]:
        replies[reply["play"], reply["request"]].append(reply)
    rows, reasons = [], Counter()
    for q in timed:
        out = dict(play=q["play"], request=q["request"])
        rows.append(out)
        match = replies.get((q["play"], q["request"]), [])
        if len(match) != 1:
            out["reason"] = "no_unique_trace_reply" if match else "no_trace_reply"
            reasons[out["reason"]] += 1
            continue
        r = match[0]
        marks = r["marks_us"]
        end_us, end_ms = marks["endpoint"], r["reference_to_endpoint_ms"]
        if (
            end_us is None or end_ms is None or not r["session"]
            or any(w == "ambiguous_identity" or w.startswith("conflicting_") for w in r["warnings"])
        ):
            out["reason"] = "unresolved_line_end"
            reasons[out["reason"]] += 1
            continue
        key = r["session"][:8], r["request"]
        at = lambda us: None if us is None else round(end_ms + (us - end_us) / 1000, 3)
        packet = marks["answer_packet"]
        inside = [t for t in phrase_times.get(key, []) if packet is not None and end_us <= t <= packet]
        out.update(
            reason="observed",
            line_end=round(end_ms, 3),
            final_words=at(marks["final_words"]),
            decision=at(verdicts.get((q["play"], q["request"]))),
            chat_sent=at(marks["chat_sent"]),
            first_content=at(marks["first_text"]),
            first_phrase=at(min(inside)) if inside else None,
            answer_packet=at(packet),
            first_sound=round(q["last_voiced_to_answer_start_ms"], 3),
        )
        reasons["observed"] += 1
    observed = [r for r in rows if r["reason"] == "observed"]
    marks = {
        m: dict(n=len(v), p50_ms=nearest(v, .5), p90_ms=nearest(v, .9))
        for m in MARKS
        for v in [[r[m] for r in observed if r.get(m) is not None]]
    }
    # Each stage is charged from the latest earlier mark present on that reply.
    stages = defaultdict(list)
    for r in observed:
        previous, prev_name = 0.0, "last_voiced"
        for m in MARKS:
            if r.get(m) is None:
                continue
            stages[f"{prev_name}->{m}"].append(r[m] - previous)
            previous, prev_name = r[m], m
    return dict(
        segment="c",
        timed=len(timed),
        reasons=dict(reasons),
        first_sound_all_107=dict(
            p50_ms=nearest([q["last_voiced_to_answer_start_ms"] for q in timed], .5),
            p90_ms=nearest([q["last_voiced_to_answer_start_ms"] for q in timed], .9),
        ),
        marks_from_last_voiced=marks,
        stages={
            k: dict(n=len(v), p50_ms=round(nearest(v, .5), 3), p90_ms=round(nearest(v, .9), 3))
            for k, v in stages.items()
        },
        rows=rows,
    )


def markdown(result):
    out = [
        "| Mark, from the last voiced frame | Replies | p50 ms | p90 ms |",
        "|---|---:|---:|---:|",
    ]
    for m in MARKS:
        s = result["marks_from_last_voiced"][m]
        cell = lambda v: "—" if v is None else f"{v:,.1f}"
        out.append(f"| {LABELS[m]} | {s['n']} | {cell(s['p50_ms'])} | {cell(s['p90_ms'])} |")
    out += ["", "| Stage (from the previous mark present) | Replies | p50 ms | p90 ms |", "|---|---:|---:|---:|"]
    for k, s in result["stages"].items():
        out.append(f"| {k} | {s['n']} | {s['p50_ms']:,.1f} | {s['p90_ms']:,.1f} |")
    return "\n".join(out)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("joined", type=Path, help="trace-only join-timeline JSON for c")
    p.add_argument("kinds", type=Path, help="c-kinds.tsv")
    p.add_argument("--verdicts", type=Path, help="event_questions.py rerun with verdict_at_us")
    p.add_argument("--markdown", action="store_true")
    a = p.parse_args()
    with a.kinds.open() as source:
        phrase_times, decided = kinds(source)
    result = table(
        Path(__file__).with_name("c-event-questions.json").read_bytes(),
        json.loads(a.joined.read_bytes()),
        phrase_times,
        decided,
        a.verdicts.read_bytes() if a.verdicts else None,
    )
    print(markdown(result) if a.markdown else json.dumps(result, separators=(",", ":")))
