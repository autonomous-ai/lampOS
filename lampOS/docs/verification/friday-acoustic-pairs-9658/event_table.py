"""Render the 31-reply retained event table and independently check its arithmetic."""

import argparse
import csv
import hashlib
import json
import math
from pathlib import Path
from statistics import median


def read_inputs(artifact, joined):
    result = json.loads(artifact.read_bytes())
    raw = joined.read_bytes()
    if result["joined_sha256"] != hashlib.sha256(raw).hexdigest():
        raise ValueError("wrong joined ledger bytes")
    ledger = json.loads(raw)

    def key(row):
        return row["play"], row["request"], row["verdict_seq"]

    native = {key(r): r for r in ledger["replies"]}
    rows = result["rows"]
    if len(rows) != 31 or len(native) != 31 or {key(r) for r in rows} != native.keys():
        raise ValueError("expected all 31 distinct retained identities")
    for field, saved in result["all_replies"].items():
        values = [r[field] for r in rows if r.get(field) is not None]
        expected = dict(
            rows=len(rows),
            timed=len(values),
            p50_ms=percentile(values, 0.5),
            p90_ms=percentile(values, 0.9),
            within_1500=sum(v <= 1500 for v in values),
        )
        if expected != saved:
            raise ValueError(f"reported summary differs from rows for {field}")
    return [(r, native[key(r)]) for r in rows]


def fmt(value):
    return "—" if value is None else f"{value:,.1f}"


def percentile(values, p):
    return sorted(values)[math.ceil(p * len(values)) - 1] if values else None


