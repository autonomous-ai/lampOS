"""File-only Mac speech fixture qualification. No microphone, speaker or lamp access."""

import argparse
import hashlib
import json
import subprocess
import tempfile
import warnings
from collections import defaultdict
from pathlib import Path

import numpy as np
from scipy import signal
from scipy.io import wavfile

from acoustic import measure
from acoustic_capture import search_window

RATE = 16_000
ASKS = (
    "Hey Lamp, what time is it?",
    "How long have I been here?",
    "Do I have a reminder for this afternoon?",
    "Is anyone else in the room?",
    "Could you tell me what the weather is like?",
    "What did you just say?",
    "How many minutes are left on the timer?",
    "When does the next meeting start?",
    "Will it be cold outside tonight?",
    "How bright is the desk light?",
    "Could you read the last reminder back?",
    "What is the capital of France?",
    "Hey Lamp, is the kitchen timer still running?",
    "Will I need a coat in the morning?",
    "What day is the team lunch?",
    "Can you see the second chair?",
    "How much time do I have before the call?",
    "Is the light behind me on?",
    "Hey Lamp, how many people are sitting here?",
    "When is my next appointment today?",
    "Can you tell me the date?",
    "Did I leave a reminder about the book?",
    "What is the temperature in the room?",
    "How long until my next break?",
)
ANSWERS = (
    "It is four o'clock.",
    "About twenty minutes.",
    "Yes, at five fifteen.",
    "I see one person.",
    "It looks cloudy today.",
    "I said your timer is ready.",
    "Three minutes remain.",
    "Your meeting begins in half an hour.",
    "It will be cool tonight.",
    "The desk light is at half brightness.",
    "Take the blue folder with you.",
    "Paris is the capital of France.",
    "The timer has seven minutes left.",
    "Bring a coat tomorrow morning.",
    "Lunch is on Thursday.",
    "There are two chairs by the table.",
    "Your call starts in ten minutes.",
    "The light is on.",
    "I see one person at the desk.",
    "Your next appointment starts at noon.",
    "Today is the first of December.",
    "You asked to bring the book tomorrow.",
    "It is twenty degrees here.",
    "Your break is in twelve minutes.",
)
VOICES = (
    "Samantha",
    "Daniel",
    "Karen",
    "Moira",
    "Kathy",
    "Rishi",
    "Fred",
    "Moira",
    "Ralph",
    "Samantha",
    "Rishi",
    "Daniel",
)


def synth(directory, text, voice, speed):
    key = hashlib.sha256(f"{voice}/{speed}/{text}".encode()).hexdigest()
    path = directory / (key + ".wav")
    if not path.exists():
        subprocess.run(
            ["say", "-o", str(path), "--data-format=LEI16@16000", "-v", voice]
            + (["-r", str(speed)] if speed else [])
            + [text],
            check=True,
        )
    with warnings.catch_warnings():
        warnings.simplefilter("ignore", wavfile.WavFileWarning)
        rate, pcm = wavfile.read(path)
    assert rate == RATE and pcm.ndim == 1 and pcm.dtype == np.int16
    return pcm.astype(float) / 32768


def dry_speech(source):
    # Construct a source with known finite support. On the isolated dry signal,
    # remove synthesizer padding at 1 ms resolution, before simulating the room.
    blocks = np.pad(source, (0, (-len(source)) % 16)).reshape(-1, 16)
    peaks = np.max(np.abs(blocks), axis=1)
    active = np.flatnonzero(peaks >= peaks.max() * 0.003)
    sound = source[16 * active[0] : 16 * (active[-1] + 1)].copy()
    if len(sound) < 1600:
        raise ValueError("empty or very short speech fixture")
    return sound / np.max(np.abs(sound))


