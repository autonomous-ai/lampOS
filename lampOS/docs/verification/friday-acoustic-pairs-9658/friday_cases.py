"""Time Friday's rotated cases by arm, each from its own segment.

`friday_run.py` restarts the voice before every case, so each case has its own
publisher boot and request numbering. Reading all cases as one recording would
mark every boundary incomplete and merge equal request numbers across cases.
Each case is therefore read as a one-play kit: its segment's `bus/` topics,
its ledger play times and its segment's `lamp_minus_mac_ns`. The reviewed
`native_groups` and `event_questions.measure` then apply unchanged.

The timed measure is the first positive answer playout from the played
question's last voiced frame (the c baseline's 3.23 s definition). Speaker
events are not first words: the independent word reader reports those separately.
"""

import argparse
import hashlib
import json
import math
import sys
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from event_playout import delta_ns, pick_output
from event_questions import QUESTIONS, REFERENCE_SHA, TOPICS, measure, ms, pinned_table, stats
from friday_run import ORDER_SHA
from whole_answer import native_groups

ARMS = ("off", "end", "pause")
PAIRS = (("off", "end"), ("off", "pause"), ("end", "pause"))


def nearest(values, q):
    values = sorted(values)
    return values[math.ceil(q * len(values)) - 1] if values else None


def reference_tables(base):
    eligible = {int(r["play"]): r["clip"] for r in pinned_table(base / "question-plays.tsv", QUESTIONS)}
    last = {}
    for r in pinned_table(base / "c-last-word-ms-400.tsv", REFERENCE_SHA):
        value = r["last_word_ms"]
        last[int(r["n"])] = r["id"], None if value in ("-", "") else int(value)
    return eligible, last


def first_sound(play, group, totals, eligible):
    """Without `voice/exchange` in a segment (a recorder that keeps no topic
    carrying words): the answered request's first positive playout through
    the reviewed `pick_output`, no cue reported, so a cue counts as the first
    reply sound. The row says so (`measure`)."""
    verdicts = group["voice/turn"]
    answers = [(h, b) for h, b in verdicts if b["verdict"] == "answered"]
    row = dict(play=play["n"], eligible=eligible, whole=play["whole"], verdicts=len(verdicts),
               answered=len(answers), measure="first_sound_cue_included")
    if not answers:
        return dict(row, basis="no_answer")
    if len(verdicts) != 1:
        return dict(row, basis="multiple_verdicts")
    header, verdict = answers[0]
    joined = dict(request=verdict["request"], session=None, cue_status="reported_absent", route_offsets_ms={})
    basis, _, answer = pick_output(group, joined, header, totals)
    row.update(basis=basis, request=verdict["request"])
    if answer:
        h, body = answer
        row["answer_start_ms"] = ms(delta_ns(play, h, body["start_us"]))
    return row


def tier(waits):
    """A case's end-of-turn hold, by its longest quiet wait."""
    if not waits:
        return None
    longest = max(waits)
    return "complete" if longest <= 600 else "uncertain" if longest <= 1500 else "held"


FIRST_ANSWER = "first_answer_playout"
# Without voice/exchange: the answer's own first playout, a wait sound skipped,
# from the case's answer_stages record (cue_ms, first_answer_audio_ms); the
# first reply sound, the cue included, is kept beside it (the first builder,
# 10 Dec 13:34: the goal measures to the answer; cued cases stay in).
FROM_STAGES = "first_answer_playout_from_stages"
FIRST_SOUND = "first_sound_cue_included"


def run_measure(run, order):
    """One measure for the whole run (Pipeline's HOLD on c46d046e26): the
    first answer playout when any recorded segment has `voice_exchange`, the
    first reply sound (a cue included) only when none has. A segment missing
    the topic in a run whose others have it is `missing_segment`, never mixed
    into the same medians."""
    buses = [run / "segments" / f"{c['attempt']:03d}" / "bus" for c in order]
    buses = [b for b in buses if b.is_dir()]
    return FIRST_ANSWER if any((b / "voice_exchange.jsonl").is_file() for b in buses) or not buses else FROM_STAGES


STAGE_BEFORE_US = 5_000_000


