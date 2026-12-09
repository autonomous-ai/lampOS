"""Offer a bounded private chat on available words during detector quiet."""

import argparse
import json
import sys
import time
from pathlib import Path

import vosk

from capture_speech import read_text
from end_packet_report import CASE_SHA, raw


def observe(pcm, vad, start, end, model):
    decoder = vosk.KaldiRecognizer(model, 16_000)
    ready = start
    committed = []
    changes = []
    for t in range(start, end, 50):
        stop = min(end, t + 50)
        began = time.monotonic_ns()
        closed = decoder.AcceptWaveform(pcm[t * 16 : stop * 16].tobytes())
        words = read_text(decoder, closed)
        if closed and words:
            committed.append(words)
        partial = " ".join(x for x in [*committed, "" if closed else words] if x)
        ready = max(ready, stop) + (time.monotonic_ns() - began) / 1e6
        if ready < end and (not changes or partial != changes[-1][2]):
            changes.append((ready, "words", partial))
    final = json.loads(decoder.FinalResult())["text"].strip()
    final = " ".join(x for x in [*committed, final] if x)
    frames = [
        (t + 10, "vad", bool(vad[t // 10]))
        for t in range(start, end, 10)
        if t + 10 < end
    ]
    return sorted([*frames, *changes]), final, changes


def offers(timeline):
    # One turn can spend two offers. Resumed voice or changed text always retracts
    # the outstanding guess. No event here commits a turn or authorizes execution.
    voiced = quiet = count = 0
    words = ""
    held = None
    events = []
    for at, kind, value in timeline:
        if kind == "vad":
            if value:
                voiced += 1
                quiet = 0
            else:
                quiet += 1
        else:
            words = value
        if held is not None and (quiet == 0 or words != held):
            held = None
            events.append([round(at, 3), "withdraw", None])
        if (
            held is None
            and count < 2
            and voiced >= 30
            and quiet >= 15
            and len(words.split()) >= 3
        ):
            count += 1
            held = words
            events.append([round(at, 3), "offer", held])
    return events


def capture(fixtures, wav, model_dir, cadence):
    sys.path.insert(0, str(fixtures.resolve()))
    from repeat_end_readiness import fixture

    vosk.SetLogLevel(-1)
    model = vosk.Model(str(model_dir))
    captured = {}
    for line in (fixtures / "end-readiness.jsonl").read_text().splitlines():
        row = json.loads(line)
        pcm, vad = fixture(row, wav)
        timeline, final, changes = observe(
            pcm, vad, row["start_ms"], row["end_ms"], model
        )
        key = row["voice"], row["play"]
        if key in captured:
            raise ValueError("duplicate reading")
        captured[key] = (offers(timeline), changes[-1][2] if changes else "", final)
    if len(captured) != 44:
        raise ValueError("expected two synthetic readings of 22 plays")
    native = list(map(json.loads, raw(cadence, CASE_SHA).splitlines()))
    for row in native:
        events, snapshot, final = captured[row["voice"], row["play"]]
        # The compared arms retain the same final from the frozen service.
        # A changed local End preview is visible and applies to both arms.
        yield dict(
            row,
            events=events,
            end_interim=snapshot,
            local_final_equal=final == row["words"],
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("fixtures", "wav", "model", "cadence"):
        parser.add_argument(name, type=Path)
    a = parser.parse_args()
    for row in capture(a.fixtures, a.wav, a.model, a.cadence):
        print(json.dumps(row, separators=(",", ":")))
