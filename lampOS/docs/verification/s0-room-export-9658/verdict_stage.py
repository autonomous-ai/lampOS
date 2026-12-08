"""Join retained voice/turn timestamps to the s0 decision, output phrase and packet."""

import argparse
import base64
import csv
import hashlib
import json
import re
from bisect import bisect_right
from collections import Counter, defaultdict
from pathlib import Path


def number(n):
    if type(n) is not int or not 0 <= n < 2**64:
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


TYPES = {
    "voice/turn": "lamp_msgs/VoiceTurn",
    "voice/exchange": "lamp_msgs/VoiceExchange",
}
STAGES = ("words_ms", "cue_ms", "chat_first_ms", "first_answer_audio_ms")


def strict_json(raw):
    def unique(pairs):
        obj = dict(pairs)
        if len(obj) != len(pairs):
            raise ValueError("duplicate JSON key")
        return obj

    return json.loads(raw, object_pairs_hook=unique)


def records(lines, topic):
    seen = set()
    declared = False
    kind = TYPES[topic]
    for line in lines:
        rec = strict_json(line)
        if "declaration" in rec:
            d = rec["declaration"]
            if (
                set(rec) != {"topic", "declaration"}
                or rec["topic"] != topic
                or not isinstance(d, dict)
                or type(d.get("version")) is not int
                or d != {"type": kind, "kind": "event", "version": 1}
            ):
                raise ValueError("unexpected recorder declaration")
            declared = True
            continue
        if not declared:
            raise ValueError("missing producer declaration")
        h = rec["header"]
        if (
            set(rec) != {"header", "payload_b64"}
            or (
                h.get("topic"),
                h.get("type"),
                h.get("source"),
                h.get("kind"),
                h.get("enc"),
            )
            != (topic, kind, "voice", "event", "json")
            or not isinstance(h.get("boot"), str)
            or not re.fullmatch("[0-9a-f]{16}", h["boot"])
        ):
            raise ValueError("unexpected recorder header")
        key = h["boot"], number(h["seq"])
        if key in seen or key[1] == 0:
            raise ValueError("duplicate or invalid publisher sequence")
        seen.add(key)
        body = strict_json(base64.b64decode(rec["payload_b64"], validate=True))
        yield (
            key,
            number(h["at_us"]),
            number(h["at_unix_ms"]) * 1000,
            number(body["request"]),
            body,
        )


def native_topic(lines, topic, windows):
    # Match pinned bus_by_play's incomplete-window rule even when a missing
    # sequence spans more than one play or either record is outside its tail.
    plays = list(windows)
    starts = [windows[n].start for n in plays]
    groups = defaultdict(list)
    incomplete = set()
    previous = None
    requests = Counter()
    for key, at, wall, request, body in records(lines, topic):
        requests[request] += 1
        i = bisect_right(starts, wall) - 1
        if previous is not None:
            old, old_key, old_wall = previous
            if wall < old_wall:
                raise ValueError("out-of-order recorder wall time")
            if key != (old_key[0], old_key[1] + 1):
                incomplete.update(plays[max(0, old) : i + 1])
        previous = i, key, wall
        if topic == "voice/turn":
            payload = body["verdict"]
            if payload not in ("answered", "held_back"):
                raise ValueError("unexpected verdict")
        else:
            offsets = tuple(
                None if body.get(k) is None else number(body[k]) for k in STAGES
            )
            calls = body.get("calls", [])
            if (
                body.get("sent") is not None
                or body.get("reply") is not None
                or not isinstance(calls, list)
                or len(calls) > 16
                or any(
                    not isinstance(c, dict)
                    or not isinstance(c.get("name"), str)
                    or not re.fullmatch("[a-z0-9_]{1,40}", c["name"])
                    or c.get("args") is not None
                    or c.get("result") is not None
                    for c in calls
                )
            ):
                raise ValueError("invalid exchange bus payload")
            payload = offsets, len(calls)
        if i >= 0 and wall in windows[plays[i]]:
            groups[plays[i]].append((key, at, request, payload))
    return groups, incomplete, requests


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
    source, missing, requests = native_topic(lines, "voice/turn", windows)
    calls = (
        native_topic(exchange_lines, "voice/exchange", windows)
        if exchange_lines is not None
        else None
    )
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
        local = source[play]
        if play in missing:
            item["reason"] = "incomplete_native_verdict_window"
            continue
        if len(local) != 1:
            item["reason"] = (
                "multiple_verdicts_in_native_play" if local else "missing_verdict"
            )
            continue
        key, v, native_request, verdict = local[0]
        if key != (r["boot"], seq) or (native_request, verdict) != (
            request,
            "answered",
        ):
            raise ValueError("native verdict differs from joined identity")
        if requests[request] != 1:
            item["reason"] = "multiple_verdicts_for_request"
            continue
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
            ex, ex_missing, ex_requests = calls
            matches = [entry for entry in ex[play] if entry[2] == request]
            offsets = r.get("route_offsets_ms") or {}
            if play in ex_missing:
                item["call_count_reason"] = "incomplete_native_exchange_window"
            elif len(matches) == 1 and ex_requests[request] == 1:
                _, at, _, (stages, count) = matches[0]
                if (
                    at >= v
                    and all(
                        type(offsets.get(k)) is int
                        for k in ("words_ms", "chat_first_ms", "first_answer_audio_ms")
                    )
                    and tuple(offsets.get(k) for k in STAGES) == stages
                ):
                    item["listed_calls"] = count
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
            result = extract(stream, strict_json(joined), strict_json(phrases), windows)
        else:
            with a.exchange.open("rb") as exchange:
                result = extract(
                    stream, strict_json(joined), strict_json(phrases), windows, exchange
                )
    result["joined_sha256"] = hashlib.sha256(joined).hexdigest()
    result["phrases_sha256"] = hashlib.sha256(phrases).hexdigest()
    print(json.dumps(result, separators=(",", ":")))