def from_stages(play, group, totals, eligible, stages):
    """The answer's own first playout without voice/exchange: the case's
    answer_stages record (its request's, its line-end decision at most 5 s before
    the bus verdict) gives cue_ms and first_answer_audio_ms to the reviewed
    `pick_output`, which skips a wait sound as for c. Also the first reply
    sound, the cue included (`first_sound`)."""
    sound = first_sound(play, group, totals, eligible)
    row = dict(sound, measure=FROM_STAGES, first_sound_start_ms=sound.get("answer_start_ms"))
    row.pop("answer_start_ms", None)
    if sound["basis"] in ("no_answer", "multiple_verdicts"):
        return row
    header, verdict = next((h, b) for h, b in group["voice/turn"] if b["verdict"] == "answered")
    # The stage's decided_at_us is the line-end decision; the bus verdict comes after
    # the final words, 0.27-1.72 s later on lamp-dbda on 11 Dec (only the fake lamp put
    # them within 2 ms). So: the verdict's turn, decided at most STAGE_BEFORE_US before
    # it and no later than 2 ms after, and exactly one such record.
    mine = [s for s in (stages or []) if s.get("turn") == verdict["request"]
            and s.get("decided_at_us") is not None
            and -STAGE_BEFORE_US <= s["decided_at_us"] - header["at_us"] <= 2000]
    if len(mine) != 1 or mine[0].get("first_answer_audio_ms") is None:
        return dict(row, basis="no_answer_stages")
    stage = mine[0]
    row["cued"] = stage.get("cue_ms") is not None
    joined = dict(request=verdict["request"], session=None,
                  cue_status="present" if row["cued"] else "reported_absent",
                  route_offsets_ms={"cue_ms": stage.get("cue_ms"),
                                    "first_answer_audio_ms": stage["first_answer_audio_ms"]})
    basis, _, answer = pick_output(group, joined, header, totals)
    row["basis"] = basis
    if answer:
        h, body = answer
        row["answer_start_ms"] = ms(delta_ns(play, h, body["start_us"]))
        # The line-end decision and the playout start share the lamp's monotonic
        # clock (12 Dec, the PM's c7641533823: where the goal's clock exceeds the
        # stages' sum): line end -> the answer's playout start, and beside it the
        # stage's own line end -> first answer audio.
        row["line_end_to_answer_start_ms"] = round((body["start_us"] - stage["decided_at_us"]) / 1000, 3)
        row["stage_first_answer_audio_ms"] = stage["first_answer_audio_ms"]
    return row


def case_row(case, ledger, segment, eligible, last, mode=FIRST_ANSWER):
    row = dict(attempt=case["attempt"], arm=case["arm"], phase=case["phase"], clip=case["clip"],
               endpoint_tier=tier((ledger or {}).get("endpoint_quiet_ms")))
    if not ledger or not ledger.get("played"):
        return dict(row, basis=(ledger or {}).get("reason") or "not_played")
    clock = segment / "lamp_minus_mac_ns"
    if not (segment / "bus").is_dir() or not clock.is_file():
        return dict(row, basis="missing_segment")
    offset = int(clock.read_text().strip())
    start, end = ledger["play_start_ns"], ledger["play_end_ns"]
    play = dict(
        n=case["attempt"], clip=case["clip"], mac_start=start, mac_end=end, offset=offset,
        start=(start + offset) // 1000, end=(end + offset) // 1000, whole=True,
    )
    s0_play = case["s0_play"]
    if mode == FIRST_ANSWER:
        if not (segment / "bus" / "voice_exchange.jsonl").is_file():
            return dict(row, basis="missing_segment")
        groups, totals = native_groups(segment, [play], (*TOPICS, "voice/exchange"))
        measured = measure(play, groups[0], totals, s0_play in eligible)
    else:
        groups, totals = native_groups(segment, [play], TOPICS)
        measured = from_stages(play, groups[0], totals, s0_play in eligible, ledger.get("answer_stages"))
    row.update({k: v for k, v in measured.items() if k not in ("play",)})
    ref_clip, last_ms = last.get(s0_play, (None, None))
    if ref_clip != case["clip"]:
        raise ValueError("last-word reference differs from the played clip")
    if last_ms is not None:
        tail = ms(end - start - last_ms * 1_000_000)
        if "answer_start_ms" in row:
            row["last_voiced_to_answer_start_ms"] = round(row["answer_start_ms"] + tail, 6)
            if row.get("line_end_to_answer_start_ms") is not None:
                row["last_voiced_to_line_end_ms"] = round(
                    row["last_voiced_to_answer_start_ms"] - row["line_end_to_answer_start_ms"], 3)
        if row.get("first_sound_start_ms") is not None:
            row["last_voiced_to_first_sound_ms"] = round(row["first_sound_start_ms"] + tail, 6)
    return row


