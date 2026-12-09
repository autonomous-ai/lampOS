"""Reconcile a completed stage replay with the frozen question, reply and grade per play."""

import argparse
import csv
import io
import json
from collections import defaultdict
from pathlib import Path

from end_packet_report import raw
from replay import HERE, HOLDER_SHA
from report import pair, piece_key

EVENT_SHA = "1ec7cbb7cdd406c3bae8f0dd1ed5cba26184c73141d6c11a8450be46e2a403ac"
REPLY_SHA = "e334a4d689068a04f02e0d783246f0fdaa88646a646e884539823945c37e1acb"


def key(row):
    return row["voice"], row["order"], row["play"]


def summarize(log, holder, questions, series=None):
    prefix = f"REGION_{series} " if series is not None else "VERDICT_PHRASE "
    lines = log.read_text().splitlines()
    if sum("test result: ok. 1 passed" in line for line in lines) != 1:
        raise ValueError("requires a completed paired replay")
    baseline = {
        key(r): r
        for r in map(
            json.loads, raw(HERE / "end-packet-rows.jsonl", REPLY_SHA).splitlines()
        )
    }
    speech = raw(
        HERE / "speech.jsonl",
        "5063a744cc0300d67347d6b91193b7ee352fe79098321b11a186d45784c1e247",
    )
    inputs = {
        (r["play"], r["voice"]): r["question"]
        for r in map(json.loads, speech.splitlines())
    }
    quality = raw(
        HERE / "quality.json",
        "db87ce395397b5d17a3e88fd729d53d7403aba6963eb3ba31270517429392daa",
    )
    grades = {(r["question"], piece_key(r["pieces"])): r for r in json.loads(quality)}
    ordered = {
        int(r["play"])
        for r in csv.DictReader(
            io.StringIO(raw(questions, EVENT_SHA).decode()), delimiter="\t"
        )
    }
    eligible = {
        r["play"]
        for r in json.loads(raw(holder, HOLDER_SHA))["replies"]
        if r["play"] in ordered
        and r["receipt"] == "complete_question"
        and r["cue_status"] == "reported_absent"
        and r["reference_to_endpoint_ms"] is not None
    }
    groups = defaultdict(list)
    for line in lines:
        if not line.startswith(prefix):
            continue
        r = json.loads(line.removeprefix(prefix))
        voice, order, play = key(r)
        original = baseline.pop(key(r))
        if (
            r["spoken"] != original["spoken"]
            or r["requests"][0] != original["requests"][1]
        ):
            raise ValueError("control differs from frozen End-only")
        grade = grades[inputs[play, voice], piece_key(r["spoken"])]
        marks = r["stage_us"]
        if len(marks) != 2 or any(type(n) is not int or n < 0 for n in marks):
            raise ValueError("invalid stage measurement")
        full = all(grade[j]["full"] == "pass" for j in ("Claude", "Codex"))
        for cohort in ("all", "eligible") if play in eligible else ("all",):
            groups[voice, order, cohort].append((marks, r["requests"], full))
    if baseline or len(groups) != 8:
        raise ValueError("missing pairs")
    for (voice, order, cohort), group in sorted(groups.items()):
        if len(group) != (21 if cohort == "all" else 17):
            raise ValueError("incorrect group size")
        off, on = zip(*(marks for marks, _, _ in group), strict=True)
        saved = [a - b for a, b in zip(off, on, strict=True)]

        def milliseconds(values):
            return [round(v / 1000, 1) for v in pair(values)]

        yield {
            "voice": voice,
            "order": order,
            "cohort": cohort,
            "pairs": len(group),
            "end_only_ms": milliseconds(off),
            "candidate_ms": milliseconds(on),
            "saving_ms": milliseconds(saved),
            "requests": [sum(r[1][arm] for r in group) for arm in (0, 1)],
            "both_judges_pass": sum(r[2] for r in group),
        }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("log", "holder", "questions"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--series", type=int, choices=(306, 401))
    for row in summarize(**vars(parser.parse_args())):
        print(json.dumps(row, separators=(",", ":")))