def table(pairs):
    yield "## Played question end to reply output"
    yield ""
    with Path(__file__).with_name("question-plays.tsv").open() as src:
        eligible = {int(row["play"]) for row in csv.DictReader(src, delimiter="\t")}
    questions = [(r, h) for r, h in pairs if r["play"] in eligible]
    yield f"The lamp published positive output for {sum('any_output_start_ms' in r for r, _ in pairs)}/31 answered verdicts. The full ledger includes two non-calls, one greeting-only play and one cancellation. Of {len(questions)} answered eligible questions, {sum('answer_start_ms' in r for r, _ in questions)} have an attributable answer interval."
    yield ""
    yield "All times are milliseconds. The first positive-level answer interval gives the speaker’s estimated output window. The player-end origin uses the recorded Mac completion timestamp and that play’s signed lamp−Mac offset. The last-word reference is the end of the last 10 ms clip frame above −60 dBFS and within 35 dB of peak. This estimates the last voiced sound."
    yield ""
    yield "| Origin and event | Timed / eligible | Median | Nearest-rank p50 | p90 | Within 2,200 ms |"
    yield "|---|---:|---:|---:|---:|---:|"
    for name, key, subset in [
        ("Player end to answer interval start", "answer_start_ms", pairs),
        ("Player end to answer interval end", "answer_end_ms", pairs),
        (
            "Eligible questions, player end to answer interval start",
            "answer_start_ms",
            questions,
        ),
        (
            "Eligible questions, annotated last word to answer interval start",
            "reference_to_answer_start_ms",
            questions,
        ),
        (
            "Player end to answer interval start, complete questions",
            "answer_start_ms",
            [(r, h) for r, h in pairs if r["whole"] and r["complete_question"]],
        ),
        (
            "Annotated last word to answer interval start",
            "reference_to_answer_start_ms",
            pairs,
        ),
        (
            "Player end to first positive output, including cues",
            "any_output_start_ms",
            pairs,
        ),
        ("Player end to attributed speaker write", "trace_speaker_write_ms", pairs),
        ("Player end to first answer packet", "trace_answer_packet_ms", pairs),
    ]:
        values = [r[key] for r, _ in subset if r.get(key) is not None]
        yield f"| {name} | {len(values)}/{len(subset)} | {fmt(median(values) if values else None)} | {fmt(percentile(values, 0.5))} | {fmt(percentile(values, 0.9))} | {sum(v <= 2200 for v in values)} |"
    yield ""
    starts = sorted(r["answer_start_ms"] for r, _ in pairs if "answer_start_ms" in r)
    absent = len(pairs) - len(starts)
    if absent:
        # Replace missing observations by either extreme before taking the all-reply rank.
        for label, p in (("p50", 0.5), ("p90", 0.9)):
            rank = math.ceil(len(pairs) * p)
            low = fmt(starts[rank - absent - 1]) if rank > absent else "unbounded below"
            high = fmt(starts[rank - 1]) if rank <= len(starts) else "unbounded above"
            yield f"With {absent} missing answer {'start' if absent == 1 else 'starts'} anywhere in the order, the all-reply {label} for this event can range from {low} to {high} ms."
            yield ""
    yield "| Play | Request | Input receipt | Player end minus annotated last word | Answer interval start / end | First output incl. cue | Speaker write | Provider packet | Attribution |"
    yield "|---:|---:|---|---:|---:|---:|---:|---:|---|"
    for r, h in pairs:
        receipt = (
            "non-call"
            if h["reason"] == "answered_noncall"
            else (h.get("receipt") or "unverified").replace("_", " ")
        )
        yield f"| {r['play']} | {r['request']} | {receipt} | {fmt(r.get('file_end_minus_reference_ms'))} | {fmt(r.get('answer_start_ms'))} / {fmt(r.get('answer_end_ms'))} | {fmt(r.get('any_output_start_ms'))} | {fmt(r.get('trace_speaker_write_ms'))} | {fmt(r.get('trace_answer_packet_ms'))} | {r['basis'].replace('_', ' ')} |"
    yield ""
    yield "### Comparison with the room recordings"
    yield ""
    yield "| Play | Room last sound to first answer heard | Event interval start minus room total | Room last input minus player end | Playout interval start minus first word heard | Speaker write minus first word heard |"
    yield "|---:|---:|---:|---:|---:|---:|"
    anchors = [r for r, h in pairs if h["marks_us"]["heard"] is not None]
    if {r["play"] for r in anchors} != {15, 43}:
        raise ValueError("expected the two original room observations")
    for r in anchors:
        error = r.get("event_minus_room_total_ms")
        if error is not None and not math.isclose(
            error,
            r["play_end_to_room_input_ms"] + r["output_start_minus_heard_ms"],
            abs_tol=0.00001,
        ):
            raise ValueError("room error does not reconcile")
        yield f"| {r['play']} | {fmt(r['room_total_ms'])} | {fmt(error)} | {fmt(r.get('play_end_to_room_input_ms'))} | {fmt(r.get('output_start_minus_heard_ms'))} | {fmt(r.get('trace_write_minus_heard_ms'))} |"
    checks = []
    for r, h in pairs:
        endpoint = h["marks_us"]["endpoint"]
        write = h["marks_us"]["speaker_write"]
        delta = h["reference_to_endpoint_ms"]
        if None not in (
            endpoint,
            write,
            delta,
            r.get("file_end_minus_reference_ms"),
            r.get("trace_speaker_write_ms"),
        ):
            via_mac = r["trace_speaker_write_ms"] + r["file_end_minus_reference_ms"]
            via_trace = delta + (write - endpoint) / 1000
            checks.append(abs(via_mac - via_trace))
    if checks:
        yield ""
        yield f"On {len(checks)} replies the annotated-last-word to write interval can also be reconstructed from the endpoint trace. The two routes differ by {fmt(percentile(checks, 0.5))} ms at median and {fmt(max(checks))} ms at most."
    yield ""
    for r in anchors:
        ref = r.get("reference_to_answer_start_ms")
        if ref is not None:
            yield f"On play {r['play']}, the annotated last word to playout took {fmt(ref)} ms. Its signed difference from the room interval was {fmt(ref - r['room_total_ms'])} ms."
            yield ""
    yield ""
    yield "The room measurements cover 2/31 replies. Play 15 uses a continuous microphone prefix. Play 43 has the complete, direct room observation. The event estimates carry no extrapolated acoustic correction."


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("events", type=Path)
    parser.add_argument("joined", type=Path)
    a = parser.parse_args()
    print("\n".join(table(read_inputs(a.events, a.joined))))
