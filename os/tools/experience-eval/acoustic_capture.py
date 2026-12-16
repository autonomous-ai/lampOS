"""Read a stopped experience-eval PCMBuffer. Keeps only numeric trial results."""

import subprocess
import tempfile
import wave
from collections import Counter
from math import ceil, floor, isfinite
from pathlib import Path

import numpy as np

from acoustic import measure

RATE = 16000
VERSION = "kr3-acoustic/1"


def render_ask(text, voice=None):
    """Re-render a known synthetic play only, with the runner's default rate."""
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "synthetic.wav"
        cmd = ["say", "-o", str(path), "--data-format=LEI16@16000"]
        subprocess.run(
            cmd + (["-v", voice] if voice else []) + ["--", text],
            check=True,
            timeout=25,
            capture_output=True,
        )
        with wave.open(str(path)) as stream:
            if (
                stream.getnchannels(),
                stream.getsampwidth(),
                stream.getframerate(),
            ) != (1, 2, RATE):
                raise ValueError("unexpected synthetic PCM format")
            return np.frombuffer(stream.readframes(stream.getnframes()), dtype="<i2")


def search_window(handoff_mac_s, clock_uncertainty_s):
    """Known owned handoff converted to Mac time. Limits only the answer search."""
    if (
        type(handoff_mac_s) not in (int, float)
        or not isfinite(handoff_mac_s)
        or type(clock_uncertainty_s) not in (int, float)
        or not 0 <= clock_uncertainty_s <= 0.1
    ):
        return None
    return (
        handoff_mac_s - 0.20 - clock_uncertainty_s,
        handoff_mac_s + 1.50 + clock_uncertainty_s,
    )


def capture_slice(buffer, start, end):
    """Return first sample time and int16 samples. Refuse gaps > half a sample."""
    if buffer.error:
        return None
    if not isfinite(start) or not isfinite(end) or not 0 < end - start <= 25:
        return None
    parts = []
    origin = None
    count = 0
    for a, b, data in buffer.chunks:
        if b <= start or a >= end:
            continue
        n, odd = divmod(len(data), 2)
        if (
            not isfinite(a)
            or not isfinite(b)
            or odd
            or n == 0
            or abs((b - a) * RATE - n) > 0.5
        ):
            return None
        if origin is None:
            if a > start or b <= start:
                return None
            first = max(0, ceil((start - a) * RATE))
            origin = a + first / RATE
        else:
            if abs((a - origin) * RATE - count) > 0.5:
                return None
            first = 0
        last = min(n, ceil((end - a) * RATE))
        parts.append(
            np.frombuffer(data, dtype="<i2", count=last - first, offset=2 * first)
        )
        count += last - first
    if origin is None or origin + count / RATE < end - 0.5 / RATE:
        return None
    return origin, np.concatenate(parts)


def turn_record(buffer, play, line, reference, window):
    """reference = (PCM, rate). window is provided only for independently owned audio."""

    def unknown(reason):
        return {"version": VERSION, "reason": reason}

    if line.get("unknown_reason") or line.get("outcome") in (
        None,
        "unknown",
        "ambiguous",
    ):
        return unknown("unattributed")
    if (
        play.get("scored") is False
        or line.get("expect") not in (None, "answer")
        or line.get("outcome") != "answered"
    ):
        return unknown("ineligible_turn")
    if (
        line.get("direct") is not True
        or line.get("request_count") != 1
        or line.get("request_id") is None
        or line.get("unknown_reason")
        or window is None
    ):
        return unknown("unattributed")
    if reference is None:
        return unknown("missing_reference")
    t0, t1 = play.get("t0"), play.get("t1")
    if (
        not isinstance(window, (tuple, list))
        or len(window) != 2
        or not all(type(t) in (int, float) and isfinite(t) for t in (t0, t1, *window))
    ):
        return unknown("invalid_window")
    lo, hi = window
    if not t0 < t1 or not t0 < lo < hi or hi - lo > 3:
        return unknown("invalid_window")
    clip = capture_slice(buffer, t0 - 0.7, max(t1 + 0.3, hi + 0.1))
    if clip is None:
        return unknown("capture_discontinuity")
    origin, samples = clip
    try:
        m = measure(
            samples,
            RATE,
            *reference,
            (ceil((lo - origin) * RATE), floor((hi - origin) * RATE)),
            attributed=True,
        )
    finally:
        samples.fill(0)
    if m.reason != "measured":
        return unknown(m.reason)
    if not t0 <= origin + m.ask_end / RATE <= t1 + 0.3:
        return unknown("ask_outside_play")
    return {
        "version": VERSION,
        "reason": "measured",
        "origin_mac_s": origin,
        "rate": RATE,
        "ask_end": m.ask_end,
        "answer_start": m.answer_start,
    }


def annotate(buffer, plays, lines, references, owned_windows):
    """Attach counts/timings before snapshot, keyed by the raw per-run utterance ID.

    references and owned_windows contain in-memory values only. The caller
    supplies windows for unique, independently identified lamp answers only.
    Legacy play indices are accepted only when the play has no utterance_id key.
    """
    by_id = {}
    duplicates = set()
    for i, play in enumerate(plays):
        uid = play.get("utterance_id", i)
        if uid in by_id:
            duplicates.add(uid)
        by_id[uid] = play
    frequency = Counter(line.get("utterance_id") for line in lines)
    requests = Counter(
        (line.get("request_epoch"), line["request_id"])
        for line in lines
        if line.get("request_id") is not None
    )
    for line in lines:
        uid = line.get("utterance_id")
        if uid is None or uid not in by_id or uid in duplicates or frequency[uid] != 1:
            line["acoustic"] = {"version": VERSION, "reason": "ambiguous_play"}
        elif requests[(line.get("request_epoch"), line.get("request_id"))] > 1:
            line["acoustic"] = {"version": VERSION, "reason": "unattributed"}
        else:
            line["acoustic"] = turn_record(
                buffer, by_id[uid], line, references.get(uid), owned_windows.get(uid)
            )
