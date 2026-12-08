"""Summarize an engine replay and compute the maximum same-reply field reduction."""

import json
import math
import sys
from pathlib import Path


def stats(values):
    ordered = sorted(values)

    def rank(q):
        return ordered[math.ceil(q * len(ordered)) - 1] if ordered else None

    return {
        "n": len(ordered),
        "p50": rank(0.5),
        "p90": rank(0.9),
        "within_1500": sum(t <= 1500 for t in ordered),
    }


def floor(ledger):
    if ledger["segment"] != "s0" or ledger["room_export_present"] is not True:
        raise ValueError("expected the joined s0 room ledger")
    verdicts = [(r["boot"], r["verdict_seq"]) for r in ledger["replies"]]
    if len(set(verdicts)) != len(verdicts):
        raise ValueError("duplicate verdict in ledger")
    groups = {
        k: []
        for k in (
            "detector_to_packet",
            "reference_to_packet",
            "room_to_room",
            "room_with_direct_opening",
        )
    }
    for r in ledger["replies"]:
        if (
            r["receipt"] != "complete_question"
            or r["cue_status"] != "reported_absent"
            or r["warnings"]
        ):
            continue
        offsets = r["route_offsets_ms"]
        span = offsets["chat_first_ms"] - offsets["words_ms"]
        marks = r["marks_us"]
        if span < 0 or offsets["first_answer_audio_ms"] < offsets["chat_first_ms"]:
            raise ValueError("invalid route ordering")
        if marks["endpoint"] is not None and marks["answer_packet"] is not None:
            downstream = marks["answer_packet"] - marks["endpoint"]
            if downstream < span * 1000:
                raise ValueError("reported interval exceeds decision to packet")
            for name, clock in (
                ("detector_to_packet", "detector_quiet_ms"),
                ("reference_to_packet", "reference_to_endpoint_ms"),
            ):
                if r[clock] is not None:
                    groups[name].append(
                        (r["play"], r[clock] * 1000 + downstream, span * 1000)
                    )
        if r["reason"] == "measured":
            total = marks["heard"] - marks["last_input"]
            if abs(total / 1000 - r["total_ms"]) > 0.001:
                raise ValueError("room duration disagrees with acoustic marks")
            groups["room_to_room"].append((r["play"], total, span * 1000))
            if r["qualified"]:
                groups["room_with_direct_opening"].append(
                    (r["play"], total, span * 1000)
                )
    return {
        group: {
            "observed_ms": stats([total / 1000 for _, total, _ in rows]),
            "zero_span_ms": stats([(total - span) / 1000 for _, total, span in rows]),
            "rows": [
                {
                    "play": p,
                    "observed_us": total,
                    "span_us": span,
                    "zero_span_us": total - span,
                }
                for p, total, span in rows
            ],
        }
        for group, rows in groups.items()
    }


def summarize(rows):
    groups = {
        "all": rows,
        "prior_two_judges": [r for r in rows if r["two_judges_pass_frozen"]],
        "unchanged_prior_passes": [
            r for r in rows if r["two_judges_pass_frozen"] and r["same_spoken_pieces"]
        ],
        "complete_question": [r for r in rows if r["complete_question"]],
    }
    return {
        group: {
            "changed_pieces": sum(not r["same_spoken_pieces"] for r in cases),
            "ordinary": stats([r["ordinary_packet_ms"] for r in cases]),
            "zero_wait": stats([r["zero_wait_packet_ms"] for r in cases]),
            "local": stats([r["local_packet_ms"] for r in cases]),
            "paired_saving": quantiles(
                [r["ordinary_packet_ms"] - r["local_packet_ms"] for r in cases]
            ),
            "local_first_content": quantiles(
                [r["local_first_content_ms"] for r in cases]
            ),
        }
        for group, cases in groups.items()
    }


def quantiles(values):
    return {key: value for key, value in stats(values).items() if key != "within_1500"}


if __name__ == "__main__":
    root = Path(__file__).resolve().parent
    ledger = json.loads(Path(sys.argv[1]).read_text())
    rows = json.loads((root / "chat-clock-replay.json").read_text())
    print(
        json.dumps(
            {
                "field": floor(ledger),
                "host": {
                    o: summarize([r for r in rows if r["order"] == o])
                    for o in ("ascending", "descending")
                },
            },
            indent=2,
        )
    )
