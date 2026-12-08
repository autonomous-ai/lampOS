"""Replay measured speech and chat waits separately and compare them with the s0 control."""

import argparse
import json
from collections import defaultdict
from pathlib import Path

from end_packet_report import CASE_SHA, raw
from replay import HERE, HOLDER_SHA, generate, rows
from report import pair, piece_key


def identity(row):
    return row["voice"], row["order"], row["play"]


def cases(cadence, holder, profile):
    local = {identity(r): r for r in generate(holder, "local")}
    for line in raw(cadence, CASE_SHA).splitlines():
        r = json.loads(line)
        measured = local[identity(r)]
        if (r["words"], r["pieces"]) != (measured["words"], measured["pieces"]):
            raise ValueError("different local model stream")
        if profile in ("local-final", "local-both"):
            r["final_ms"] = measured["final_ms"]
        if profile in ("local-first", "local-both"):
            r["first_ms"] = measured["first_ms"]
        yield r


def compare(cadence, holder, profile, log):
    inputs = {identity(r): r for r in cases(cadence, holder, profile)}
    field = {identity(r): r for r in rows(HERE / "end-packet-rows.jsonl")}
    speech = {
        (r["voice"], r["play"]): r["question"] for r in rows(HERE / "speech.jsonl")
    }
    grades = {
        (r["question"], piece_key(r["pieces"])): r
        for r in json.loads((HERE / "quality.json").read_bytes())
    }
    ledger = {r["play"]: r for r in json.loads(raw(holder, HOLDER_SHA))["replies"]}
    text = log.read_text()
    if "test result: ok. 1 passed" not in text:
        raise ValueError("incomplete engine run")
    trials = [
        json.loads(s.removeprefix("END_PACKETS ")) for s in text.splitlines() if s.startswith("END_PACKETS ")
    ]
    if (
        len(trials) != 84
        or {identity(r) for r in trials} != inputs.keys()
        or inputs.keys() != field.keys()
    ):
        raise ValueError("missing, duplicated or foreign engine trial")
    groups = defaultdict(list)
    for r in trials:
        key = identity(r)
        control = field[key]
        if r["spoken"] != control["spoken"]:
            raise ValueError("the spoken answer changed")
        h = ledger[r["play"]]
        durations = h["route_intervals_ms"]
        saving = (
            durations["line_end_to_words"]
            + control["packet_ms"][0]
            - inputs[key]["final_ms"]
            - r["packet_ms"][1]
        )
        grade = grades[speech[r["voice"], r["play"]], piece_key(r["spoken"])]
        full = all(grade[j]["full"] == "pass" for j in ("Claude", "Codex"))
        reference = None
        if (
            h["receipt"] == "complete_question"
            and h["cue_status"] == "reported_absent"
            and h["reference_to_endpoint_ms"] is not None
        ):
            reference = (
                h["reference_to_endpoint_ms"]
                + h["route_offsets_ms"]["first_answer_audio_ms"]
                - saving
            )
        groups[key[:2]].append(
            (saving, r["packet_ms"][0] - r["packet_ms"][1], reference, full)
        )
    for (voice, order), group in sorted(groups.items()):
        timed = [r for r in group if r[2] is not None]
        passed = [r for r in timed if r[3]]
        if (len(group), len(timed)) != (21, 18):
            raise ValueError("unexpected projection denominator")
        yield {
            "profile": profile,
            "voice": voice,
            "order": order,
            "trials": len(group),
            "saving_from_field_control_ms": pair([r[0] for r in group]),
            "end_only_saving_in_profile_ms": pair([r[1] for r in group]),
            "projected_complete": len(timed),
            "reference_to_packet_ms": pair([r[2] for r in timed]),
            "within_1500": sum(r[2] <= 1500 for r in timed),
            "projected_full_pass": len(passed),
            "full_pass_reference_to_packet_ms": pair([r[2] for r in passed]),
        }


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("cadence", type=Path)
    p.add_argument("holder", type=Path)
    p.add_argument("profile", choices=("local-first", "local-final", "local-both"))
    p.add_argument(
        "--log",
        type=Path,
        help="summarize the completed Rust replay instead of emitting its inputs",
    )
    a = p.parse_args()
    result = (
        compare(a.cadence, a.holder, a.profile, a.log)
        if a.log
        else cases(a.cadence, a.holder, a.profile)
    )
    for row in result:
        print(json.dumps(row, separators=(",", ":")))
