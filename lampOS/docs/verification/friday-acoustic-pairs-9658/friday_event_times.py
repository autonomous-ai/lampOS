"""Time each Friday question in its observed arm, retaining the scheduled denominator."""

import argparse
import hashlib
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from event_questions import (
    QUESTIONS,
    REFERENCE_SHA,
    TOPICS,
    measure,
    ms,
    pinned_table,
    read_plays,
    stats,
)
from whole_answer import native_groups, number, strict_json

ORDER = "444a3be90a4daba811d4f47ddeec741a97ce8c0f4fbd3f7ee56b4ddd89f0a4ed"


def load_block(kit, receipt_path):
    receipt = strict_json(receipt_path.read_bytes())
    descriptor = receipt["room"]
    raw = (receipt_path.parent / descriptor["file"]).read_bytes()
    if hashlib.sha256(raw).hexdigest() != descriptor["sha256"]:
        raise ValueError("room export differs from execution receipt")
    room = strict_json(raw)
    plays = read_plays(kit / "plays-s0.tsv")
    if (room["segment"], room["scorer"], number(room["played"])) != (
        "s0",
        "5657c4f81",
        len(plays),
    ):
        raise ValueError("wrong recording")
    execution = {number(r["local_play"]): r for r in receipt["plays"]}
    if len(execution) != len(receipt["plays"]) or execution.keys() != {
        p["n"] for p in plays
    }:
        raise ValueError("execution does not match played rows")
    groups, totals = native_groups(kit / "s0", plays, (*TOPICS, "voice/exchange"))
    native = {
        (h["boot"], h["seq"], b["request"], p["n"], p["clip"])
        for p, g in zip(plays, groups, strict=True)
        for h, b in g["voice/turn"]
        if b["verdict"] == "answered"
    }
    reported = [
        (
            r["boot"],
            number(r["verdict_seq"]),
            number(r["request"]),
            number(r["play"]),
            r["clip"],
        )
        for r in room["answered"]
        if r.get("play") is not None
    ]
    if len(set(reported)) != len(reported) or native != set(reported):
        raise ValueError("room and native verdict identities disagree")
    all_answers = set(totals["answer_identities"])
    outside = all_answers - {r[:3] for r in native}
    reported_outside = []
    for row in room["answered"]:
        if row.get("play") is None:
            if row.get("reason") != "outside_play_window" or row.get("clip") is not None:
                raise ValueError("invalid outside verdict attribution")
            reported_outside.append(
                (row["boot"], number(row["verdict_seq"]), number(row["request"]))
            )
    if len(outside) != len(reported_outside) or outside != set(reported_outside):
        raise ValueError("room and native outside verdict identities disagree")
    return plays, execution, groups, totals, room, native, outside


def primary_order():
    base = Path(__file__).resolve().parent
    raw = (base / "friday-order.json").read_bytes()
    if hashlib.sha256(raw).hexdigest() != ORDER:
        raise ValueError("wrong Friday schedule")
    return json.loads(raw)


def measure_blocks(blocks, plan):
    base = Path(__file__).resolve().parent
    ref = {
        int(r["n"]): (r["id"], int(r["last_word_ms"]))
        for r in pinned_table(base / "c-last-word-ms-400.tsv", REFERENCE_SHA)
    }
    questions = {
        int(r["play"]): r["clip"]
        for r in pinned_table(base / "question-plays.tsv", QUESTIONS)
    }
    results = {
        r["attempt"]: dict(
            attempt=r["attempt"],
            s0_play=r["s0_play"],
            planned_arm=r["arm"],
            eligible=r["s0_play"] in questions,
            status="unplayed",
        )
        for r in plan
    }
    attributed = set()
    requests = {}
    for kit, receipt in blocks:
        plays, executed, groups, totals, room, native, outside = load_block(kit, receipt)
        for boot, seq, req in outside | {row[:3] for row in native}:
            if requests.setdefault((boot, seq), req) != req:
                raise ValueError("native answer request differs between recordings")
        for boot, seq, req, n, clip in native:
            if (boot, seq) in attributed:
                raise ValueError("native answer attributed to more than one recording")
            attributed.add((boot, seq))
        measured_room = {
            r["play"]: r
            for r in room["answered"]
            if r.get("reason") == "measured" and r.get("play") is not None
        }
        record_block = set()
        previous = 0
        for p, g in zip(plays, groups, strict=True):
            e = executed[p["n"]]
            attempt = number(e["attempt"])
            if not 1 <= attempt <= len(plan) or attempt <= previous:
                raise ValueError("invalid or out-of-order Friday attempt")
            previous = attempt
            s = plan[attempt - 1]
            record_block.add((s["block"], s["arm"]))
            out = results[attempt]
            if (
                s["attempt"] != attempt
                or out["status"] != "unplayed"
                or s["clip"] != p["clip"]
                or e["clip"] != p["clip"]
                or e["arm"] not in (None, "on", "off")
                or ref[s["s0_play"]][0] != p["clip"]
                or len(record_block) != 1
            ):
                raise ValueError(
                    "execution identity or recording block differs from schedule"
                )
            row = measure(p, g, totals, out["eligible"])
            out.update(
                status="played",
                observed_arm=e["arm"],
                **{k: v for k, v in row.items() if k not in ("play", "eligible")},
            )
            if "answer_start_ms" in row:
                tail = ms(
                    p["mac_end"] - p["mac_start"] - ref[s["s0_play"]][1] * 1000000
                )
                out["last_voiced_to_answer_start_ms"] = round(
                    row["answer_start_ms"] + tail, 6
                )
                if p["n"] in measured_room:
                    r = measured_room[p["n"]]
                    out["room_ms"] = (
                        number(r["room_first_answer_us"])
                        - number(r["room_last_input_us"])
                    ) / 1000
                    out["event_minus_room_ms"] = round(
                        out["last_voiced_to_answer_start_ms"] - out["room_ms"], 6
                    )
    unattributed = [
        dict(boot=boot, verdict_seq=seq, request=requests[boot, seq])
        for boot, seq in sorted(requests.keys() - attributed)
    ]
    return dict(
        arms=arm_summary(list(results.values())), attempts=list(results.values()),
        all_answered_verdicts=len(requests),
        attributed_verdicts=len(attributed),
        outside_answered_verdicts=len(unattributed),
        unattributed=unattributed,
    )


def arm_summary(rows):
    arms = {}
    for arm in ("off", "on"):
        eligible = [
            r for r in rows if r["eligible"] and r["planned_arm"] == arm
        ]
        verified = [r for r in eligible if r.get("observed_arm") == arm]
        measured = [
            r for r in verified if r["whole"] and "last_voiced_to_answer_start_ms" in r
        ]
        arms[arm] = dict(
            scheduled_questions=len(eligible),
            verified_arm_plays=len(verified),
            answered_question_plays=sum(r["answered"] > 0 for r in verified),
            event=stats(r["last_voiced_to_answer_start_ms"] for r in measured),
            room_crosschecks=sum("room_ms" in r for r in measured),
            reaches_sample_minimum=len(measured) >= 30,
        )
    return arms


def run(blocks):
    return measure_blocks(blocks, primary_order())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--block",
        nargs=2,
        type=Path,
        metavar=("KIT", "RECEIPT"),
        action="append",
        required=True,
    )
    print(
        json.dumps(
            run(parser.parse_args().block), separators=(",", ":"), allow_nan=False
        )
    )
