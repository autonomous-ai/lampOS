"""Time retained s0 replies from Mac playback end to lamp playout using numeric events."""

import argparse
import csv
import hashlib
import json
import math
import re
import sys
from collections import Counter
from decimal import Decimal
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from whole_answer import native_groups, number, strict_json

TOPICS = ("voice/turn", "voice/timing", "voice/playout")
JOINED = "5cf014408b5d8303e035488cddf497322ef877793075a9caf6e63996fa84d467"


def read_plays(path):
    plays = []
    with path.open() as src:
        for row in csv.DictReader(src, delimiter="\t"):
            n = int(row["n"])
            start, end, offset = (
                int(row[k]) for k in ("start_ns", "end_ns", "lamp_minus_mac_ns")
            )
            if not re.fullmatch(r"[0-9]+", row["id"]) or not 0 < start < end or n <= 0:
                raise ValueError("invalid play ledger")
            play = dict(
                n=n,
                clip=row["id"],
                mac_start=start,
                mac_end=end,
                offset=offset,
                start=(start + offset) // 1000,
                end=(end + offset) // 1000,
                whole=row["ended"] == "whole",
            )
            if plays and (
                n <= plays[-1]["n"]
                or start <= plays[-1]["mac_end"]
                or play["start"] <= plays[-1]["end"]
            ):
                raise ValueError("overlapping or unordered play ledger")
            plays.append(play)
    return plays


def read_references(path, plays):
    """Read only the repeated play and reference columns from the endpoint table."""
    by_n = {p["n"]: p for p in plays}
    result = {}
    with path.open() as src:
        for r in csv.DictReader(
            (l for l in src if l.strip() and not l.startswith("#")), delimiter="\t"
        ):
            n = int(r["n"])
            p = by_n[n]
            if p["clip"] != r["id"]:
                raise ValueError("reference clip mismatch")
            for column, field in (
                ("play_start_lamp", "start"),
                ("play_end_lamp", "end"),
            ):
                wall = Decimal(r[column]) * 1_000_000
                if not wall.is_finite() or abs(wall - p[field]) > 1000:
                    raise ValueError("reference play clock mismatch")
            value = r["last_word_ms"]
            ref = None if value in ("-", "?", "") else Decimal(value)
            if ref is not None and (
                not ref.is_finite() or ref != ref.to_integral_value()
            ):
                raise ValueError("incorrect reference units")
            ref = None if ref is None else int(ref)
            if ref is not None and ref < 0:
                raise ValueError("negative reference")
            if n in result and result[n] != ref:
                raise ValueError("inconsistent repeated reference")
            result[n] = ref
    if result.keys() != by_n.keys():
        raise ValueError("incomplete play references")
    return result


def delta_ns(play, header, mono_us):
    # header.at_us and the scheduled interval use the voice monotonic clock.
    # The header wall stamp is assigned at publish time, to millisecond precision.
    lamp_ns = header["at_unix_ms"] * 1_000_000 + (mono_us - header["at_us"]) * 1000
    return lamp_ns - play["offset"] - play["mac_end"]


def ms(ns):
    return round(ns / 1_000_000, 6)


def pick_output(group, joined, header, totals):
    req = joined["request"]
    if group["incomplete"]:
        return "native_sequence_gap", None, None
    if totals["voice/turn"][req] != 1:
        return "repeated_verdict_request", None, None
    chunks = [(h, b) for h, b in group["voice/playout"] if b["request"] == req]
    if not chunks:
        return "missing_request_playout", None, None
    if len(chunks) != totals["voice/playout"][req]:
        return "playout_outside_play", None, None
    sessions = {(b["session_id"], b["turn"], b["stamp"]["clock_id"]) for _, b in chunks}
    if len(sessions) != 1:
        return "mixed_playout_identity", None, None
    session, turn, clock = sessions.pop()
    if turn != req or joined["session"] not in (None, session):
        return "playout_identity_mismatch", None, None
    if any(h.get("clock") not in (None, clock) for h, _ in chunks) or header.get(
        "clock"
    ) not in (None, clock):
        return "clock_mismatch", None, None
    if any(h["at_us"] != b["stamp"]["at_us"] for h, b in chunks):
        return "playout_stamp_mismatch", None, None
    if any(b["start_us"] < a["end_us"] for (_, a), (_, b) in zip(chunks, chunks[1:])):
        return "overlapping_playout", None, None
    first = next((c for c in chunks if c[1]["level"] > 0), None)
    if first is None:
        return "no_positive_level", None, None
    timing = [b for _, b in group["voice/timing"] if b["request"] == req]
    if any(
        (b["session_id"], b["turn"], b["stamp"]["clock_id"]) != (session, turn, clock)
        for b in timing
    ):
        return "timing_identity_mismatch", None, None
    answer = first
    if joined["cue_status"] == "present":
        stages = joined["route_offsets_ms"]
        cue, packet = stages.get("cue_ms"), stages.get("first_answer_audio_ms")
        if cue is None or packet is None or number(packet) <= number(cue):
            return "unresolved_cue", first, None
        schedules = [b["first_audio_us"] for b in timing if b["event"] == "scheduled"]
        if schedules and max(schedules) - min(schedules) > 120_000:
            return "ambiguous_cue_schedule", first, None
        origin = schedules[-1] if schedules else chunks[0][1]["start_us"]
        expected = origin + (packet - cue) * 1000
        bursts = [
            i
            for i in range(1, len(chunks))
            if chunks[i][1]["start_us"] - chunks[i - 1][1]["end_us"] >= 250_000
        ]
        match = [
            i for i in bursts if abs(chunks[i][1]["start_us"] - expected) <= 200_000
        ]
        if len(match) != 1:
            return "unresolved_cue", first, None
        i = match[0]
        stop = next((j for j in bursts if j > i), len(chunks))
        answer = next((c for c in chunks[i:stop] if c[1]["level"] > 0), None)
        if answer is None:
            return "no_positive_answer_level", first, None
    elif joined["cue_status"] != "reported_absent":
        return "unknown_cue_status", first, None
    if any(
        b["event"] in ("cancelled", "interrupted")
        and b["stamp"]["at_us"] <= answer[1]["end_us"]
        for b in timing
    ):
        return "cancelled_before_confirmed_interval", None, None
    return (
        ("cue_separated" if joined["cue_status"] == "present" else "cue_free"),
        first,
        answer,
    )


