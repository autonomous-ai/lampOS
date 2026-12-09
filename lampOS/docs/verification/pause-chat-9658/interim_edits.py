"""Capture bounded, private speculative requests using only available local STT updates."""

import argparse
import json
import sys
from pathlib import Path

import vosk
from end_packet_report import CASE_SHA, raw
from quiet_preview import observe


def schedule(events, hold=60, cap=6, quiet=0):
    # Offer a revised transcript only after it holds for `hold` ms. No voice, tool or
    # final admission consumes a guess. An observed correction retracts it immediately.
    # With `quiet` > 0 an offer also needs that many consecutive unvoiced 10 ms
    # detector frames, and resumed voice retracts the outstanding offer.
    held = None
    text = ""
    ready = None
    voiced = count = still = 0
    result = []
    for at, kind, value in events:
        if kind == "words":
            if value != text:
                if held is not None:
                    result.append([round(at, 3), "withdraw", None])
                text, held, ready = value, None, at + hold
        elif value:
            voiced += 1
            still = 0
            if quiet and held is not None:
                held, ready = None, at
                result.append([round(at, 3), "withdraw", None])
        else:
            still += 1
        if (
            held is None
            and ready is not None
            and at >= ready
            and voiced >= 30
            and len(text.split()) >= 3
            and count < cap
            and still >= quiet
        ):
            held = text
            count += 1
            result.append([round(at, 3), "offer", held])
    return result


def capture(fixtures, wav, model_path, cadence, oracle, hold=60, cap=6, quiet=0):
    sys.path.insert(0, str(fixtures.resolve()))
    from repeat_end_readiness import fixture

    vosk.SetLogLevel(-1)
    model = vosk.Model(str(model_path))
    captured = {}
    fixture_sha = "8515734d501196711235100b5024e71e8c109998b86619419a73fc97cb82ff62"
    for line in raw(fixtures / "end-readiness.jsonl", fixture_sha).splitlines():
        r = json.loads(line)
        pcm, vad = fixture(r, wav)
        events, final, changes = observe(pcm, vad, r["start_ms"], r["end_ms"], model)
        key = r["voice"], r["play"]
        if key in captured:
            raise ValueError("duplicate reading")
        schedule_events = schedule(events, hold, cap, quiet)
        if oracle:
            # Retrospective upper bound on one exact-text preparation. It
            # knows the final transcript and ignores any intervening changes.
            schedule_events = next(
                (
                    [[round(at, 3), "offer", text]]
                    for at, _, text in changes
                    if text and text == final
                ),
                [],
            )
        captured[key] = schedule_events, changes[-1][2] if changes else "", final
    if len(captured) != 44:
        raise ValueError("incomplete reading set")
    for line in raw(cadence, CASE_SHA).splitlines():
        r = json.loads(line)
        events, end, final = captured[r["voice"], r["play"]]
        if final != r["words"]:
            raise ValueError("local final differs from frozen transcript")
        yield dict(r, events=events, end_interim=end)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("fixtures", "wav", "model", "cadence"):
        parser.add_argument(name, type=Path)
    parser.add_argument(
        "--oracle",
        action="store_true",
        help="use the first appearance of the known final words",
    )
    parser.add_argument("--hold", type=int, default=60, help="ms an interim must hold")
    parser.add_argument("--cap", type=int, default=6, help="offers per turn")
    parser.add_argument(
        "--quiet", type=int, default=0, help="unvoiced 10 ms frames before an offer"
    )
    args = parser.parse_args()
    rows = capture(
        args.fixtures, args.wav, args.model, args.cadence, args.oracle,
        args.hold, args.cap, args.quiet,
    )
    for row in rows:
        print(json.dumps(row, separators=(",", ":")))
