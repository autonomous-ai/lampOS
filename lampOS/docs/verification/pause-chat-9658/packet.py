"""Replay measured local token spacing and the available s0 phrase-to-packet waits."""

import argparse
import hashlib
import json
from pathlib import Path

from replay import HERE, HOLDER_SHA, generate, rows
from report import pair, piece_key

STAGES_SHA = "084ea576d4e3e46e7514d6324db3e480b12b59df94868caab6dbd1ed9221d411"


def pinned(path, digest):
    raw = path.read_bytes()
    if hashlib.sha256(raw).hexdigest() != digest:
        raise ValueError(f"unexpected input digest for {path.name}")
    return json.loads(raw)


def cases(holder, stages):
    waits = {
        r["play"]: r.get("phrase_to_packet_us")
        for r in pinned(stages, STAGES_SHA)["rows"]
    }
    streams = {
        (r["input"], r["order"], r["play"]): r["pieces"]
        for r in rows(HERE / "replies.jsonl")
    }
    for case in generate(holder, "field"):
        delay = waits[case["play"]]
        if delay is None:
            continue
        pieces = streams[case["voice"], case["order"], case["play"]]
        offsets = [p["at_ms"] - pieces[0]["at_ms"] for p in pieces]
        if (
            delay < 0
            or sorted(offsets) != offsets
            or case["pieces"] != [p["text"] for p in pieces]
        ):
            raise ValueError("inconsistent packet timing inputs")
        yield dict(case, offsets=offsets, synthesis_us=delay)


def report(holder, stages, log):
    ledger = {r["play"]: r for r in pinned(holder, HOLDER_SHA)["replies"]}
    quality = json.loads((HERE / "quality.json").read_text())
    judgments = {(q["question"], piece_key(q["pieces"])): q for q in quality}
    question = {
        (r["play"], r["voice"]): r["question"] for r in rows(HERE / "speech.jsonl")
    }
    expected = {(c["voice"], c["order"], c["play"]) for c in cases(holder, stages)}
    records = {}
    for line in log.read_text().splitlines():
        if not line.startswith("CADENCE "):
            continue
        r = json.loads(line.removeprefix("CADENCE "))
        key = r["voice"], r["order"], r["play"]
        if key in records:
            raise ValueError("duplicate case")
        grade = judgments[question[r["play"], r["voice"]], piece_key(r["spoken"])]
        r["passed"] = all(grade[j]["full"] == "pass" for j in ("Claude", "Codex"))
        r["direct"] = r["passed"] and all(
            grade[j]["opening"] == "direct" for j in ("Claude", "Codex")
        )
        records[key] = r
    if (
        set(records) != expected
        or len(expected) != 84
        or "test result: ok. 1 passed" not in log.read_text()
    ):
        raise ValueError("incomplete paced packet replay")

    for voice, order in sorted({(v, o) for v, o, _ in records}):
        group = [r for (v, o, _), r in records.items() if (v, o) == (voice, order)]
        projection = []
        for r in group:
            s = ledger[r["play"]]
            if (
                s["receipt"] == "complete_question"
                and s["cue_status"] == "reported_absent"
                and s["reference_to_endpoint_ms"] is not None
            ):
                old = (
                    s["reference_to_endpoint_ms"]
                    + s["route_offsets_ms"]["first_answer_audio_ms"]
                )
                projection.append(old - (r["packet"][0] - r["packet"][1]))
        yield {
            "voice": voice,
            "order": order,
            "n": len(group),
            "ordinary_packet_ms": pair([r["packet"][0] for r in group]),
            "pause_packet_ms": pair([r["packet"][1] for r in group]),
            "paired_packet_saving_ms": pair(
                [r["packet"][0] - r["packet"][1] for r in group]
            ),
            "paired_text_saving_ms": pair([r["text"][0] - r["text"][1] for r in group]),
            "both_full": sum(r["passed"] for r in group),
            "both_full_direct": sum(r["direct"] for r in group),
            "projection_n": len(projection),
            "projection_ms": pair(projection),
            "projection_within_1500": sum(t <= 1500 for t in projection),
        }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("holder", type=Path)
    parser.add_argument("stages", type=Path)
    parser.add_argument("--log", type=Path)
    args = parser.parse_args()
    output = (
        report(args.holder, args.stages, args.log)
        if args.log
        else cases(args.holder, args.stages)
    )
    for record in output:
        print(json.dumps(record, ensure_ascii=False))
