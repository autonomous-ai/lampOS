"""Measure two speech boundaries on one host-microphone sample clock (RAM only)."""

from dataclasses import dataclass
from math import gcd

if __name__ == "__main__":
    import os

    for variable in ("OPENBLAS_NUM_THREADS", "VECLIB_MAXIMUM_THREADS", "OMP_NUM_THREADS", "MKL_NUM_THREADS"):
        os.environ[variable] = "2"

import numpy as np
from scipy import fft, signal
from scipy.sparse.linalg import LinearOperator, cg


@dataclass(frozen=True)
class Measurement:
    reason: str
    rate: int
    ask_end: int | None = None  # exclusive last-word end, mic sample index
    answer_start: int | None = None

    @property
    def latency_ms(self):
        if self.ask_end is None or self.answer_start is None:
            return None
        return (self.answer_start - self.ask_end) * 1000 / self.rate


def _mono(pcm):
    x = np.asarray(pcm)
    if x.ndim != 1:
        raise ValueError("expected one microphone channel")
    if x.dtype == np.int16:
        return x.astype(np.float64) / 32768
    if not np.issubdtype(x.dtype, np.floating):
        raise ValueError("expected float PCM or signed int16")
    return np.asarray(x, dtype=np.float64)


def _convert(x, rate):
    common = gcd(8000, rate)
    return (
        signal.resample_poly(x, 8000 // common, rate // common) if rate != 8000 else x
    )


def _rms5(x):
    # 5 ms windows at 8 kHz.
    pads = np.pad(x, (0, (-len(x)) % 40))
    return np.sqrt(np.mean(pads.reshape(-1, 40) ** 2, axis=1))


def _align(mic, ref):
    numerator = signal.correlate(mic, ref, mode="valid", method="fft")
    energy = np.r_[0.0, np.cumsum(mic**2)]
    norm = np.sqrt(
        np.maximum(energy[len(ref) :] - energy[: -len(ref)], 0) * np.dot(ref, ref)
    )
    score = np.abs(numerator) / np.maximum(norm, 1e-12)
    best = int(np.argmax(score))
    other = np.r_[score[: max(0, best - 800)], score[best + 801 :]]
    if score[best] < 0.35 or (other.size and other.max() > 0.82 * score[best]):
        return None
    return best


def measure(mic_pcm, mic_rate, ask_pcm, ask_rate, answer_window, *, attributed, input_only=False):
    """Use an isolated played ask and an independently attributed answer window.

    answer_window is (start, stop) in mic samples; it must include room propagation
    and mapping uncertainty. It bounds a search and supplies no acoustic timestamp.
    attributed must be True only for one owned answer in an exclusive empty-room
    turn, with other speech, notifications and overlapping plays excluded upstream.
    """

    def miss(reason):
        return Measurement(reason, mic_rate)

    if attributed is not True:
        return miss("unattributed")
    if not all(
        isinstance(rate, (int, np.integer)) and 8000 <= rate <= 96000
        for rate in (mic_rate, ask_rate)
    ):
        return miss("invalid_rate")
    try:
        mic, ref = _mono(mic_pcm), _mono(ask_pcm)
    except (TypeError, ValueError):
        return miss("invalid_pcm")
    if (
        not isinstance(answer_window, (tuple, list))
        or len(answer_window) != 2
        or not all(isinstance(i, (int, np.integer)) for i in answer_window)
    ):
        return miss("invalid_window")
    lo, hi = answer_window
    if not (
        0 <= lo < hi <= len(mic)
        and len(mic) <= 25 * mic_rate
        and ask_rate // 4 <= len(ref) <= 10 * ask_rate
    ):
        return miss("invalid_window")
    if not np.isfinite(mic).all() or not np.isfinite(ref).all():
        return miss("invalid_pcm")
    if np.mean(np.abs(mic) >= 0.999) > 0.001:
        return miss("clipped")
    mic, ref = _convert(mic, mic_rate), _convert(ref, ask_rate)
    lo, hi = int(np.ceil(lo * 8000 / mic_rate)), int(np.floor(hi * 8000 / mic_rate))
    # A common high pass removes DC/slow rumble without moving the reference
    # relative to the recording. End detection uses the clean direct ask.
    filt = signal.butter(2, 110, fs=8000, btype="highpass", output="sos")
    mic, ref = signal.sosfilt(filt, mic), signal.sosfilt(filt, ref)
    levels = _rms5(ref)
    active = np.flatnonzero(levels > max(np.max(levels) * 0.006, 1e-6))
    if len(active) < 40:
        return miss("weak_reference")
    ref = ref[active[0] * 40 : min(len(ref), (active[-1] + 1) * 40)]
    if len(ref) > len(mic):
        return miss("ask_missing")
    peak = _align(mic, ref)
    if peak is None:
        return miss("ask_unmatched")
    # Allow noise calibration before the ask and fit the echo only to samples
    # before the earliest possible answer. The window may begin during the ask.
    if peak < 1600:
        return miss("no_noise_baseline")
    train = min(len(ref), lo - peak - 80)
    if train < 2400:
        return miss("insufficient_clean_ask")
    pre = 96  # strongest correlation can be a reflection after the direct path
    taps = 1280
    x, y = ref[:train], mic[peak - pre : peak - pre + train]
    # Solve the truncated convolution fit. Treating this as a complete
    # correlation period biases the echo tail when training ends mid-word.
    x = signal.lfilter([1.0, -0.88], [1.0], x)
    y = signal.lfilter([1.0, -0.88], [1.0], y)
    size = fft.next_fast_len(train + taps)
    X = fft.rfft(x, size)
    ridge = np.vdot(x, x) * 0.0003

    def adjoint(v):
        return fft.irfft(np.conj(X) * fft.rfft(v, size), size)[:taps]

    def normal(v):
        fitted = fft.irfft(X * fft.rfft(v, size), size)[:train]
        return adjoint(fitted) + ridge * v

    ir, status = cg(
        LinearOperator((taps, taps), matvec=normal), adjoint(y), maxiter=180, rtol=1e-5
    )
    if status < 0 or not np.isfinite(ir).all():
        return miss("uncertain_ask_path")
    leading = np.flatnonzero(np.abs(ir[: pre + 41]) >= 0.19 * np.max(np.abs(ir)))
    if not len(leading):
        return miss("uncertain_ask_path")
    offset = peak - pre
    ask_end = offset + int(leading[0]) + len(ref)
    prediction = signal.fftconvolve(ref, ir)
    residual = mic.copy()
    n = min(len(prediction), len(mic) - offset)
    residual[offset : offset + n] -= prediction[:n]
    noise = _rms5(mic[: peak - 160])
    floor = max(float(np.quantile(noise, 0.35) * 1.28), 1e-6)
    clean = slice(peak + 240, peak + train - 80)
    denominator = np.linalg.norm(mic[clean])
    leakage = np.linalg.norm(residual[clean]) / max(denominator, 1e-10)
    if leakage > 0.35:
        return miss("ask_cancellation_poor")
    if input_only:
        # Independently confirm the end of the played question in the recording.
        # Check the final 250 ms of the trimmed reference against its fitted path.
        tail = min(2000, len(ref))
        direct = offset + int(leading[0])
        window = slice(direct + len(ref) - tail, ask_end)
        tail_mic = mic[window]
        tail_error = residual[window]
        if ask_end + 800 > len(mic) or len(tail_mic) != tail:
            return miss("question_at_window_edge")
        if np.linalg.norm(tail_mic) < 4 * floor * np.sqrt(tail):
            return miss("weak_question_tail")
        for observed, error in ((tail_mic, tail_error), (tail_mic[-320:], tail_error[-320:])):
            level = np.linalg.norm(observed)
            if level < 3 * floor * np.sqrt(len(observed)) or np.linalg.norm(error) > 0.5 * level:
                return miss("unverified_question_tail")
        return Measurement("input_measured", mic_rate, round(ask_end * mic_rate / 8000))
    # Require a sustained rise above the measured room floor and the local
    # residual echo budget, then locate the start at a lower threshold.
    energy = _rms5(residual)
    predicted = _rms5(mic - residual)
    high = np.maximum(3.5 * floor, predicted * max(0.20, 4.0 * leakage))
    low = np.maximum(1.9 * floor, predicted * max(0.10, 2.5 * leakage))
    first, stop = (lo + 39) // 40, hi // 40
    hot = energy[first:stop] > high[first:stop]
    if len(hot) < 8:
        return miss("short_answer_search")
    starts = np.flatnonzero(
        np.convolve(hot.astype(int), np.ones(8, dtype=int), "valid") >= 6
    )
    if not len(starts):
        return miss("answer_not_heard")
    onset = first + int(starts[0])
    while onset < stop and energy[onset] <= low[onset]:
        onset += 1
    while (
        onset > max(first, first + int(starts[0]) - 5)
        and energy[onset - 1] > low[onset - 1]
    ):
        onset -= 1
    if onset <= first + 1 or onset >= stop - 1:
        return miss("answer_at_search_edge")
    confirm_end = min(stop, onset + 100)
    if (
        onset * 40 <= ask_end + taps
        and np.count_nonzero(energy[onset:confirm_end] > 1.8 * high[onset:confirm_end])
        < 16
    ):
        return miss("weak_answer_evidence")
    if onset * 40 < ask_end:
        until = min(stop, onset + 20)
        distinct = energy[onset:until] > np.maximum(
            4.5 * floor, 0.65 * predicted[onset:until]
        )
        if np.count_nonzero(distinct) < 4:
            return miss("uncertain_overlap")
    # A candidate inside the ask/its reverberation needs an independent
    # confirmation after the modeled room decay. Very short overlaps can abstain.
    clear = (ask_end + 2800 + 39) // 40
    if onset < clear and np.count_nonzero(energy[clear:stop] > 3.5 * floor) < 16:
        return miss("only_ask_tail")
    # Compare multiple voiced portions to the earlier track. A reflection
    # can change the first syllable substantially while preserving later ones.
    sample = onset * 40
    votes = []
    past = mic[: max(0, sample - 80)]
    energy_past = np.r_[0.0, np.cumsum(past**2)]
    # Each index is a possible onset in the earlier recording. Count support
    # across disjoint 80 ms probes, including secondary correlation peaks.
    # Different pitch cycles can maximize each probe in a real delayed copy.
    support = np.zeros(len(past), dtype=np.uint8)
    for advance in (0, 320, 640, 960, 1280):
        probe = residual[sample + advance : min(sample + advance + 640, hi)]
        if (
            len(past) < len(probe)
            or len(probe) < 640
            or np.linalg.norm(probe) < 3 * floor * len(probe) ** 0.5
        ):
            continue
        norm = np.sqrt(
            np.maximum(0, energy_past[len(probe) :] - energy_past[: -len(probe)])
            * np.dot(probe, probe)
        )
        copies = np.abs(
            signal.correlate(past, probe, mode="valid", method="fft")
        ) / np.maximum(norm, 1e-12)
        if advance % 640 == 0 and len(copies) > advance:
            by_onset = copies[advance:]
            cutoff = np.where(
                np.arange(advance, len(copies)) > sample - 2400, 0.65, 0.55
            )
            support[: len(by_onset)] += by_onset >= cutoff
            if np.any(support >= 2):
                return miss("repeated_room_audio")
        best = int(np.argmax(copies))
        threshold = 0.65 if best > sample - 2400 else 0.55
        if copies[best] >= threshold:
            votes.append(best - advance)
    if any(sum(abs(a - b) <= 60 for b in votes) >= 2 for a in votes):
        return miss("repeated_room_audio")
    return Measurement(
        "measured",
        mic_rate,
        round(ask_end * mic_rate / 8000),
        round(onset * 40 * mic_rate / 8000),
    )


def input_report(score, kit, report):
    """Measure one recorded input edge independently of later room gaps."""
    from scipy.io import wavfile

    if report["segment"] != "s0" or report["room_export_present"] is not True:
        raise ValueError("expected an s0 room ledger")
    plays, _ = score.ledger(kit, "s0")
    folder = kit / "s0"
    groups = score.bus_by_play(folder, plays)
    by_play = {p["n"]: (i, p, group) for i, (p, group) in enumerate(zip(plays, groups, strict=True))}
    rows = []
    candidates = []
    for original in report["replies"]:
        row = {k: original[k] for k in ("play", "request", "verdict_seq")}
        if any(v is not None and type(v) is not int for v in row.values()):
            raise ValueError("invalid numeric identity")
        rows.append(row)
        row["reason"] = "ineligible"
        if original["reason"] not in ("measured", "capture_gap") or not original["session"]:
            continue
        if original["warnings"]:
            continue
        decision = original["marks_us"]["endpoint"]
        packet = original["marks_us"]["answer_packet"]
        if not (type(decision) is int and type(packet) is int and 0 <= decision <= packet):
            row["reason"] = "unverified_decision_clock"
            continue
        i, play, group = by_play[row["play"]]
        if play["cohort"] != "question" or not play["whole"] or not play["clear"] or play["person_detected"]:
            continue
        why, anchor = score.attribution(group)
        if why:
            continue
        (header, verdict), = group["voice/turn"]
        if not (header["boot"] == original["boot"] and header["seq"] == row["verdict_seq"]
                and verdict["request"] == row["request"] and
                group["voice/playout"][0][1]["session_id"] == original["session"]):
            raise ValueError("joined file and local verdict disagree")
        start = play["start"] - 650_000
        end = play["end"] + 650_000
        if i + 1 < len(plays):
            end = min(end, plays[i + 1]["start"] - 650_000)
        candidates.append(((start, end), row, original, play, anchor[0]))

    candidates.sort(key=lambda c: c[0])
    windows = score.audio_windows(folder / "audio1/mic1_audio.jsonl",
                                  (c[0] for c in candidates), wall=True)
    for (_, row, original, play, stamp), (why, origin, pcm) in zip(candidates, windows, strict=True):
        if why:
            row["reason"] = why
            continue
        source = kit / "clips" / (play["id"] + ".wav")
        if not source.is_file():
            row["reason"] = "missing_reference"
            continue
        # Reject a decision outside this play's captured lifetime. The
        # acoustic fit may legitimately place the decision before the last word.
        marks = original["marks_us"]
        if marks["endpoint"] < origin or abs(marks["answer_packet"] - stamp) > 25_000_000:
            row["reason"] = "unverified_decision_clock"
            continue
        rate, ref = wavfile.read(source)
        # Fit only to samples before the earliest independently attributed reply.
        lo = min(len(pcm) - 1, max(0, round((stamp - 300_000 - origin) * 16000 / 1e6)))
        edge = measure(pcm, 16000, ref, rate, (lo, len(pcm)), attributed=True, input_only=True)
        row["reason"] = edge.reason
        if edge.ask_end is None:
            continue
        last = origin + round(edge.ask_end * 1_000_000 / 16000)
        prior = original["marks_us"]["last_input"]
        if prior is not None and (type(prior) is not int or abs(prior - last) > 1000):
            row["reason"] = "disagrees_with_room_edge"
            continue
        row["last_input_us"] = last
        row["input_to_decision_us"] = original["marks_us"]["endpoint"] - last
        if prior is not None:
            row["difference_from_full_mark_us"] = last - prior
    return {"segment": "s0", "rows": rows}


if __name__ == "__main__":
    import hashlib
    import json
    import sys
    from pathlib import Path

    scorer, kit, joined = map(Path, sys.argv[1:])
    pins = {
        "score.py": "96838866cf348f09f0049c5e79b2db42adda4cffc9b039a0cc72e19417a4dad0",
        "kr3_room.py": "69b98e73e983ba844e709a0145a38c18ae5d0da7c266d157083d4dd28d68b015",
        "acoustic.py": "cd00f3c4111aed891ceb9e31bdc6d7511d82327b5c707c58ffe81ecbb42ac1f8",
    }
    if any(hashlib.sha256((scorer / name).read_bytes()).hexdigest() != pin for name, pin in pins.items()):
        raise SystemExit("expected original scorer 5657c4f81 and helpers")
    sys.path.insert(0, str(scorer.resolve()))
    import score

    print(json.dumps(input_report(score, kit, json.loads(joined.read_text())), separators=(",", ":")))
