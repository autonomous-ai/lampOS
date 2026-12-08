"""Report same-reply first-phrase reductions needed to cross 1,500 ms."""

import json
import math
import sys
from pathlib import Path

TARGET = 1_500_000


def keyed(rows):
    out = {(r["play"], r["request"], r["verdict_seq"]): r for r in rows}
    if len(out) != len(rows):
        raise ValueError("duplicate verdict")
    return out


def times(ledger, phrases):
    if ledger["segment"] != "s0" or phrases["segment"] != "s0":
        raise ValueError("expected s0")
    by_key = keyed(ledger["replies"])
    output = keyed(phrases["rows"])
    if by_key.keys() != output.keys():
        raise ValueError("different verdicts")
    groups = {
        name: []
        for name in (
            "decision_to_packet",
            "detector_to_packet",
            "reference_to_packet",
            "sound_to_sound",
            "strict_sound_to_sound",
        )
    }
    for key, row in by_key.items():
        phrase = output[key]
        if row["receipt"] != "complete_question" or phrase["reason"] != "observed":
            continue
        marks = row["marks_us"]
        start, first, packet = (
            marks["endpoint"],
            phrase["first_output_phrase_us"],
            marks["answer_packet"],
        )
        span = first - start
        tail = packet - first
        if (
            min(span, tail) < 0
            or span != phrase["decision_to_phrase_us"]
            or tail != phrase["phrase_to_packet_us"]
        ):
            raise ValueError("inconsistent phrase timing")

        def add(group, total):
            groups[group].append((row["play"], total, span))

        add("decision_to_packet", span + tail)
        for group, duration in (
            ("detector_to_packet", row["detector_quiet_ms"]),
            ("reference_to_packet", row["reference_to_endpoint_ms"]),
        ):
            if duration is not None and row["cue_status"] == "reported_absent":
                add(group, duration * 1000 + span + tail)
        if row["reason"] == "measured":
            total = marks["heard"] - marks["last_input"]
            if abs(total / 1000 - row["total_ms"]) > 0.001:
                raise ValueError("inconsistent room timing")
            if not marks["last_input"] <= start <= first <= packet <= marks["heard"]:
                raise ValueError("phrase overlaps another measured stage")
            add("sound_to_sound", total)
            if row["qualified"]:
                add("strict_sound_to_sound", total)
    return groups


def rank(values, q):
    return sorted(values)[math.ceil(len(values) * q) - 1] if values else None


def budget(rows):
    # Saturate the achievable reduction separately for each play.
    crossing = sorted(
        max(0, total - TARGET) for _, total, span in rows if total - span <= TARGET
    )
    median_rank = math.ceil(len(rows) / 2)
    cut = crossing[median_rank - 1] if 0 < median_rank <= len(crossing) else None
    if cut is not None:

        def hits(us):
            return sum(total - min(span, us) <= TARGET for _, total, span in rows)

        assert hits(cut) >= median_rank
        assert cut == 0 or hits(cut - 1) < median_rank
    return {
        "rows": len(rows),
        "baseline_within": sum(t <= TARGET for _, t, _ in rows),
        "baseline_p50_us": rank([t for _, t, _ in rows], 0.5),
        "baseline_p90_us": rank([t for _, t, _ in rows], 0.9),
        "could_cross": len(crossing),
        "minimum_uniform_cut_us": cut,
        "if_phrase_instant_p50_us": rank([t - s for _, t, s in rows], 0.5),
        "if_phrase_instant_p90_us": rank([t - s for _, t, s in rows], 0.9),
    }


if __name__ == "__main__":
    reports = [json.loads(Path(p).read_text()) for p in sys.argv[1:]]
    print(json.dumps({k: budget(v) for k, v in times(*reports).items()}, indent=2))