def summary(rows, key):
    values = sorted(r[key] for r in rows if r.get(key) is not None)
    return dict(
        rows=len(rows),
        timed=len(values),
        p50_ms=values[math.ceil(len(values) * 0.5) - 1] if values else None,
        p90_ms=values[math.ceil(len(values) * 0.9) - 1] if values else None,
        within_1500=sum(v <= 1500 for v in values),
    )


def report(kit, ledger, references=None):
    if ledger.get("segment") != "s0" or ledger.get("room_export_present") is not True:
        raise ValueError("expected joined s0 ledger")
    plays = read_plays(kit / "plays-s0.tsv")
    ref = read_references(references, plays) if references else {}
    groups, totals = native_groups(kit / "s0", plays, TOPICS)
    census = {
        (h["boot"], h["seq"]): (p, g, h, b)
        for p, g in zip(plays, groups, strict=True)
        for h, b in g["voice/turn"]
        if b["verdict"] == "answered"
    }
    rows = []
    for r in ledger["replies"]:
        req, n, seq = (number(r[k]) for k in ("request", "play", "verdict_seq"))
        p, g, h, b = census.pop((r["boot"], seq))
        if (p["n"], b["request"]) != (n, req):
            raise ValueError("joined and native verdict differ")
        basis, first, answer = pick_output(g, r, h, totals)
        row = dict(
            play=n,
            request=req,
            verdict_seq=seq,
            whole=p["whole"],
            basis=basis,
            complete_question=r.get("receipt") == "complete_question",
            acoustic_qualified=r.get("qualified") is True,
            lamp_minus_mac_ns=p["offset"],
            playback_ms=ms(p["mac_end"] - p["mac_start"]),
        )
        for name, chunk in (("any_output", first), ("answer", answer)):
            if chunk:
                hh, body = chunk
                for edge in ("start", "end"):
                    row[f"{name}_{edge}_ms"] = ms(delta_ns(p, hh, body[f"{edge}_us"]))
        marks = r["marks_us"]
        for stage in ("answer_packet", "speaker_write"):
            t = marks.get(stage)
            if t is not None:
                row[f"trace_{stage}_ms"] = ms(delta_ns(p, h, number(t)))
        if ref.get(n) is not None:
            tail = p["mac_end"] - p["mac_start"] - ref[n] * 1_000_000
            row["file_end_minus_reference_ms"] = ms(tail)
            if answer:
                row["reference_to_answer_start_ms"] = ms(
                    delta_ns(p, answer[0], answer[1]["start_us"]) + tail
                )
        if marks.get("heard") is not None and marks.get("last_input") is not None:
            heard, last = number(marks["heard"]), number(marks["last_input"])
            row["room_total_ms"] = (heard - last) / 1000
            row["trace_write_minus_heard_ms"] = (
                None
                if marks.get("speaker_write") is None
                else (number(marks["speaker_write"]) - heard) / 1000
            )
            if answer:
                hh, body = answer
                row["play_end_to_room_input_ms"] = ms(delta_ns(p, hh, last))
                row["output_start_minus_heard_ms"] = (body["start_us"] - heard) / 1000
                row["event_minus_room_total_ms"] = round(
                    row["answer_start_ms"] - row["room_total_ms"], 6
                )
        rows.append(row)
    if census or len(rows) != sum(totals["native_answered"].values()):
        raise ValueError("unreported native answered verdict")
    return dict(
        segment="s0",
        rows=rows,
        reasons=dict(Counter(r["basis"] for r in rows)),
        all_replies={
            key: summary(rows, key)
            for key in (
                "answer_start_ms",
                "answer_end_ms",
                "any_output_start_ms",
                "trace_speaker_write_ms",
                "trace_answer_packet_ms",
                "reference_to_answer_start_ms",
            )
        },
        complete_questions=summary(
            [r for r in rows if r["whole"] and r["complete_question"]],
            "answer_start_ms",
        ),
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kit", type=Path)
    parser.add_argument("joined", type=Path)
    parser.add_argument("--references", type=Path)
    a = parser.parse_args()
    raw = a.joined.read_bytes()
    ledger = strict_json(raw)
    canonical = json.dumps(
        ledger, sort_keys=True, separators=(",", ":"), allow_nan=False
    ).encode()
    if hashlib.sha256(canonical).hexdigest() != JOINED:
        raise SystemExit("expected the retained 5236b310 joined s0 ledger")
    result = report(a.kit, ledger, a.references)
    result["joined_sha256"] = hashlib.sha256(raw).hexdigest()
    print(json.dumps(result, separators=(",", ":"), allow_nan=False))
