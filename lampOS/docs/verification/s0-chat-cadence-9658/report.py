"""Summarize #9834's socket replay and the matched s0 verdict spacings."""

import argparse
import hashlib
import json
import math
from collections import defaultdict
from itertools import pairwise, product
from pathlib import Path


def pct(values, q):
    return sorted(values)[math.ceil(len(values) * q) - 1]


def socket_results(rows):
    trials = defaultdict(list)
    expected = set(
        product((2_000, 24_000, 31_800, 91_100), (False, True), (False, True), range(3))
    )
    for row in rows:
        gap, warm, tail, repeat = (
            row[k] for k in ("gap_ms", "warm_enabled", "tail_enabled", "repetition")
        )
        expected.remove((gap, warm, tail, repeat))
        get, previous, used = (
            row[k]
            for k in ("models_get", "used_previous_chat_socket", "used_warm_socket")
        )
        if (used is None) != (not get) or row["paid_new_socket_cost"] != (
            not previous and not used
        ):
            raise ValueError("inconsistent GET or POST socket identity")
        trials[gap, warm, tail].append(row)
    if expected:
        raise ValueError("incomplete replay")
    print(
        "| Idle ms | Speech-start warm | Tail drain | Trials | GETs | Previous POST socket | GET socket | New socket at POST | First content p50 / p90 ms |"
    )
    print("|---:|---|---|---:|---:|---:|---:|---:|---:|")
    for (gap, warm, tail), group in sorted(trials.items()):
        first = [r["first_content_us"] / 1000 for r in group]
        counts = [
            sum(r[k] is True for r in group)
            for k in (
                "models_get",
                "used_previous_chat_socket",
                "used_warm_socket",
                "paid_new_socket_cost",
            )
        ]
        cells = [
            f"{gap:,}",
            "on" if warm else "off",
            "on" if tail else "off",
            str(len(group)),
            *map(str, counts),
            f"{pct(first, 0.5):.1f} / {pct(first, 0.9):.1f}",
        ]
        print("| " + " | ".join(cells) + " |")


def field(timeline):
    raw = (timeline / "s0-prefix.json").read_bytes()
    verdicts = json.loads((timeline / "s0-verdict-stage.json").read_bytes())
    if hashlib.sha256(raw).hexdigest() != verdicts["joined_sha256"]:
        raise ValueError("different joined ledger")

    def key(r):
        return (r["play"], r["request"], r["verdict_seq"])

    ledger = json.loads(raw)["replies"]
    by_key = {key(r): r for r in ledger}
    observed = sorted(
        (r for r in verdicts["rows"] if r["reason"] == "observed"),
        key=lambda r: r["verdict_at_us"],
    )
    gaps = []
    for a, b in pairwise(observed):
        p, q = by_key[key(a)], by_key[key(b)]
        if (
            a["request"] + 1 == b["request"]
            and a["verdict_seq"] + 1 == b["verdict_seq"]
            and p["boot"] == q["boot"]
            and p["session"]
            and p["session"] == q["session"]
        ):
            gaps.append((b["verdict_at_us"] - a["verdict_at_us"]) / 1e6)
    print(
        f"Verdict spacings, seconds: n={len(gaps)}, min={min(gaps):.3f}, p50={pct(gaps, 0.5):.3f}, p90={pct(gaps, 0.9):.3f}, max={max(gaps):.3f}"
    )
    for complete in (False, True):
        pairs = []
        for v in observed:
            r = by_key[key(v)]
            if complete and r["receipt"] != "complete_question":
                continue
            m = r["marks_us"]
            span = (m["answer_packet"] - m["endpoint"]) / 1000
            pairs.append((span, span - 129 * v["listed_calls"]))
        before, after = zip(*pairs, strict=True)
        print(
            f"Decision to packet, complete_only={complete}, n={len(pairs)}, baseline p50/p90={pct(before, 0.5):.3f}/{pct(before, 0.9):.3f} ms, 129 ms credit per listed call={pct(after, 0.5):.3f}/{pct(after, 0.9):.3f} ms"
        )

    reference = []
    for v in observed:
        row = by_key[key(v)]
        to_end = row["reference_to_endpoint_ms"]
        if (
            row["receipt"] == "complete_question"
            and row["cue_status"] == "reported_absent"
            and to_end is not None
        ):
            marks = row["marks_us"]
            reference.append(
                to_end + (marks["answer_packet"] - marks["endpoint"]) / 1000
            )
    credited = [total - 129 for total in reference]
    print(
        f"Played last word to first packet, complete cue-free, n={len(reference)}, baseline p50/p90={pct(reference, 0.5):.3f}/{pct(reference, 0.9):.3f} ms, 129 ms credit on every request={pct(credited, 0.5):.3f}/{pct(credited, 0.9):.3f} ms, within 1500={sum(t <= 1500 for t in credited)}"
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("timeline", type=Path)
    parser.add_argument(
        "--rows", type=Path, default=Path(__file__).with_name("s0-cadence.jsonl")
    )
    args = parser.parse_args()
    field(args.timeline)
    socket_results([json.loads(line) for line in args.rows.read_text().splitlines()])
