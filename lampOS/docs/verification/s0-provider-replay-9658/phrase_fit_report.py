"""Summarize the two-boundary replay, preserving coverage and answer order."""

import argparse
import json
from collections import Counter
from pathlib import Path


def ranks(ms):
    values = sorted(ms)
    return {
        "n": len(values),
        "p50": values[(len(values) - 1) // 2] if values else None,
        "p90": values[(9 * len(values) - 1) // 10] if values else None,
    }


def report(rows):
    by_id = {(r["order"], r["play"]): r for r in rows}
    expected = {
        r["play"]
        for r in json.loads(
            Path(__file__).with_name("matched-questions.json").read_text()
        )
        if r.get("arrival_ms") == 500 and r.get("off_ms") is not None
    }
    if len(by_id) != len(rows) or set(by_id) != {
        (order, p) for order in ("ascending", "descending") for p in expected
    }:
        raise ValueError("missing, duplicate or unexpected played question")
    out = {}
    for order in ("ascending", "descending"):
        cases = [by_id[order, p] for p in sorted(expected)]
        fitted = [r for r in cases if "excluded" not in r]
        summary = {}
        for name, selected in (
            ("all_fitted", fitted),
            ("complete_question", [r for r in fitted if r["complete_question"]]),
            (
                "same_answer_prior_passes",
                [r for r in fitted if r["same_pieces"] and r["prior_judges_pass"]],
            ),
            (
                "complete_and_prior_passes",
                [
                    r
                    for r in fitted
                    if r["complete_question"]
                    and r["same_pieces"]
                    and r["prior_judges_pass"]
                ],
            ),
        ):
            group = {}
            for k in (
                "field_packet_ms",
                "fitted_packet_ms",
                "remove_hold_only_packet_ms",
                "local_keep_hold_packet_ms",
                "local_packet_ms",
            ):
                values = [r[k] for r in selected]
                group[k] = {
                    **ranks(values),
                    "within_1500": sum(v <= 1500 for v in values),
                }
                reference = [
                    r["reference_to_endpoint_ms"] - r["detector_quiet_ms"] + r[k]
                    for r in selected
                    if r["reference_to_endpoint_ms"] is not None
                ]
                group[k]["played_reference_to_packet_ms"] = {
                    **ranks(reference),
                    "within_1500": sum(v <= 1500 for v in reference),
                }
            group["previous_phrase_early_ms"] = ranks(
                r["field_phrase_ms"] - r["previous_phrase_ms"] for r in selected
            )
            group["previous_packet_error_ms"] = ranks(
                abs(r["field_packet_ms"] - r["previous_packet_ms"]) for r in selected
            )
            group["fitted_packet_max_error_ms"] = max(
                (abs(r["field_packet_ms"] - r["fitted_packet_ms"]) for r in selected),
                default=None,
            )
            summary[name] = group
        out[order] = {
            "excluded": dict(Counter(r["excluded"] for r in cases if "excluded" in r)),
            "groups": summary,
        }
    return out


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("rows", type=Path)
    a = p.parse_args()
    print(
        json.dumps(
            report([json.loads(l) for l in a.rows.read_text().splitlines()]), indent=2
        )
    )
