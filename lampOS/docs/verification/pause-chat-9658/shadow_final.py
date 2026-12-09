"""Time an independent speculative STT final on the causal prefix at detector quiet."""

import argparse
import json
import sys
import time
from pathlib import Path

import vosk
from end_packet_report import CASE_SHA, raw


def schedule(row, pcm, vad, model):
    start, end = row["start_ms"], row["end_ms"]
    clock = float(start)
    # Charge both private decoders on a single sampled timeline.
    began = time.monotonic_ns()
    decoders = [(vosk.KaldiRecognizer(model, 16_000), []) for _ in range(2)]
    clock += (time.monotonic_ns() - began) / 1e6
    voiced = quiet = 0
    proposals = []
    for t in range(start, end, 10):
        stop = min(end, t + 10)
        before = time.monotonic_ns()
        data = pcm[t * 16 : stop * 16].tobytes()
        for decoder, parts in decoders:
            if decoder.AcceptWaveform(data):
                text = json.loads(decoder.Result())["text"].strip()
                if text:
                    parts.append(text)
        if vad[t // 10]:
            voiced += 1
            quiet = 0
        else:
            quiet += 1
        preview = None
        if decoders and voiced >= 30 and quiet == 10:
            decoder, parts = decoders.pop()
            text = json.loads(decoder.FinalResult())["text"].strip()
            preview = " ".join([*parts, text]).strip()
            voiced = 0
        clock = max(clock, stop) + (time.monotonic_ns() - before) / 1e6
        if preview and len(preview.split()) >= 3 and clock < end:
            proposals.append((round(clock, 3), stop, preview))
        if not decoders:
            break
    # A later voice block cancels even if it arrived while the decoder was
    # working. This is equivalent to tagging an offer with its VAD epoch.
    changes = []
    for ready, stop, preview in proposals:
        resume = next((t + 10 for t in range(stop, end, 10) if vad[t // 10]), end)
        if ready >= resume:
            continue
        changes.append([ready, "offer", preview])
        if resume < end:
            changes.append([resume, "withdraw", None])
    return changes


def capture(fixtures, wav, model_dir, cadence):
    sys.path.insert(0, str(fixtures.resolve()))
    from repeat_end_readiness import fixture

    vosk.SetLogLevel(-1)
    model = vosk.Model(str(model_dir))
    signals = {}
    fixture_sha = "8515734d501196711235100b5024e71e8c109998b86619419a73fc97cb82ff62"
    for line in raw(fixtures / "end-readiness.jsonl", fixture_sha).splitlines():
        row = json.loads(line)
        pcm, vad = fixture(row, wav)
        key = row["voice"], row["play"]
        if key in signals:
            raise ValueError("duplicate recording")
        signals[key] = schedule(row, pcm, vad, model)
    if len(signals) != 44:
        raise ValueError("incomplete recording set")
    for line in raw(cadence, CASE_SHA).splitlines():
        row = json.loads(line)
        yield dict(row, events=signals[row["voice"], row["play"]])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("fixtures", "wav", "model_dir", "cadence"):
        parser.add_argument(name, type=Path)
    for row in capture(**vars(parser.parse_args())):
        print(json.dumps(row, separators=(",", ":")))
