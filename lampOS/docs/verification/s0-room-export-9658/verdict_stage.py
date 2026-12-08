"""Join retained voice/turn timestamps to the s0 decision, output phrase and packet."""

import argparse
import base64
import csv
import hashlib
import json
from collections import Counter, defaultdict
from pathlib import Path


def number(n):
    if type(n) is not int or n < 0:
        raise ValueError("expected a nonnegative integer")
    return n


def play_windows(lines):
    """Native scorer selects a block through end+25 s, stopping at the next play start."""
    ordered = []
    for r in csv.DictReader(lines, delimiter="\t"):
        n = int(r["n"])
        offset = int(r["lamp_minus_mac_ns"])
        start, end = ((int(r[k]) + offset) // 1000 for k in ("start_ns", "end_ns"))
        if (
            n <= 0
            or start >= end
            or (ordered and (n <= ordered[-1][0] or start <= ordered[-1][2]))
        ):
            raise ValueError("invalid native play order")
        ordered.append((n, start, end))
    windows = {}
    for i, (n, start, end) in enumerate(ordered):
        limit = end + 25_000_001
        if i + 1 < len(ordered):
            limit = min(limit, ordered[i + 1][1])
        windows[n] = range(start, limit)
    return windows


def records(lines, topic):
    seen = set()
    for line in lines:
        rec = json.loads(line)
        if "declaration" in rec:
            if rec.get("topic", topic) != topic:
                raise ValueError("unexpected declaration topic")
            continue
        h = rec["header"]
        if h["topic"] != topic or not isinstance(h["boot"], str) or not h["boot"]:
            raise ValueError("unexpected publisher or topic")
        key = h["boot"], number(h["seq"])
        if key in seen:
            raise ValueError("duplicate publisher and sequence")
        seen.add(key)
        body = json.loads(base64.b64decode(rec["payload_b64"], validate=True))
        yield (
            key,
            number(h["at_us"]),
            number(h["at_unix_ms"]) * 1000,
            number(body["request"]),
            body,
        )


def verdicts(lines):
    events = {}
    requests = Counter()
    for key, at, wall, request, body in records(lines, "voice/turn"):
        if body["verdict"] not in ("answered", "held_back"):
            raise ValueError("unexpected verdict")
        events[key] = request, body["verdict"], at, wall
        requests[request] += 1
    return events, requests


STAGES = ("words_ms", "cue_ms", "chat_first_ms", "first_answer_audio_ms")


def exchanges(lines):
    overview = defaultdict(list)
    for _, at, wall, request, body in records(lines, "voice/exchange"):
        offsets = tuple(
            None if body.get(k) is None else number(body[k]) for k in STAGES
        )
        calls = body.get("calls", [])
        if (
            not isinstance(calls, list)
            or len(calls) > 16
            or any(
                not isinstance(c, dict)
                or not isinstance(c.get("name"), str)
                or not c["name"]
                for c in calls
            )
        ):
            raise ValueError("invalid exchange call list")
        overview[request].append((at, wall, offsets, len(calls)))
    return overview


def identity(row):
    return (
        None if row["play"] is None else number(row["play"]),
        number(row["request"]),
        number(row["verdict_seq"]),
    )


def extract(lines, ledger, phrases, windows, exchange_lines=None):
    if (
        ledger["segment"] != "s0"
        or ledger["room_export_present"] is not True
        or phrases["segment"] != "s0"
    ):
        raise ValueError("expected joined s0 inputs")
    source, requests = verdicts(lines)
    calls = exchanges(exchange_lines) if exchange_lines is not None else None
    rows = ledger["replies"]
    plays = Counter(r["play"] for r in rows)
    phrase = {identity(r): r for r in phrases["rows"]}
    ids = {identity(r) for r in rows}
    if (
        ids != phrase.keys()
        or len(ids) != len(rows)
        or len(phrase) != len(phrases["rows"])
    ):
        raise ValueError(
            "phrase and joined ledgers differ or have duplicate identities"
        )
    keys = {(r["boot"], r["verdict_seq"]) for r in rows}
    if len(keys) != len(rows):
        raise ValueError("duplicate joined publisher and sequence")
    out = []
    for r in rows:
        play, request, seq = identity(r)
        item = {"play": play, "request": request, "verdict_seq": seq}
        out.append(item)
        if (
            play is None
            or plays[play] != 1
            or r.get("reason") == "multiple_verdicts"
            or not r["session"]
            or any(
                w == "ambiguous_identity" or w.startswith("conflicting_")
                for w in r["warnings"]
            )
        ):
            item["reason"] = "unverified_identity"
            continue
        record = source.get((r["boot"], seq))
        if not record:
            item["reason"] = "missing_verdict"
            continue
        if record[:2] != (request, "answered"):
            raise ValueError("source verdict differs from joined identity")
        if requests[request] != 1:
            item["reason"] = "multiple_verdicts_for_request"
            continue
        if record[3] not in windows.get(play, range(0)):
            item["reason"] = "verdict_outside_native_play"
            continue
        v = record[2]
        decision, packet = (r["marks_us"][k] for k in ("endpoint", "answer_packet"))
        if decision is None or packet is None:
            item["reason"] = "missing_decision_or_packet"
            continue
        if not number(decision) <= v <= number(packet):
            item["reason"] = "verdict_outside_decision_to_packet"
            continue
        item.update(
            reason="observed",
            verdict_at_us=v,
            decision_to_verdict_us=v - decision,
            verdict_to_packet_us=packet - v,
        )
        if calls is not None:
            matches = calls.get(request, [])
            offsets = r.get("route_offsets_ms") or {}
            if len(matches) == 1:
                at, wall, stages, n = matches[0]
                # Independent publishers have independent boots. Bind by the unique
                # request in both source files, native stages and monotonic ordering.
                if (
                    at >= v
                    and wall in windows[play]
                    and all(
                        k in offsets and type(offsets[k]) is int
                        for k in ("words_ms", "chat_first_ms", "first_answer_audio_ms")
                    )
                    and tuple(offsets.get(k) for k in STAGES) == stages
                ):
                    item["listed_calls"] = n
                else:
                    item["call_count_reason"] = "exchange_clock_or_offsets_differ"
            else:
                item["call_count_reason"] = "no_unique_exchange"
        p = phrase[identity(r)]
        if p["reason"] != "observed":
            item["phrase_order"] = "missing"
            continue
        first = number(p["first_output_phrase_us"])
        if not decision <= first <= packet or (first - decision, packet - first) != (
            p["decision_to_phrase_us"],
            p["phrase_to_packet_us"],
        ):
            raise ValueError("phrase clocks disagree with joined interval")
        if v > first:
            item["phrase_order"] = "before_verdict"
            item["phrase_to_verdict_us"] = v - first
        else:
            item["phrase_order"] = "at_or_after_verdict"
            item["verdict_to_phrase_us"] = first - v
        item["phrase_to_packet_us"] = packet - first
    return {
        "segment": "s0",
        "rows": out,
        "reasons": dict(Counter(r["reason"] for r in out)),
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("voice_turn", type=Path)
    parser.add_argument("joined", type=Path)
    parser.add_argument("phrases", type=Path)
    parser.add_argument("--exchange", type=Path)
    parser.add_argument("--plays", type=Path, required=True)
    a = parser.parse_args()
    with a.plays.open(newline="") as native:
        windows = play_windows(native)
    joined, phrases = a.joined.read_bytes(), a.phrases.read_bytes()
    with a.voice_turn.open("rb") as stream:
        if a.exchange is None:
            result = extract(stream, json.loads(joined), json.loads(phrases), windows)
        else:
            with a.exchange.open("rb") as exchange:
                result = extract(
                    stream, json.loads(joined), json.loads(phrases), windows, exchange
                )
    result["joined_sha256"] = hashlib.sha256(joined).hexdigest()
    result["phrases_sha256"] = hashlib.sha256(phrases).hexdigest()
    print(json.dumps(result, separators=(",", ":")))
