"""Verify optional fresh Rust logs against both blind judgments and print paired quantiles."""

import argparse
import hashlib
import json
import math
from pathlib import Path

from replay import HERE, HOLDER_SHA, rows


def percentile(values, proportion):
    return sorted(values)[math.ceil(proportion * len(values)) - 1]


def pair(values):
    return [percentile(values, p) for p in (0.5, 0.9)]


def piece_key(pieces):
    # The two synthesis fixtures differ only in trimming boundaries.
    return tuple(p.strip() for p in pieces)


def collect(logs):
    speech = {
        (s["play"], s["voice"]): s["question"] for s in rows(HERE / "speech.jsonl")
    }
    judges = {
        (q["question"], piece_key(q["pieces"])): i
        for i, q in enumerate(json.loads((HERE / "quality.json").read_text()))
    }
    records = []
    for clock, path in zip(("field", "local", "field-chat-only"), logs, strict=True):
        log = path.read_text()
        if "test result: ok. 1 passed" not in log:
            raise ValueError(f"incomplete replay for {clock}")
        for line in log.splitlines():
            if not line.startswith("PAUSE "):
                continue
            r = json.loads(line[6:])
            key = (r["play"], r["voice"])
            grade = judges[speech[key], piece_key(r.pop("spoken"))]
            records.append(dict(clock=clock, grade=grade, **r))
    return sorted(
        records, key=lambda r: (r["clock"], r["play"], r["voice"], r["order"], r["arm"])
    )


def summarize(records):
    quality = json.loads((HERE / "quality.json").read_text())
    keys = {(s["play"], s["voice"]) for s in rows(HERE / "speech.jsonl")}
    clocks = ("field", "local", "field-chat-only")
    orders = ("ascending", "descending")
    arms = ("end", "end_fixed_note", "pause")
    expected = {
        (p, v, c, o, a) for p, v in keys for c in clocks for o in orders for a in arms
    }
    identities = {
        (r["play"], r["voice"], r["clock"], r["order"], r["arm"]) for r in records
    }
    if len(records) != len(expected) or identities != expected or len(keys) != 44:
        raise ValueError("incomplete or duplicate trials")
    grades_by_case = {}
    for r in records:
        key = r["voice"], r["order"], r["play"]
        if (
            not 0 <= r["grade"] < len(quality)
            or grades_by_case.setdefault(key, r["grade"]) != r["grade"]
        ):
            raise ValueError("replay arms must retain the same graded response")
    for clock in clocks:
        for voice in ("Samantha", "Daniel"):
            for order in orders:
                group = [
                    r
                    for r in records
                    if (r["clock"], r["voice"], r["order"]) == (clock, voice, order)
                ]
                for arm in arms:
                    trials = [r for r in group if r["arm"] == arm]
                    grades = [quality[r["grade"]] for r in trials]
                    passed = [
                        all(q[j]["full"] == "pass" for j in ("Claude", "Codex"))
                        for q in grades
                    ]
                    direct = sum(
                        ok
                        and all(
                            q[j]["opening"] == "direct" for j in ("Claude", "Codex")
                        )
                        for ok, q in zip(passed, grades)
                    )
                    print(
                        clock,
                        voice,
                        order,
                        arm,
                        len(trials),
                        pair([r["ordinary_words_to_first_ms"] for r in trials]),
                        pair([r["words_to_first_ms"] for r in trials]),
                        pair(
                            [
                                r["ordinary_words_to_first_ms"] - r["words_to_first_ms"]
                                for r in trials
                            ]
                        ),
                        sum(r["chats"] for r in trials),
                        sum(passed),
                        direct,
                    )


def acoustic_sensitivity(records, holder):
    raw = holder.read_bytes()
    if hashlib.sha256(raw).hexdigest() != HOLDER_SHA:
        raise ValueError("expected the pinned holder ledger")
    ledger = {r["play"]: r for r in json.loads(raw)["replies"]}
    for voice in ("Samantha", "Daniel"):
        for order in ("ascending", "descending"):
            packet = []
            room = {}
            for r in records:
                if (r["clock"], r["arm"], r["voice"], r["order"]) != (
                    "field",
                    "pause",
                    voice,
                    order,
                ):
                    continue
                old = ledger[r["play"]]
                if (
                    old["receipt"] != "complete_question"
                    or old["cue_status"] != "reported_absent"
                    or old["reference_to_endpoint_ms"] is None
                ):
                    continue
                saving = r["ordinary_words_to_first_ms"] - r["words_to_first_ms"]
                packet.append(
                    old["reference_to_endpoint_ms"]
                    + old["route_offsets_ms"]["first_answer_audio_ms"]
                    - saving
                )
                if old["total_ms"] is not None:
                    room[r["play"]] = old["total_ms"] - saving
            print(
                "conditional played-reference to packet",
                voice,
                order,
                len(packet),
                pair(packet),
                "within 1500",
                sum(t <= 1500 for t in packet),
                "room cases",
                sorted(room.items()),
            )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--logs", type=Path, nargs=3, metavar=("FIELD", "LOCAL", "FIELD_CHAT_ONLY")
    )
    parser.add_argument("--write", type=Path)
    parser.add_argument("--holder", type=Path)
    args = parser.parse_args()
    records = collect(args.logs) if args.logs else rows(HERE / "results.jsonl")
    summarize(records)
    if args.holder:
        acoustic_sensitivity(records, args.holder)
    if args.write:
        args.write.write_text("".join(json.dumps(r) + "\n" for r in records))