def room_ir(rng, echo):
    taps = np.zeros(int(RATE * (0.32 if echo else 0.09)))
    taps[0] = 1
    for delay in rng.uniform(0.006, 0.14 if echo else 0.065, 13):
        taps[round(delay * RATE)] += rng.uniform(-0.28, 0.38) * np.exp(-delay / 0.09)
    t = np.arange(len(taps)) / RATE
    taps[1:] += (
        rng.normal(size=len(taps) - 1)
        * (0.015 if echo else 0.005)
        * np.exp(-t[1:] / (0.065 if echo else 0.022))
    )
    if echo:
        taps[int(RATE * 0.105)] += 0.62
    return taps


def insert(track, sound, start):
    end = min(len(track), start + len(sound))
    track[start:end] += sound[: end - start]


def scene(rng, ask, answer, condition):
    ask_gain = (
        rng.uniform(0.035, 0.085) if condition == "quiet" else rng.uniform(0.10, 0.27)
    )
    ans_gain = (
        rng.uniform(0.018, 0.05) if condition == "quiet" else rng.uniform(0.065, 0.22)
    )
    ask_ir = room_ir(rng, condition in ("echo", "ask_echo_only", "lamp_echo_only"))
    ans_ir = room_ir(rng, condition in ("echo", "overlap", "lamp_echo_only"))
    start = round(RATE * rng.uniform(0.55, 0.83))
    end = start + len(ask)
    delay = (
        rng.uniform(-0.42, -0.12)
        if condition == "overlap"
        or (condition == "ask_echo_only" and rng.random() < 0.5)
        else rng.uniform(0.48, 2.7)
    )
    onset = end + round(delay * RATE)
    residual_noise = rng.uniform(0.00055, 0.00165)
    mic = rng.normal(0, residual_noise, onset + len(answer) + 2 * RATE)
    hiss = signal.lfilter([0.17], [1, -0.84], rng.normal(0, residual_noise, len(mic)))
    mic += hiss
    insert(mic, ask_gain * signal.fftconvolve(ask, ask_ir), start)
    if condition == "lamp_echo_only":
        # A previous lamp line and a delayed, quieter copy intrude in this
        # answer search. It must never be counted as a new direct answer.
        prev = answer[: RATE // 3] * 0.18
        insert(mic, prev, start - 7000)
        insert(mic, 0.35 * signal.fftconvolve(prev, room_ir(rng, True)), onset)
    elif condition == "lamp_reflection_only":
        # A real short-delay acoustic reflection enters the search after the
        # lamp itself stopped. No new answer waveform is mixed here.
        prev = answer[: round(RATE * 0.14)] * 0.2
        delay_samples = round(RATE * rng.uniform(0.11, 0.19))
        insert(mic, prev, onset - delay_samples)
        insert(mic, 0.42 * signal.fftconvolve(prev, room_ir(rng, True)), onset)
    elif condition != "ask_echo_only":
        insert(mic, ans_gain * signal.fftconvolve(answer, ans_ir), onset)
    # Simulate an independently observed handoff with variable timing error.
    handoff = onset / RATE + rng.uniform(-0.22, 0.08)
    window = tuple(
        round(x * RATE) for x in search_window(handoff, rng.uniform(0.01, 0.065))
    )
    if condition == "lamp_reflection_only":
        window = (onset - round(RATE * rng.uniform(0.018, 0.055)), window[1])
    return np.round(mic.clip(-1, 0.9999) * 32768).astype(np.int16), window, end, onset


def summary(rows):
    by = defaultdict(list)
    for row in rows:
        by[row["condition"]].append(row)
    result = {}
    for label, group in by.items():
        valid = [r for r in group if r["reason"] == "measured"]
        item = {
            "attempts": len(group),
            "measured": len(valid),
            "exclusions": {
                why: sum(r["reason"] == why for r in group)
                for why in sorted({r["reason"] for r in group})
                if why != "measured"
            },
        }
        for key in ("ask_end_error_ms", "answer_onset_error_ms", "latency_error_ms"):
            errors = [abs(r[key]) for r in valid if key in r]
            item[key + "_abs_p50_p90"] = (
                list(np.percentile(errors, [50, 90])) if errors else None
            )
        if not label.endswith("_only"):
            absolute = [abs(r["latency_error_ms"]) for r in valid]
            item["interval_within_100_ms"] = sum(err <= 100 for err in absolute)
            item["max_abs_interval_error_ms"] = max(absolute, default=None)
        result[label] = item
    return result


def failed_targets(results):
    failures = []
    for condition in (
        "quiet",
        "echo",
        "overlap",
        "ask_echo_only",
        "lamp_echo_only",
        "lamp_reflection_only",
    ):
        counts = results.get(condition)
        if not counts or not counts["attempts"]:
            failures.append(f"{condition}: missing fixtures")
            continue
        if condition.endswith("_only"):
            if counts["measured"]:
                failures.append(f"{condition}: false answer")
            continue
        if counts["measured"] < 0.8 * counts["attempts"]:
            failures.append(f"{condition}: coverage below 80%")
        for boundary in ("ask_end", "answer_onset"):
            errors = counts[f"{boundary}_error_ms_abs_p50_p90"]
            if not errors or not np.isfinite(errors[1]) or errors[1] > 100:
                failures.append(f"{condition}: {boundary} p90 outside 100 ms")
    return failures


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--seed", type=int, required=True)
    p.add_argument("--per-condition", type=int, default=24)
    p.add_argument(
        "--split",
        choices=["development", "challenge", "held-out", "requalification"],
        required=True,
    )
    p.add_argument(
        "--cache", type=Path, help="optional cache of synthetic dry TTS only"
    )
    p.add_argument("--out", type=Path, required=True)
    args = p.parse_args()
    if args.per_condition <= 0:
        p.error("--per-condition must be positive")
    rng = np.random.default_rng(args.seed)
    rows = []
    with tempfile.TemporaryDirectory() as temp:
        directory = args.cache or Path(temp)
        directory.mkdir(exist_ok=True, parents=True)
        offset = {
            "development": 0,
            "challenge": 6,
            "held-out": 12,
            "requalification": 18,
        }[args.split]
        for cond in (
            "quiet",
            "echo",
            "overlap",
            "ask_echo_only",
            "lamp_echo_only",
            "lamp_reflection_only",
        ):
            for i in range(args.per_condition):
                idx = offset + i % 6
                voice_group = offset // 2
                v = (i // 2) % 3 + voice_group
                speed = None if i % 2 == 0 else 155 + 10 * (i % 4)
                ask = dry_speech(synth(directory, ASKS[idx], VOICES[v], speed))
                answer = dry_speech(
                    synth(
                        directory,
                        ANSWERS[idx],
                        VOICES[voice_group + (v + 1) % 3],
                        speed + 5 if speed else None,
                    )
                )
                mic, window, truth_end, truth_on = scene(rng, ask, answer, cond)
                second_render = directory / "independent"
                second_render.mkdir(exist_ok=True)
                reference = synth(second_render, ASKS[idx], VOICES[v], speed)
                m = measure(mic, RATE, reference, RATE, window, attributed=True)
                row = {"condition": cond, "fixture": i, "reason": m.reason}
                if m.reason == "measured" and not cond.endswith("_only"):
                    row.update(
                        ask_end_error_ms=(m.ask_end - truth_end) / 16,
                        answer_onset_error_ms=(m.answer_start - truth_on) / 16,
                        latency_error_ms=(
                            (m.answer_start - m.ask_end) - (truth_on - truth_end)
                        )
                        / 16,
                    )
                rows.append(row)
    result = {
        "seed": args.seed,
        "split": args.split,
        "summary": summary(rows),
        "rows": rows,
    }
    result["failed_targets"] = failed_targets(result["summary"])
    args.out.write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result["summary"], indent=2))
    if result["failed_targets"]:
        raise SystemExit(", ".join(result["failed_targets"]))


if __name__ == "__main__":
    main()
