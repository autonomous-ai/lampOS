"""Read local lamp-bus recordings and locate attributed speech on the room mic."""

import base64
import json
import re
import unicodedata
from pathlib import Path

import numpy as np
from scipy.io import wavfile

from acoustic import measure

RATE = 16_000
BLOCK_US = 20_000


def records(path, topic):
    with Path(path).open("rb") as stream:
        for number, line in enumerate(stream, 1):
            try:
                record = json.loads(line)
                if "declaration" in record:
                    if record.get("topic", topic) != topic:
                        raise ValueError("topic mismatch")
                    continue
                header = record["header"]
                if header["topic"] != topic:
                    raise ValueError("topic mismatch")
                yield header, base64.b64decode(record["payload_b64"], validate=True)
            except (KeyError, TypeError, ValueError) as error:
                raise ValueError(f"{path}:{number}: invalid {topic} record") from error


def audio_windows(path, windows, topic="mic1/audio", *, wall=False):
    """Read ordered windows. Ledger wall time selects blocks, PCM counts locate words."""
    stream = iter(records(path, topic))
    item = next(stream, None)
    previous_end = -1
    for start, end in windows:
        if not previous_end <= start < end:
            raise ValueError("overlapping or unordered play windows")
        previous_end = end
        chunks = []
        origin = previous = None
        reason = None

        def window_clock(header):
            return header["at_unix_ms"] * 1000 if wall else header["at_us"]

        while item is not None and window_clock(item[0]) <= end:
            header, payload = item
            item = next(stream, None)
            at = header["at_us"]
            if window_clock(header) < start:
                continue
            info, pcm = payload.split(b"\n", 1)
            info = json.loads(info)
            if (
                header["enc"] != "json+pcm"
                or info["sample_format"] != "S16LE"
                or info["sample_rate"] != RATE
                or info["channels"] != 1
                or len(pcm) != 640
            ):
                reason = "invalid_audio"
            if topic == "mic1/audio" and header["source"] != "ears":
                reason = "unverified_room_source"
            identity = (header["boot"], header["seq"], info["sequence"], at)
            if previous is not None:
                boot, seq, block, last = previous
                if (
                    identity[:3] != (boot, seq + 1, block + 1)
                    or at < last
                    or abs(at - last - BLOCK_US) > 80_000
                ):
                    reason = "capture_gap"
            else:
                origin = at - BLOCK_US
            previous = identity
            chunks.append(pcm)
        if not chunks:
            reason = "missing_audio"
        if (
            reason is None
            and abs(previous[3] - origin - len(chunks) * BLOCK_US) > 100_000
        ):
            reason = "capture_clock"
        yield (
            reason,
            origin,
            np.frombuffer(b"" if reason else b"".join(chunks), dtype="<i2"),
        )


def words(text):
    normal = unicodedata.normalize(
        "NFKD", text.casefold().replace("’", "'").replace("đ", "d")
    )
    folded = "".join(c for c in normal if not unicodedata.combining(c))
    return re.findall(r"[a-z0-9]+(?:'[a-z]+)?", folded)


def score_audio(
    pcm, origin, reference, first_audio_us, recognize, accept, *, direct=None
):
    """The lamp handoff bounds a search. Both reported endpoints come from room PCM."""
    center = round((first_audio_us - origin) * RATE / 1e6)
    lo, hi = (
        max(0, center - round(0.30 * RATE)),
        min(len(pcm), center + round(1.60 * RATE)),
    )
    rate, ref = wavfile.read(reference)
    measured = measure(pcm, RATE, ref, rate, (lo, hi), attributed=True)
    if measured.reason != "measured":
        return {"reason": measured.reason}
    # Decode from before the onset. Reject another sound or an uncertain word
    # at the edge, even if a real answer can be recognized further into the clip.
    start = max(0, measured.answer_start - round(0.12 * RATE))
    candidate = {
        "onset_ms": round(measured.latency_ms, 2),
        "playout_to_onset_ms": round((measured.answer_start - center) * 1000 / RATE, 2),
    }
    if recognize is None:
        return {"reason": "unverified_answer_words", **candidate}
    tokens = recognize(pcm[start : measured.answer_start + 5 * RATE])
    heard = [t[0] for t in tokens]
    if not heard or not accept(heard):
        return {"reason": "unverified_answer_words", **candidate}
    _, word_at, probability = tokens[0]
    if (
        probability < 0.65
        or abs(start + word_at * RATE - measured.answer_start) > 0.125 * RATE
    ):
        return {"reason": "unverified_word_edge", **candidate}
    # Whisper can assign the first word to 0.0 in its input even when it only
    # occurs later. A detached click and then silence cannot support that word.
    edge = pcm[measured.answer_start : measured.answer_start + round(0.48 * RATE)]
    frames = edge[: len(edge) // 160 * 160].astype(float).reshape(-1, 160)
    if len(frames) < 16:
        return {"reason": "short_word_evidence", **candidate}
    levels = np.sqrt(np.mean(frames**2, axis=1))
    quiet = levels < max(
        2.0, 3 * np.median(np.abs(pcm[:1600].astype(float))), 0.035 * np.max(levels)
    )
    if np.any(np.convolve(quiet.astype(int), np.ones(14, dtype=int), "valid") == 14):
        return {"reason": "detached_or_short_word", **candidate}
    # Require the opening word in a separate decode that cannot use the
    # following sentence to reconstruct it.
    early = recognize(pcm[start : measured.answer_start + round(0.75 * RATE)])
    if not early or early[0][0] != tokens[0][0] or early[0][2] < 0.55:
        return {"reason": "unverified_isolated_word", **candidate}
    return {
        **candidate,
        "reason": "measured",
        "direct": bool(direct and direct(heard)),
        "latency_ms": round(measured.latency_ms, 2),
        "playout_to_word_ms": round((measured.answer_start - center) * 1000 / RATE, 2),
    }
