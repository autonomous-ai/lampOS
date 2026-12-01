"""Print proxy and acoustic columns from a Tests interleaved-eval/1 report."""

import argparse
import csv
import json
import math
import sys
from collections import Counter, defaultdict
from pathlib import Path

VERSION = "kr3-acoustic/1"
UNKNOWN = frozenset(
    [
        "ambiguous_play",
        "unattributed",
        "missing_reference",
        "invalid_window",
        "capture_discontinuity",
        "ask_outside_play",
        "invalid_rate",
        "invalid_pcm",
        "clipped",
        "weak_reference",
        "ask_missing",
        "ask_unmatched",
        "no_noise_baseline",
        "insufficient_clean_ask",
        "uncertain_ask_path",
        "ask_cancellation_poor",
        "short_answer_search",
        "answer_not_heard",
        "answer_at_search_edge",
        "weak_answer_evidence",
        "uncertain_overlap",
        "only_ask_tail",
        "repeated_room_audio",
    ]
)


def latency(record):
    if record is None:
        return None, "unavailable"
    if not isinstance(record, dict) or record.get("version") != VERSION:
        return None, "invalid_record"
    reason = record.get("reason")
    if isinstance(reason, str) and reason in UNKNOWN | {"ineligible_turn"}:
        return (
            (None, reason)
            if set(record) == {"reason", "version"}
            else (None, "invalid_record")
        )
    if set(record) != {
        "version",
        "reason",
        "origin_mac_s",
        "rate",
        "ask_end",
        "answer_start",
    }:
        return None, "invalid_record"
    a, b, t = record["ask_end"], record["answer_start"], record["origin_mac_s"]
    if (
        reason != "measured"
        or record["rate"] != 16000
        or type(t) not in (float, int)
        or not math.isfinite(t)
        or any(type(i) is not int or not 0 <= i <= 25 * 16000 for i in (a, b))
    ):
        return None, "invalid_record"
    return (b - a) / 16000, "measured"


def quantile(values, q):
    if not values:
        return ""
    ranked = sorted(values)
    at = q * (len(ranked) - 1)
    left = math.floor(at)
    return f"{ranked[left] + (at - left) * (ranked[math.ceil(at)] - ranked[left]):.4f}"


def report(data, stream):
    if data.get("version") != "interleaved-eval/1" or not isinstance(
        data.get("blocks"), list
    ):
        raise ValueError("expected an interleaved-eval/1 report with blocks")
    writer = csv.writer(stream, delimiter="\t", lineterminator="\n")
    writer.writerow(
        [
            "block",
            "pair",
            "arm",
            "scene",
            "i",
            "role",
            "outcome",
            "proxy_s",
            "acoustic",
            "reason",
        ]
    )
    counts = defaultdict(Counter)
    values = defaultdict(list)
    for block in data["blocks"]:
        arm = block["arm"]
        rows = block.get("evaluation", {}).get("lines")
        if not isinstance(rows, list):
            raise TypeError(f"missing evaluation.lines in block {block.get('block')}")
        counts[arm]["blocks"] += 1
        for row in rows:
            seconds, reason = latency(row.get("acoustic"))
            if (
                row.get("outcome") in (None, "unknown", "ambiguous")
                and reason != "invalid_record"
            ):
                seconds, reason = None, "unattributed"
            elif row.get("outcome") != "answered" and reason != "invalid_record":
                seconds, reason = None, "ineligible_turn"
            if seconds is not None:
                values[arm].append(seconds)
                counts[arm]["overlap"] += seconds < 0
            counts[arm][reason] += 1
            writer.writerow(
                [
                    block["block"],
                    block["pair"],
                    arm,
                    row["scene"],
                    row["i"],
                    row["role"],
                    row["outcome"],
                    row.get("latency_s"),
                    "" if seconds is None else f"{seconds:.4f}",
                    reason,
                ]
            )
    writer.writerow([])
    writer.writerow(
        [
            "arm",
            "blocks",
            "measured",
            "unknown",
            "excluded",
            "negative_overlap",
            "p50_s",
            "p90_s",
        ]
    )
    for arm, tally in counts.items():
        unknown = sum(
            n
            for reason, n in tally.items()
            if reason not in {"blocks", "overlap", "measured", "ineligible_turn"}
        )
        writer.writerow(
            [
                arm,
                tally["blocks"],
                len(values[arm]),
                unknown,
                tally["ineligible_turn"],
                tally["overlap"],
                quantile(values[arm], 0.5),
                quantile(values[arm], 0.9),
            ]
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("interleave_json", type=Path)
    args = parser.parse_args()
    report(json.loads(args.interleave_json.read_text()), sys.stdout)