def report(run, base):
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
    if set(ledger) != {c["attempt"] for c in order}:
        raise ValueError("ledger does not list every frozen attempt")
    for c in order:
        r = ledger[c["attempt"]]
        if (r["arm"], r["clip"], r["s0_play"]) != (c["arm"], c["clip"], c["s0_play"]):
            raise ValueError("ledger differs from the frozen order")
    eligible, last = reference_tables(base)
    measure_of_run = run_measure(run, order)
    # 12 Dec: friday_run reads each block's stages again once the voice's session files
    # are written (stages-after.jsonl); those stand over the per-case read.
    after = run / "stages-after.jsonl"
    if after.is_file():
        for line in after.read_text().splitlines():
            r = json.loads(line)
            if r["attempt"] not in ledger or not isinstance(r["answer_stages"], list):
                raise ValueError("stages-after names an unknown case or holds no list")
            ledger[r["attempt"]] = dict(ledger[r["attempt"]], answer_stages=r["answer_stages"])
    rows = [
        case_row(c, ledger[c["attempt"]], run / "segments" / f"{c['attempt']:03d}", eligible, last,
                 measure_of_run)
        for c in order
    ]
    timed = [r for r in rows if r.get("eligible") and r.get("last_voiced_to_answer_start_ms") is not None]
    arms = {}
    for arm in ARMS:
        mine = [r for r in rows if r["arm"] == arm]
        values = [r["last_voiced_to_answer_start_ms"] for r in timed if r["arm"] == arm]
        arms[arm] = dict(
            scheduled=len(mine),
            played=sum(1 for r in mine if r.get("basis") not in ("not_played", "after_last_start", "not_reached", "player_failed", "missing_segment")),
            eligible=sum(1 for r in mine if r.get("eligible")),
            answered=sum(1 for r in mine if r.get("eligible") and r.get("answered")),
            reasons=dict(Counter(r.get("basis") for r in mine if r.get("eligible"))),
            last_voiced_to_answer_start=stats(values),
            # Beside the goal's measure: the first reply sound, a wait sound counted.
            last_voiced_to_first_sound=stats([r["last_voiced_to_first_sound_ms"] for r in mine
                                              if r.get("eligible") and r.get("last_voiced_to_first_sound_ms") is not None]),
            cued=sum(1 for r in mine if r.get("cued")),
            # The goal's clock split at the line-end decision (timed cases only).
            last_voiced_to_line_end=stats([r["last_voiced_to_line_end_ms"] for r in timed
                                           if r["arm"] == arm and r.get("last_voiced_to_line_end_ms") is not None]),
            line_end_to_answer_start=stats([r["line_end_to_answer_start_ms"] for r in timed
                                            if r["arm"] == arm and r.get("line_end_to_answer_start_ms") is not None]),
            stage_first_answer_audio=stats([r["stage_first_answer_audio_ms"] for r in timed
                                            if r["arm"] == arm and r.get("stage_first_answer_audio_ms") is not None]),
            at_least_30=len(values) >= 30,
            endpoint_tiers_timed=dict(Counter(
                r["endpoint_tier"] for r in timed if r["arm"] == arm and r["endpoint_tier"]
            )),
        )
    by_clip = defaultdict(dict)
    for r in timed:
        by_clip[r["clip"]][r["arm"]] = r["last_voiced_to_answer_start_ms"]
    paired = {}
    for a, b in PAIRS:
        diffs = [v[a] - v[b] for v in by_clip.values() if a in v and b in v]
        paired[f"{a}_minus_{b}"] = dict(
            clips=len(diffs), p50_ms=nearest(diffs, 0.5), p90_ms=nearest(diffs, 0.9)
        )
    return dict(order_sha256=ORDER_SHA, measure=measure_of_run, arms=arms, paired_saving=paired, rows=rows)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("run", type=Path, help="friday_run.py output folder with segments/NNN/bus")
    a = p.parse_args()
    print(json.dumps(report(a.run, Path(__file__).resolve().parent), separators=(",", ":"), allow_nan=False))
