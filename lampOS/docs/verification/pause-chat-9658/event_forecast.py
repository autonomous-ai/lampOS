"""Transfer measured host packet differences onto the observed s0 speaker intervals."""

import argparse
import csv
import json
from collections import defaultdict
from pathlib import Path
from statistics import median

from end_packet_report import raw
from replay import HERE, HOLDER_SHA, rows
from report import percentile, piece_key
from rank_friday import indexed, inputs, trials

EVENT_SHA = "54f2921c0ef632d94c24ceb8a43b60b5e22525c01fb7dd4309532374f0a6c3b4"


def projection(events, holder):
    index = raw(
        events.with_name("question-plays.tsv"),
        "1ec7cbb7cdd406c3bae8f0dd1ed5cba26184c73141d6c11a8450be46e2a403ac",
    )
    eligible = {
        int(r["play"])
        for r in csv.DictReader(index.decode().splitlines(), delimiter="\t")
    }
    result = json.loads(raw(events, EVENT_SHA))
    ledger = json.loads(raw(holder, HOLDER_SHA))["replies"]
    if result["joined_sha256"] != HOLDER_SHA:
        raise ValueError("event export uses a different joined ledger")
    field = indexed(trials("field"))
    by_play = {r["play"]: r for r in result["rows"]}
    h = {r["play"]: r for r in ledger}
    questions = {
        (r["voice"], r["play"]): r["question"] for r in rows(HERE / "speech.jsonl")
    }
    grades = {
        (r["question"], piece_key(r["pieces"])): r
        for r in json.loads((HERE / "quality.json").read_bytes())
    }
    for profile in (
        "field",
        "http-tail119",
        "http-tail112",
        "http-tail112-synthesis150",
        "half-synthesis",
        "half-synthesis-http119",
        "synthesis-minus150",
    ):
        groups = defaultdict(list)
        variant = indexed(trials(profile))
        if variant.keys() != field.keys():
            raise ValueError("incomplete replay")
        for key, v in variant.items():
            voice, order, n = key
            base = field[key]
            r = by_play[n]
            j = h[n]
            if v["spoken"] != base["spoken"] or v["requests"] != base["requests"]:
                raise ValueError("reply changed in clock-only substitution")
            if (
                n not in eligible
                or j["receipt"] != "complete_question"
                or j["cue_status"] != "reported_absent"
                or j["reference_to_endpoint_ms"] is None
            ):
                continue
            if (r["request"], r["verdict_seq"]) != (j["request"], j["verdict_seq"]):
                raise ValueError("bad event attribution")
            delta = v["packet_ms"][1] - base["packet_ms"][0]
            grade = grades[questions[voice, n], piece_key(v["spoken"])]
            groups[voice, order].append(
                (
                    r["reference_to_answer_start_ms"] + delta,
                    all(grade[name]["full"] == "pass" for name in ("Claude", "Codex")),
                )
            )
        for (voice, order), group in sorted(groups.items()):
            if len(group) != 17 or len(groups) != 4:
                raise ValueError("unexpected eligible cohort")
            ts = [t for t, _ in group]
            yield dict(
                profile=profile,
                voice=voice,
                order=order,
                n=len(ts),
                median_ms=round(median(ts), 3),
                p50_ms=round(percentile(ts, 0.5), 3),
                p90_ms=round(percentile(ts, 0.9), 3),
                timely=sum(t <= 2200 for t in ts),
                both_judges_pass=sum(p for _, p in group),
                timely_and_both_pass=sum(t <= 2200 and p for t, p in group),
            )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("events", type=Path)
    parser.add_argument("holder", type=Path)
    emit = parser.add_mutually_exclusive_group()
    emit.add_argument("--emit-combined", metavar="PINNED_CADENCE", type=Path)
    emit.add_argument("--emit-synthesis-minus150", metavar="PINNED_CADENCE", type=Path)
    emit.add_argument("--emit-http-tail112", metavar="PINNED_CADENCE", type=Path)
    emit.add_argument("--emit-http-tail112-synthesis150", metavar="PINNED_CADENCE", type=Path)
    args = parser.parse_args()
    if args.emit_http_tail112 or args.emit_http_tail112_synthesis150:
        cadence = args.emit_http_tail112 or args.emit_http_tail112_synthesis150
        for row in inputs(cadence, args.holder, "field"):
            row["first_ms"] = max(0, row["first_ms"] - 112)
            if args.emit_http_tail112_synthesis150:
                row["synthesis_us"] = max(0, row["synthesis_us"] - 150_000)
            print(json.dumps(row, separators=(",", ":")))
    elif args.emit_combined:
        for row in inputs(args.emit_combined, args.holder, "half-synthesis"):
            row["first_ms"] = max(0, row["first_ms"] - 119)
            print(json.dumps(row, separators=(",", ":")))
    elif args.emit_synthesis_minus150:
        for row in inputs(args.emit_synthesis_minus150, args.holder, "field"):
            row["synthesis_us"] = max(0, row["synthesis_us"] - 150_000)
            print(json.dumps(row, separators=(",", ":")))
    else:
        for r in projection(args.events, args.holder):
            print(json.dumps(r, separators=(",", ":")))
