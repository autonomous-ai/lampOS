"""Rank marginal changes after End-only preparation using the same complete s0 plays."""

import argparse
import json
from collections import defaultdict
from pathlib import Path

from end_packet_report import CASE_SHA, raw
from packet_clocks import cases, identity
from replay import HERE, HOLDER_SHA, rows
from report import pair, piece_key


PROFILES = ("field", "local-first", "local-final", "half-synthesis", "http-tail119",
            "local-both", "fast-both-half-synthesis")


def inputs(cadence, holder, profile):
    base = {"fast-both-half-synthesis": "local-both"}.get(profile, profile)
    for row in cases(cadence, holder, base):
        if profile in ("half-synthesis", "fast-both-half-synthesis"):
            row["synthesis_us"] //= 2
        if profile == "http-tail119":
            row["first_ms"] = max(0, row["first_ms"] - 119)
        yield row


def trials(profile):
    if profile == "field":
        return rows(HERE / "end-packet-rows.jsonl")
    lines = (HERE / "clock-replay" / f"{profile}.txt").read_text().splitlines()
    if not any("test result: ok. 1 passed" in line for line in lines):
        raise ValueError(f"incomplete engine replay for {profile}")
    return [json.loads(s.removeprefix("END_PACKETS ")) for s in lines if s.startswith("END_PACKETS ")]


def indexed(records):
    result = {identity(row): row for row in records}
    if len(result) != len(records) or len(result) != 84:
        raise ValueError("missing or duplicate replay pair")
    return result


def rank(cadence, holder, profile):
    field_inputs = indexed(list(map(json.loads, raw(cadence, CASE_SHA).splitlines())))
    variant_inputs = indexed(list(inputs(cadence, holder, profile)))
    field = indexed(trials("field"))
    variant = indexed(trials(profile))
    if not field.keys() == variant.keys() == field_inputs.keys() == variant_inputs.keys():
        raise ValueError("replay identities differ")
    room = {r["play"]: r for r in json.loads(raw(holder, HOLDER_SHA))["replies"]}
    questions = {(r["voice"], r["play"]): r["question"] for r in rows(HERE / "speech.jsonl")}
    grades = {(r["question"], piece_key(r["pieces"])): r
              for r in json.loads((HERE / "quality.json").read_bytes())}
    groups = defaultdict(list)
    for key, control in field.items():
        voice, order, play = key
        candidate = variant[key]
        if candidate["spoken"] != control["spoken"] or candidate["requests"] != control["requests"]:
            raise ValueError(f"routing or output changed for {key}")
        h = room[play]
        grade = grades[questions[voice, play], piece_key(candidate["spoken"])]
        if (h["receipt"] != "complete_question" or h["cue_status"] != "reported_absent"
                or h["reference_to_endpoint_ms"] is None):
            continue
        saving = (field_inputs[key]["final_ms"] + control["packet_ms"][1]
                  - variant_inputs[key]["final_ms"] - candidate["packet_ms"][1])
        control_time = (h["reference_to_endpoint_ms"] + h["route_offsets_ms"]["first_answer_audio_ms"]
                        + control["packet_ms"][1] - control["packet_ms"][0])
        full = all(grade[j]["full"] == "pass" for j in ("Claude", "Codex"))
        groups[voice, order].append((saving, control_time - saving, full))
    for (voice, order), group in sorted(groups.items()):
        if len(group) != 18 or len(groups) != 4:
            raise ValueError("unexpected projection coverage")
        yield dict(profile=profile, voice=voice, order=order, complete=len(group),
                   additional_saving_ms=pair([s for s, _, _ in group]),
                   reference_to_packet_ms=pair([t for _, t, _ in group]),
                   within_1500=sum(t <= 1500 for _, t, _ in group),
                   both_full=sum(full for _, _, full in group),
                   within_1500_and_both_full=sum(t <= 1500 and full for _, t, full in group))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cadence", type=Path)
    parser.add_argument("holder", type=Path)
    parser.add_argument("--emit", choices=PROFILES)
    a = parser.parse_args()
    result = (inputs(a.cadence, a.holder, a.emit) if a.emit else
              (r for profile in PROFILES for r in rank(a.cadence, a.holder, profile)))
    for row in result:
        print(json.dumps(row, separators=(",", ":")))
