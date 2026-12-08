"""Compare one private interim at End with one that covers the last detected speech."""

import json
import math
from itertools import product
from pathlib import Path

HERE = Path(__file__).resolve().parent


def lines(name):
    return [json.loads(line) for line in (HERE / name).read_text().splitlines()]


def ranks(values):
    seq = sorted(values)
    return [seq[math.ceil(q * len(seq)) - 1] for q in (0.5, 0.9)]


def unique(rows, fields):
    out = {tuple(row[k] for k in fields): row for row in rows}
    if len(out) != len(rows):
        raise ValueError(f"duplicate identity for {fields}")
    return out


def report():
    readings = unique(lines("end-readiness.jsonl"), ["play", "voice"])
    finals = unique(lines("recognized-engine.jsonl"), ["play", "input", "order"])
    rows = unique(
        lines("late-interim-engine.jsonl"), ["play", "voice", "order", "clock", "arm"]
    )
    grades = {}
    for name in ("recognized-quality.json", "late-interim-quality.json"):
        for row in json.loads((HERE / name).read_text()):
            key = row["request"], tuple(row["spoken"])
            if key in grades:
                raise ValueError("duplicate judgment")
            passed = all(row[j]["full"] == "pass" for j in ("claude", "codex"))
            direct = all(row[j]["opening"] == "direct" for j in ("claude", "codex"))
            grades[key] = passed, passed and direct

    plays = sorted({play for play, _ in readings})
    groups = list(
        product(("Samantha", "Daniel"), ("ascending", "descending"), ("host", "s0"))
    )
    arms = ("at_end", "covered_or_late")
    if len(plays) != 22 or rows.keys() != {
        (p, *g, arm) for p in plays for g in groups for arm in arms
    }:
        raise ValueError("unexpected or missing replay case")
    result = []
    for voice, order, clock in groups:
        for arm in arms:
            times, savings, paired, exact_times = [], [], [], []
            passed = direct = fast = fast_pass = fast_direct = changed = kept = (
                extras
            ) = 0
            gained, lost = [], []
            for p in plays:
                r = rows[p, voice, order, clock, arm]
                baseline = rows[p, voice, order, clock, "at_end"]
                final = finals[p, voice, order]
                src = readings[p, voice]
                reference = final[
                    ("field" if clock == "s0" else "host") + "_stt_packet_ms"
                ]
                if r["off_ms"] != reference or r["same_pieces"] != (
                    r["pieces"] == final["pieces"]
                ):
                    raise ValueError("ordinary arm differs from frozen ordinary result")
                if r["reused"] != (r["early_chats"] == r["chats"] == 1) or (
                    not r["reused"] and not r["same_pieces"]
                ):
                    raise ValueError("invalid discard or reuse")
                ordinary_pass, _ = grades[src["script"], tuple(final["pieces"])]
                ok, opening = grades[src["script"], tuple(r["pieces"])]
                if ordinary_pass != ok:
                    (gained if ok else lost).append(p)
                passed += ok
                direct += opening
                kept += r["reused"]
                changed += not r["same_pieces"]
                extras += r["chats"] - 1
                if reference is None:
                    if r["on_ms"] is not None:
                        raise ValueError("unfitted clock credited")
                    continue
                offset = final["reference_to_endpoint_ms"] - final["detector_quiet_ms"]
                t = r["on_ms"] + offset
                times.append(t)
                savings.append(reference - r["on_ms"])
                paired.append(baseline["on_ms"] - r["on_ms"])
                exact = (
                    r["reused"]
                    and src["attempts"][r["attempt"]]["text"] == src["final"]
                )
                exact_times.append((r["on_ms"] if exact else reference) + offset)
                fast += t <= 1500
                fast_pass += t <= 1500 and ok
                fast_direct += t <= 1500 and opening
            result.append(
                {
                    "voice": voice,
                    "order": order,
                    "clock": clock,
                    "arm": arm,
                    "n": len(plays),
                    "timed": len(times),
                    "played_to_packet_ms": ranks(times),
                    "paired_saved_vs_ordinary_ms": ranks(savings),
                    "paired_saved_vs_at_end_ms": ranks(paired),
                    "full_pass": passed,
                    "direct_pass": direct,
                    "gained_full_pass": gained,
                    "lost_full_pass": lost,
                    "changed_pieces": changed,
                    "reused": kept,
                    "extra_chats": extras,
                    "within_1500": fast,
                    "pass_within_1500": fast_pass,
                    "direct_pass_within_1500": fast_direct,
                    "projected_exact_transcript_packet_ms": ranks(exact_times),
                }
            )
    return result


if __name__ == "__main__":
    print(json.dumps(report(), indent=2))
