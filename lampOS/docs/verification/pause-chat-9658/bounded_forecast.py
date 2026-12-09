"""Project a paired VERDICT_PHRASE replay onto the observed s0 speaker events.

Each eligible play keeps its field End-only projection from `event_forecast.py`
and adds the candidate-minus-control packet difference measured in the same
paired replay, so both arms of a pair share one engine run.
"""

import argparse
import csv
import json
from collections import defaultdict
from pathlib import Path

from end_packet_report import raw
from event_forecast import EVENT_SHA
from rank_friday import indexed, trials
from replay import HERE, HOLDER_SHA, rows
from report import percentile, piece_key


def replay(log):
    lines = log.read_text().splitlines()
    if sum("test result: ok. 1 passed" in s for s in lines) != 1:
        raise ValueError("requires a completed paired replay")
    return [
        json.loads(s.removeprefix("VERDICT_PHRASE "))
        for s in lines
        if s.startswith("VERDICT_PHRASE ")
    ]


def project(events, holder, log):
    index = raw(
        events.with_name("question-plays.tsv"),
        "1ec7cbb7cdd406c3bae8f0dd1ed5cba26184c73141d6c11a8450be46e2a403ac",
    )
    eligible = {int(r["play"]) for r in csv.DictReader(index.decode().splitlines(), delimiter="\t")}
    result = json.loads(raw(events, EVENT_SHA))
    by_play = {r["play"]: r for r in result["rows"]}
    h = {r["play"]: r for r in json.loads(raw(holder, HOLDER_SHA))["replies"]}
    field = indexed(trials("field"))
    variant = indexed(replay(log))
    if variant.keys() != field.keys():
        raise ValueError("incomplete replay")
    questions = {(r["voice"], r["play"]): r["question"] for r in rows(HERE / "speech.jsonl")}
    grades = {
        (r["question"], piece_key(r["pieces"])): r
        for r in json.loads((HERE / "quality.json").read_bytes())
    }
    groups = defaultdict(list)
    for key, v in variant.items():
        voice, order, n = key
        base, r, j = field[key], by_play[n], h[n]
        if v["spoken"] != base["spoken"]:
            raise ValueError("reply changed")
        if (
            n not in eligible
            or j["receipt"] != "complete_question"
            or j["cue_status"] != "reported_absent"
            or j["reference_to_endpoint_ms"] is None
        ):
            continue
        if (r["request"], r["verdict_seq"]) != (j["request"], j["verdict_seq"]):
            raise ValueError("bad event attribution")
        end_only = r["reference_to_answer_start_ms"] + base["packet_ms"][1] - base["packet_ms"][0]
        t = end_only + v["packet_ms"][1] - v["packet_ms"][0]
        grade = grades[questions[voice, n], piece_key(v["spoken"])]
        full = all(grade[x]["full"] == "pass" for x in ("Claude", "Codex"))
        groups[voice, order].append((t, full, v["requests"]))
    for (voice, order), group in sorted(groups.items()):
        if len(group) != 17 or len(groups) != 4:
            raise ValueError("unexpected eligible cohort")
        ts = [t for t, _, _ in group]
        yield dict(
            voice=voice,
            order=order,
            n=len(ts),
            p50_ms=round(percentile(ts, 0.5), 3),
            p90_ms=round(percentile(ts, 0.9), 3),
            timely=sum(t <= 2200 for t in ts),
            both_judges_pass=sum(p for _, p, _ in group),
            timely_and_both_pass=sum(t <= 2200 and p for t, p, _ in group),
            requests=[sum(q[i] for _, _, q in group) for i in (0, 1)],
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("events", "holder", "log"):
        parser.add_argument(name, type=Path)
    for row in project(**vars(parser.parse_args())):
        print(json.dumps(row, separators=(",", ":")))
