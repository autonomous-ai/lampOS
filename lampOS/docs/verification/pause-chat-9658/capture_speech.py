"""Collect a fresh incremental transcript on each pinned synthetic recording."""

import argparse
import json
import sys
import time
from pathlib import Path

import numpy as np
import vosk


def elapsed(start):
    return (time.monotonic_ns() - start) / 1e6


def read_text(recognizer, closed):
    payload = recognizer.Result() if closed else recognizer.PartialResult()
    return json.loads(payload).get("text" if closed else "partial", "").strip()


def capture(row, pcm, vad, model):
    start, end = row["start_ms"], row["end_ms"]
    decoder = vosk.KaldiRecognizer(model, 16_000)
    available = start
    committed = []
    timeline = []
    for t in range(start, end, 50):
        stop = min(t + 50, end)
        began = time.monotonic_ns()
        closed = decoder.AcceptWaveform(pcm[16 * t : 16 * stop].tobytes())
        text = read_text(decoder, closed)
        if closed and text:
            committed.append(text)
        words = " ".join(x for x in [*committed, "" if closed else text] if x)
        available = max(available, stop) + elapsed(began)
        if round(available, 2) < end:
            timeline.append((round(available, 2), "asr", words))
    began = time.monotonic_ns()
    final_text = json.loads(decoder.FinalResult())["text"].strip()
    final_words = " ".join(x for x in [*committed, final_text] if x)
    final_ready = round(available + elapsed(began), 2)

    # The coordinator asks once at 150 ms of quiet after 300 ms of speech.
    # The STT worker revokes a guess on *any* sent block above its absolute floor.
    for t in range(start, end, 10):
        block = pcm[t * 16 : (t + 10) * 16].astype(float)
        rms = float(np.sqrt(np.mean(block**2)))
        timeline.append((t + 10, "audio", (bool(vad[t // 10]), rms)))

    voiced = quiet = offers = 0
    within_pause = False
    held = None
    words = ""
    events = []
    for at, kind, payload in sorted(timeline):
        if kind == "audio":
            speaking, rms = payload
            if rms > 32.8:
                within_pause = False
                if held is not None:
                    events.append([at, "withdraw", None])
                    held = None
            if speaking:
                voiced += 1
                quiet = 0
            else:
                quiet += 1
                if quiet == 15 and voiced >= 30:
                    within_pause = True
                    voiced = 0
        else:
            words = payload
        if held is not None and (not within_pause or words != held):
            events.append([at, "withdraw", None])
            held = None
        if within_pause and held is None and offers < 2 and len(words.split()) >= 3:
            offers += 1
            held = words
            events.append([at, "offer", words])
    return {
        "play": row["play"],
        "voice": row["voice"],
        "end_ms": end,
        "final": final_words,
        "final_ready_ms": final_ready,
        "end_interim": words,
        "events": events,
        "question": row["script"],
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("fixture_dir", type=Path)
    parser.add_argument("wav_dir", type=Path)
    parser.add_argument("model_dir", type=Path)
    args = parser.parse_args()
    sys.path.insert(0, str(args.fixture_dir.resolve()))
    from repeat_end_readiness import fixture

    vosk.SetLogLevel(-1)
    model = vosk.Model(str(args.model_dir))
    for line in (args.fixture_dir / "end-readiness.jsonl").read_text().splitlines():
        row = json.loads(line)
        pcm, vad = fixture(row, args.wav_dir)
        print(json.dumps(capture(row, pcm, vad, model)), flush=True)
