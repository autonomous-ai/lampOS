"""Estimate reply starts for the 163 preidentified questions in the retained c segment."""

import argparse
import csv
import hashlib
import io
import json
import sys
from collections import Counter
from pathlib import Path
from statistics import median

sys.path.insert(0, str(Path(__file__).resolve().parent))
from event_playout import TOPICS, delta_ns, ms, pick_output, read_plays
from whole_answer import native_groups

REFERENCE_SHA = "63e11ea175665e6f8292f69dd4cd7e6404fa1de6726dc4ddb2e219d9494e3d81"
QUESTIONS = "1ec7cbb7cdd406c3bae8f0dd1ed5cba26184c73141d6c11a8450be46e2a403ac"
PLAYLIST = "3970ffa57703fa31effb8a0e459b6563416116d48e5b8e01ec24b2e1aa15932f"


def pinned_table(path, digest):
    raw = path.read_bytes()
    if hashlib.sha256(raw).hexdigest() != digest:
        raise ValueError("unexpected source table")
    return list(
        csv.DictReader(
            (line for line in io.StringIO(raw.decode()) if not line.startswith("#")),
            delimiter="\t",
        )
    )


def measure(play, group, totals, eligible):
    verdicts = group["voice/turn"]
    answers = [(h, b) for h, b in verdicts if b["verdict"] == "answered"]
    row = dict(
        play=play["n"],
        eligible=eligible,
        whole=play["whole"],
        verdicts=len(verdicts),
        answered=len(answers),
    )
    if not answers:
        return dict(row, basis="no_answer")
    if len(verdicts) != 1:
        return dict(row, basis="multiple_verdicts")
    header, verdict = answers[0]
    req = verdict["request"]
    row.update(request=req, verdict_seq=header["seq"], verdict_at_us=header["at_us"])
    exchanges = [b for _, b in group["voice/exchange"] if b["request"] == req]
    if len(exchanges) != 1 or totals["voice/exchange"][req] != 1:
        return dict(row, basis="unresolved_exchange")
    x = exchanges[0]
    # Stage marks for the bus-only table: the verdict on the play-end clock, and
    # the exchange's own offsets from the line end.
    row.update(
        verdict_ms=ms(delta_ns(play, header, header["at_us"])),
        words_ms=x.get("words_ms"),
        chat_first_ms=x.get("chat_first_ms"),
        first_answer_audio_ms=x.get("first_answer_audio_ms"),
    )
    if x.get("first_answer_audio_ms") is None:
        return dict(row, basis="missing_answer_packet")
    cue = x.get("cue_ms")
    joined = dict(
        request=req,
        session=None,
        cue_status="present" if cue is not None else "reported_absent",
        route_offsets_ms={
            "cue_ms": cue,
            "first_answer_audio_ms": x["first_answer_audio_ms"],
        },
    )
    basis, first, answer = pick_output(group, joined, header, totals)
    row["basis"] = basis
    if first:
        h, body = first
        row["any_output_start_ms"] = ms(delta_ns(play, h, body["start_us"]))
    if answer:
        h, body = answer
        row["answer_start_ms"] = ms(delta_ns(play, h, body["start_us"]))
        row["answer_end_ms"] = ms(delta_ns(play, h, body["end_us"]))
    return row


def stats(values):
    values = sorted(values)
    n = len(values)
    return dict(
        timed=n,
        median_ms=median(values) if n else None,
        nearest_rank_p50_ms=values[(n - 1) // 2] if n else None,
        p90_ms=values[(9 * n - 1) // 10] if n else None,
        within_2200=sum(v <= 2200 for v in values),
    )


def report(kit, question_index, references, expected_counts, *, plays=None):
    if plays is None:
        plays = read_plays(kit / "plays-c.tsv")
    if any(
        p["clip"] != question_index[p["n"]] for p in plays if p["n"] in question_index
    ):
        raise ValueError("question clip disagrees with played recording")
    if {p["n"]: p["clip"] for p in plays} != {
        n: clip for n, (clip, _) in references.items()
    }:
        raise ValueError("reference identities differ from played clips")
    native, totals = native_groups(kit / "c", plays, (*TOPICS, "voice/exchange"))
    rows = [
        measure(p, g, totals, p["n"] in question_index)
        for p, g in zip(plays, native, strict=True)
    ]
    for p, row in zip(plays, rows, strict=True):
        if "answer_start_ms" in row:
            _, last_ms = references[p["n"]]
            if last_ms is not None:
                tail = ms(p["mac_end"] - p["mac_start"] - last_ms * 1_000_000)
                row["last_voiced_to_play_end_ms"] = tail
                row["last_voiced_to_answer_start_ms"] = round(
                    row["answer_start_ms"] + tail, 6
                )
    eligible = [r for r in rows if r["eligible"]]
    answered = [r for r in eligible if r["answered"]]
    total = sum(totals["native_answered"].values())
    if (len(plays), len(eligible), len(answered), total) != expected_counts:
        raise ValueError("native census disagrees with retained c receipt")
    measured = [r for r in answered if r["whole"] and "answer_start_ms" in r]
    voiced = [
        r["last_voiced_to_answer_start_ms"]
        for r in measured
        if r.get("last_voiced_to_answer_start_ms") is not None
    ]
    return dict(
        segment="c",
        played=len(plays),
        questions=len(eligible),
        answered_questions=len(answered),
        all_answered_verdicts=total,
        outside_answered_verdicts=total - sum(r["answered"] for r in rows),
        timed_whole_questions=len(measured),
        at_least_30=len(voiced) >= 30,
        player_end_to_answer_start=stats([r["answer_start_ms"] for r in measured]),
        last_voiced_to_answer_start=stats(voiced),
        reasons=dict(Counter(r["basis"] for r in answered)),
        rows=eligible,
    )


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("kit", type=Path)
    a = p.parse_args()
    questions = {
        int(r["play"]): r["clip"]
        for r in pinned_table(Path(__file__).with_name("question-plays.tsv"), QUESTIONS)
    }
    playlist = {
        int(r["n"]): r["id"]
        for r in pinned_table(a.kit / "live-playlist.tsv", PLAYLIST)
    }
    ref_rows = pinned_table(
        Path(__file__).with_name("c-last-word-ms-400.tsv"), REFERENCE_SHA
    )
    references = {}
    for r in ref_rows:
        n = int(r["n"])
        value = r["last_word_ms"]
        if n in references or (value not in ("-", "") and not value.isdecimal()):
            raise ValueError("invalid played question reference")
        references[n] = r["id"], None if value in ("-", "") else int(value)
    played = read_plays(a.kit / "plays-c.tsv")
    if (
        len(questions) != 163
        or len(playlist) != 400
        or len(played) != 400
        or any(playlist[p["n"]] != p["clip"] for p in played)
    ):
        raise SystemExit("wrong retained c playlist or recording")
    print(
        json.dumps(
            report(a.kit, questions, references, (400, 163, 119, 179), plays=played),
            separators=(",", ":"),
            allow_nan=False,
        )
    )
