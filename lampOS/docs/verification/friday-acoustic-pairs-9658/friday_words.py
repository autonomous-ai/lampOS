"""First-word timings for Friday's rotated cases, one segment per case.

Each case's segment is read as a one-play kit with the reviewed
`retained_word.anchor`, `collect` and `locate`, so the voice restart before every
case never joins two processes' records. Output is numeric only: per case the
reason code and, when aligned, the last voiced frame to the lamp's first word on
mic1; per arm the count, median and p90. Single-source, empty-room limits of
the reader apply unchanged.
"""

import argparse
import hashlib
import json
import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from friday_cases import ARMS, PAIRS, reference_tables
from friday_run import ORDER_SHA
from retained_word import REASON, TOPICS, anchor, collect, locate
from whole_answer import native_groups


def nearest(values, q):
    values = sorted(values)
    return values[math.ceil(q * len(values)) - 1] if values else None


def case_word(case, ledger, segment, eligible, last, reader):
    row = dict(attempt=case["attempt"], arm=case["arm"], clip=case["clip"])
    if not ledger or not ledger.get("played"):
        return dict(row, reason="not_played")
    clock = segment / "lamp_minus_mac_ns"
    mic = segment / "audio1/mic1_audio.jsonl"
    if not (segment / "bus").is_dir() or not clock.is_file() or not mic.is_file():
        return dict(row, reason="missing_segment")
    # The words the voice said and its exchange are kept only with a holder's
    # yes (they carry words); without them the first word is not read.
    if not all((segment / "bus" / f).is_file() for f in ("voice_said.jsonl", "voice_exchange.jsonl")):
        return dict(row, reason="no_word_topics")
    offset = int(clock.read_text().strip())
    start, end = ledger["play_start_ns"], ledger["play_end_ns"]
    play = dict(
        n=case["attempt"], clip=case["clip"], mac_start=start, mac_end=end, offset=offset,
        start=(start + offset) // 1000, end=(end + offset) // 1000, whole=True,
    )
    s0_play = case["s0_play"]
    ref_clip, last_ms = last.get(s0_play, (None, None))
    if ref_clip != case["clip"]:
        raise ValueError("last-word reference differs from the played clip")
    is_question = s0_play in eligible
    if is_question and (last_ms is None or last_ms * 1_000_000 > end - start):
        return dict(row, reason=REASON["bad_reference"])
    groups, totals = native_groups(segment, [play], (*TOPICS, "voice/exchange", "voice/said"))
    native, why, window = anchor(
        play, groups[0], totals, is_question, last_ms if is_question else 0, play["end"] + 25_000_001
    )
    row.update(eligible=native["eligible"], answered=native["answered"])
    if not window:
        return dict(row, reason=REASON[why])
    collect(mic, [window])
    why, at = locate(window, reader)
    row["reason"] = REASON[why]
    if at is not None:
        row["last_frame_to_mic_word_ms"] = round(
            (window.wall + at - window.mono - window.last_us) / 1000, 3
        )
    return row


def report(run, base, reader):
    raw = (base / "friday-three-order.json").read_bytes()
    if hashlib.sha256(raw).hexdigest() != ORDER_SHA:
        raise ValueError("wrong frozen order")
    order = json.loads(raw)
    ledger = {}
    for line in (run / "ledger.jsonl").read_text().splitlines():
        r = json.loads(line)
        if r["attempt"] in ledger:
            raise ValueError("duplicate ledger attempt")
        ledger[r["attempt"]] = r
    if set(ledger) != {c["attempt"] for c in order} or any(
        (ledger[c["attempt"]]["arm"], ledger[c["attempt"]]["clip"]) != (c["arm"], c["clip"])
        for c in order
    ):
        raise ValueError("ledger differs from the frozen order")
    eligible, last = reference_tables(base)
    rows = [
        case_word(c, ledger[c["attempt"]], run / "segments" / f"{c['attempt']:03d}", eligible, last, reader)
        for c in order
    ]
    timed = [r for r in rows if r.get("last_frame_to_mic_word_ms") is not None]
    arms = {}
    for arm in ARMS:
        values = [r["last_frame_to_mic_word_ms"] for r in timed if r["arm"] == arm]
        reasons = {}
        for r in rows:
            if r["arm"] == arm and r.get("eligible"):
                reasons[str(r["reason"])] = reasons.get(str(r["reason"]), 0) + 1
        arms[arm] = dict(
            timed=len(values), p50_ms=nearest(values, 0.5), p90_ms=nearest(values, 0.9),
            within_2200=sum(v <= 2200 for v in values), at_least_30=len(values) >= 30,
            reasons=reasons,
        )
    by_clip = {}
    for r in timed:
        by_clip.setdefault(r["clip"], {})[r["arm"]] = r["last_frame_to_mic_word_ms"]
    paired = {}
    for a, b in PAIRS:
        diffs = [v[a] - v[b] for v in by_clip.values() if a in v and b in v]
        paired[f"{a}_minus_{b}"] = dict(clips=len(diffs), p50_ms=nearest(diffs, 0.5), p90_ms=nearest(diffs, 0.9))
    return dict(order_sha256=ORDER_SHA, arms=arms, paired_saving=paired, rows=rows)


if __name__ == "__main__":
    from independent_word import Reader

    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("run", type=Path)
    p.add_argument("vosk_model", type=Path)
    a = p.parse_args()
    result = report(a.run, Path(__file__).resolve().parent, Reader(a.vosk_model))
    print(json.dumps(result, separators=(",", ":"), allow_nan=False))
