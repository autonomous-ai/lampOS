"""Score paired End-only packet timings and retain the frozen Friday question denominator."""

import argparse
import hashlib
import json
from collections import Counter, defaultdict
from pathlib import Path

from replay import HERE, HOLDER_SHA, rows
from report import pair, piece_key

CASE_SHA = "a5b6a30bac29df7100b73f6996b860c33d92433f134d119054b4e0fa35cb7b28"
ORDER_SHA = "444a3be90a4daba811d4f47ddeec741a97ce8c0f4fbd3f7ee56b4ddd89f0a4ed"


def raw(path, digest):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"unexpected input for {path.name}")
    return data


def report(log, cases, holder, order):
    expected = {
        (r["play"], r["voice"], r["order"])
        for r in map(json.loads, raw(cases, CASE_SHA).splitlines())
    }
    questions = {
        (r["play"], r["voice"]): r["question"] for r in rows(HERE / "speech.jsonl")
    }
    grades = {
        (r["question"], piece_key(r["pieces"])): r
        for r in json.loads((HERE / "quality.json").read_bytes())
    }
    room = json.loads(raw(holder, HOLDER_SHA))["replies"]
    planned = json.loads(raw(order, ORDER_SHA))
    seen = set()
    groups = defaultdict(list)
    if "test result: ok. 1 passed" not in log.read_text():
        raise ValueError("expected completed paired run")
    for line in log.read_text().splitlines():
        if not line.startswith("END_PACKETS "):
            continue
        r = json.loads(line.removeprefix("END_PACKETS "))
        key = r["play"], r["voice"], r["order"]
        if key not in expected or key in seen:
            raise ValueError("unexpected or duplicate paired trial")
        seen.add(key)
        grade = grades[questions[key[:2]], piece_key(r["spoken"])]
        full = all(grade[j]["full"] == "pass" for j in ("Claude", "Codex"))
        direct = full and all(
            grade[j]["opening"] == "direct" for j in ("Claude", "Codex")
        )
        s = [v for v in room if v["play"] == r["play"]]
        if len(s) != 1:
            raise ValueError("ambiguous trace play")
        h = s[0]
        projected = None
        saving = r["packet_ms"][0] - r["packet_ms"][1]
        if (
            h["receipt"] == "complete_question"
            and h["cue_status"] == "reported_absent"
            and h["reference_to_endpoint_ms"] is not None
        ):
            projected = (
                h["reference_to_endpoint_ms"]
                + h["route_offsets_ms"]["first_answer_audio_ms"]
                - saving
            )
        groups[key[1:]].append((r, saving, projected, full, direct))
    if seen != expected or len(expected) != 84:
        raise ValueError("incomplete packet cohort")
    for (voice, order_name), group in sorted(groups.items()):
        timed = [x for x in group if x[2] is not None]
        if len(timed) != 18:
            raise ValueError("wrong projection denominator")
        result = {
            "voice": voice,
            "order": order_name,
            "n": len(group),
            "requests": [sum(x[0]["requests"][j] for x in group) for j in (0, 1)],
            "packet_saving_ms": pair([x[1] for x in group]),
            "standard_packet_ms": pair([x[0]["packet_ms"][0] for x in group]),
            "candidate_packet_ms": pair([x[0]["packet_ms"][1] for x in group]),
            "text_saving_ms": pair(
                [x[0]["first_text_ms"][0] - x[0]["first_text_ms"][1] for x in group]
            ),
            "full_answers": sum(x[3] for x in group),
            "direct_full": sum(x[4] for x in group),
        }
        for label, r in (
            ("all", timed),
            ("both_full", [x for x in timed if x[3]]),
            ("both_direct_full", [x for x in timed if x[4]]),
        ):
            values = [x[2] for x in r]
            result[label] = {
                "n": len(values),
                "reference_to_packet_ms": pair(values) if values else [],
                "within_1500": sum(t <= 1500 for t in values),
            }
        yield result
    for block in range(1, 5):
        ids = {r["s0_play"] for r in planned if r["block"] == block}
        held = [r for r in room if r["play"] in ids]
        yield {
            "original_s0_block": block,
            "scheduled": len(ids),
            "with_ledger_row": len({r["play"] for r in held}),
            "original_receipt_complete": sum(
                r["receipt"] == "complete_question" for r in held
            ),
            "room_reasons": dict(sorted(Counter(r["reason"] for r in held).items())),
            "strict": sum(r["qualified"] for r in held),
        }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("log", "cases", "holder", "order"):
        parser.add_argument(name, type=Path)
    a = parser.parse_args()
    for r in report(a.log, a.cases, a.holder, a.order):
        print(json.dumps(r))
