"""Estimate End-only overlap again after retiming End on two synthetic voices."""

import argparse
import hashlib
import json
import sys
from collections import defaultdict
from pathlib import Path

import vosk
from capture_speech import capture
from packet import pinned
from replay import HERE, HOLDER_SHA, rows
from report import pair

FIXTURES = {
    "end-readiness.jsonl": "8515734d501196711235100b5024e71e8c109998b86619419a73fc97cb82ff62",
    "repeat_end_readiness.py": "8f0c3df426253ff5ef1dbdc6ae0207787c5b74b10c8b4aa13642ead938030f13",
}


def project(args):
    for filename, digest in FIXTURES.items():
        if hashlib.sha256((args.fixture / filename).read_bytes()).hexdigest() != digest:
            raise ValueError("unexpected synthetic fixture")
    sys.path.insert(0, str(args.fixture.resolve()))
    from repeat_end_readiness import fixture

    ledger = {
        r["play"]: r
        for r in pinned(args.holder, HOLDER_SHA)["replies"]
        if r["receipt"] == "complete_question"
        and r["cue_status"] == "reported_absent"
        and r["reference_to_endpoint_ms"] is not None
    }
    frozen = {(r["voice"], r["play"]): r["final"] for r in rows(HERE / "speech.jsonl")}
    vosk.SetLogLevel(-1)
    model = vosk.Model(str(args.model))
    seen = set()
    for source in rows(args.fixture / "end-readiness.jsonl"):
        play = source["play"]
        if play not in ledger:
            continue
        voice = source["voice"]
        if (voice, play) in seen:
            raise ValueError("duplicate synthetic identity")
        seen.add((voice, play))
        h = ledger[play]
        pcm, vad = fixture(source, args.wav_dir)
        end = source["end_ms"]
        last_frame = max(t for t in range(source["start_ms"], end, 10) if vad[t // 10])
        if h["detector_quiet_ms"] != end - last_frame:
            raise ValueError("synthetic quiet interval differs from holder")
        intervals = h["route_intervals_ms"]
        final = intervals["line_end_to_words"]
        first = intervals["words_to_first_event"]
        packet = intervals["first_event_to_provider_audio"]
        before = h["reference_to_endpoint_ms"]
        if min(before, final, first, packet) < 0 or (
            final + first + packet != h["route_offsets_ms"]["first_answer_audio_ms"]
        ):
            raise ValueError("field stages do not reconcile")
        cache = {}
        for policy, stop in (
            ("stock", end),
            *((f"tail_{q}", min(end, last_frame + 10 + q)) for q in (600, 300, 0)),
        ):
            if stop not in cache:
                result = capture(dict(source, end_ms=stop), pcm, vad, model)
                cache[stop] = result["final"], result["end_interim"]
            words, preview = cache[stop]
            stock, stock_preview = cache[end]
            # An unavailable oracle restores ordinary End if the early words differ.
            reverted = words != stock
            if reverted:
                words, preview, stop = stock, stock_preview, end
            same_input = bool(words) and words == frozen[voice, play]
            match = same_input and preview == words
            advance = end - stop
            if advance > before:
                raise ValueError("projected End precedes the reference")
            yield {
                "voice": voice,
                "play": play,
                "policy": policy,
                "reverted": reverted,
                "matches_frozen": same_input,
                "exact_preview": match,
                "advance_ms": advance,
                "reference_to_packet_ms": before
                - advance
                + final
                + first
                + packet
                - (min(final, first) if match else 0),
            }
    if (
        seen != {(v, p) for v in ("Samantha", "Daniel") for p in ledger}
        or len(ledger) != 18
    ):
        raise ValueError("incomplete 18-play cohort")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("fixture", "wav_dir", "model", "holder"):
        parser.add_argument(key, type=Path)
    parser.add_argument("--rows", action="store_true")
    args = parser.parse_args()
    groups = defaultdict(list)
    for row in project(args):
        groups[row["voice"], row["policy"]].append(row)
        if args.rows:
            print(json.dumps(row))
    if not args.rows:
        for (voice, policy), group in sorted(groups.items()):
            estimates = [r["reference_to_packet_ms"] for r in group]
            print(
                json.dumps(
                    {
                        "voice": voice,
                        "policy": policy,
                        "n": len(group),
                        "changed_input_reverted": sum(r["reverted"] for r in group),
                        "frozen_input_matches": sum(r["matches_frozen"] for r in group),
                        "exact_preview": sum(r["exact_preview"] for r in group),
                        "end_advance_ms_p50_p90": pair(
                            [r["advance_ms"] for r in group]
                        ),
                        "ref_to_packet_ms_p50_p90": pair(estimates),
                        "within_1500": sum(t <= 1500 for t in estimates),
                    }
                )
            )
