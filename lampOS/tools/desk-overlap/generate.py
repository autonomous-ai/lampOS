"""Build file-only synthetic desk scenarios. Reads the held-out dry TTS archive."""

import argparse
import csv
import hashlib
import io
import itertools
import json
import subprocess
import tarfile
import warnings
from pathlib import Path

import numpy as np
from scipy import signal
from scipy.io import wavfile

RATE = 16000
# Held-out source IDs picked from transcripts/styles, before scoring.
CALLS = (
    ("Daniel", 687, 383),
    ("Eric", 94, 428),
    ("verse", 315, 84),
    ("echo", 85, 1544),
    ("Sadaltager", 460, 1214),
    ("Laomedeia", 1877, 2241),
)
ANSWERS = [
    "The next appointment is in half an hour. You have time to finish what you are doing. I can also read back your list for the afternoon.",
    "There are three items on the list. Take the blue folder, pick up the keys, and bring the book back to the desk before lunch.",
    "The timer still has seven minutes left. Your next reminder is tomorrow morning and the weather is expected to be cool.",
    "Today is Tuesday. Your next call starts after lunch and the meeting is in the small room on the second floor.",
]
SELF_NAMES = [
    "You can say Hey Lamp to ask me the time. Would you like to set a timer too?",
    "If you say Hello Lamp, I can answer a question. Your new reminder is set.",
    "The example says Hi Lamp, what day is it? That is how to ask me about the date.",
]
DESK = [
    "Could you send me the notes when you're finished?",
    "Hey Liam, how did the meeting go?",
    "The desk lamp on the right is brighter than the other one.",
    "Can we talk after lunch about the work for Friday?",
    "Helen, I found the blue folder in the office.",
    "Please wait a minute. I need to check the time.",
    "Hi Sam, is there enough room on that shelf?",
    "There were two other people in the meeting today.",
]
MEDIA = [
    "Welcome back to our afternoon program. Here are the latest scores from the weekend.",
    "In this episode we visit a small coastal town and meet the people who live there.",
    "Our next story is about the weather. Rain is expected this evening across the county.",
    "Look at the lamp on the wall. Its warm light changes the color of the whole room.",
]


def audio(path):
    with warnings.catch_warnings():
        warnings.simplefilter("ignore", wavfile.WavFileWarning)
        sr, x = wavfile.read(path)
    if x.dtype == np.int16:
        x = x.astype(float) / 32768
    elif x.dtype == np.int32:
        x = x.astype(float) / 2147483648
    elif x.dtype.kind == "f":
        x = x.astype(float)
    else:
        raise ValueError(f"unsupported WAV dtype {x.dtype}")
    if x.ndim == 2:
        x = x.mean(axis=1)
    import math

    g = math.gcd(sr, RATE)
    return signal.resample_poly(x, RATE // g, sr // g) if sr != RATE else x


def trim(x):
    blocks = np.pad(x, (0, (-len(x)) % 160)).reshape(-1, 160)
    rms = np.sqrt(np.mean(blocks**2, axis=1))
    active = np.flatnonzero(rms > max(rms) * 0.018)
    return x[160 * active[0] : 160 * (active[-1] + 1)]


def rms(x):
    return float(np.sqrt(np.mean(np.square(x))))


def put(track, x, p):
    n = min(len(track) - p, len(x))
    if n > 0:
        track[p : p + n] += x[:n]


def voice_cache(root):
    cache = {}

    def say(text, voice):
        key = hashlib.sha256((text + voice).encode()).hexdigest()
        if key not in cache:
            path = root / (key + ".wav")
            if not path.exists():
                subprocess.run(
                    [
                        "say",
                        "-o",
                        str(path),
                        "--data-format=LEI16@16000",
                        "-v",
                        voice,
                        "--",
                        text,
                    ],
                    check=True,
                )
            x = trim(audio(path))
            cache[key] = x / max(0.001, rms(x))
        return cache[key]

    return say


def sources(archive, playlist):
    with playlist.open() as f:
        rows = {int(r["order"]): r for r in csv.DictReader(f, delimiter="\t")}
    chosen = {}
    for voice, normal, soft in CALLS:
        for style, idx in (("normal", normal), ("soft", soft)):
            row = rows[idx]
            assert (row["label"], row["split"], row["voice"], row["style"]) == (
                "call",
                "test",
                voice,
                style,
            )
            chosen[row["file"]] = (row, idx)
    dry = {}
    with tarfile.open(archive, "r:") as t:
        for m in t:
            name = m.name.removeprefix("./")
            if name in chosen:
                row, idx = chosen[name]
                b = t.extractfile(m).read()
                assert hashlib.sha256(b).hexdigest() == row["sha256"]
                dry[idx] = trim(audio(io.BytesIO(b)))
    assert len(dry) == len(chosen) == 12
    return dry


def caller_path(x, side, distance):
    # Virtual desk paths only. Side changes high-frequency shadow and reflections.
    low = signal.sosfilt(signal.butter(2, 2400, fs=RATE, output="sos"), x)
    x = low + 10 ** ((-2 if side == "left" else -5) / 20) * (x - low)
    taps = np.zeros(1000)
    taps[round(distance / 343 * RATE)] = 1
    if side == "left":
        taps[[160, 350, 590]] = [0.26, -0.12, 0.07]
    else:
        taps[[190, 425, 660]] = [0.29, 0.13, -0.09]
    return signal.fftconvolve(x, taps)


def echo_path(render):
    taps = np.zeros(2700)
    # 40 ms queue hint plus 2 ms direct path, then early and decaying desk reflections.
    taps[[672, 750, 895, 1110, 1580]] = [0.85, 0.32, -0.17, 0.13, 0.06]
    taps[673:] += np.random.default_rng(190233).normal(
        0, 0.009, len(taps) - 673
    ) * np.exp(-np.arange(len(taps) - 673) / 435)
    return signal.fftconvolve(render, taps)[: len(render)]


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("archive", type=Path)
    p.add_argument("playlist", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("--quote-interruptions", action="store_true")
    a = p.parse_args()
    a.out.mkdir(exist_ok=True, parents=True)
    if (a.out / "manifest.json").exists():
        raise SystemExit("use a fresh output directory")
    cache = a.out / "tts"
    cache.mkdir(exist_ok=True)
    dry = sources(a.archive, a.playlist)
    say = voice_cache(cache)
    utterances = [say(t, ["Samantha", "Karen"][i % 2]) for i, t in enumerate(ANSWERS)]
    rows = []
    rng = np.random.default_rng(20261202)

    def reply(start, waveform, text):
        # Accepted render ownership in 16 kHz source samples, before resampling.
        return {"start": start, "end": start + len(waveform), "text": text}

    def save(key, render, mic, meta, replies):
        folder = a.out / key
        folder.mkdir(exist_ok=True)
        r24 = signal.resample_poly(render, 3, 2)
        assert len(mic) % 320 == 0 and len(r24) * 2 == len(mic) * 3

        def pcm(x):
            if np.max(abs(x)) >= 0.9999:
                raise ValueError("clipped synthetic input")
            return np.rint(x * 32768).astype("<i2")

        blocks = np.column_stack((pcm(r24).reshape(-1, 240), pcm(mic).reshape(-1, 160)))
        blocks.tofile(folder / "mix.pcm")
        spans = [dict(r, end=min(r["end"], len(mic))) for r in replies]
        (folder / "render-text.json").write_text(json.dumps(spans))
        rows.append(dict(id=key, seconds=len(mic) / RATE, **meta))

    for voice, normal, soft in CALLS:
        for style, idx in (("normal", normal), ("soft", soft)):
            for side, distance in itertools.product(("left", "right"), (0.5, 1.0)):
                original = dry[idx]
                caller = caller_path(original, side, distance)
                # Set active-level proxy on the opening 650 ms, not the trailing instruction.
                level = (-30 if style == "normal" else -36) - 20 * np.log10(
                    distance / 0.5
                )
                caller *= 10 ** (level / 20) / rms(caller[:10400])
                n = 8 * RATE
                at = round(RATE * rng.uniform(3.05, 3.45))
                near = np.zeros(n)
                put(near, caller, at)
                noise = rng.normal(0, 0.00042, n)
                render = np.zeros(n)
                line = int(rng.integers(len(utterances)))
                u = utterances[line]
                pos = round(RATE * rng.uniform(0.10, 0.35))
                put(render, u, pos)
                replies = [reply(pos, u, ANSWERS[line])]
                base_echo = echo_path(render)
                echo_level = rms(base_echo[at : at + 10400])
                assert echo_level > 0.08
                gid = f"{idx}-{side}-{int(distance * 100)}"
                common = {
                    "group": gid,
                    "voice": voice,
                    "style": style,
                    "side": side,
                    "meters": distance,
                    "source_id": idx,
                    "onset_ms": round(at / RATE * 1000, 3),
                    "end_ms": round((at / RATE + 1.8) * 1000, 3),
                }
                save(
                    gid + "-clear",
                    np.zeros(n),
                    near + noise,
                    dict(**common, kind="clear", ratio=None, scale=1.0),
                    [],
                )
                for ratio in (-10, 0, 10):
                    gain = rms(caller[:10400]) / echo_level * 10 ** (-ratio / 20)
                    far = render * gain
                    mic_echo = base_echo * gain
                    # Shared headroom across the call and its exact no-caller control.
                    scale = min(
                        1.0,
                        0.87
                        / max(
                            np.max(abs(far)),
                            np.max(abs(near + noise + mic_echo)),
                            np.max(abs(noise + mic_echo)),
                        ),
                    )
                    base = dict(**common, ratio=ratio, scale=round(float(scale), 6))
                    for kind, fg in (("overlap", near), ("lamp_twin", 0)):
                        key = f"{gid}-{ratio}-{kind}"
                        save(
                            key,
                            scale * far,
                            scale * (fg + noise + mic_echo),
                            dict(**base, kind=kind),
                            replies,
                        )
    # Long matched negative exposures: synthetic desk conversations, broadcasts,
    # and actual speak-to-the-lamp examples spoken by the simulated lamp alone.
    for kind, lines in (
        ("desk_talk", DESK),
        ("media", MEDIA),
        ("lamp_reply", ANSWERS),
        ("lamp_quotes_name", SELF_NAMES),
    ):
        for index in range(2):
            n = 120 * RATE
            far = np.zeros(n)
            ambient = np.zeros(n)
            pos = RATE
            talk = far if kind.startswith("lamp_") else ambient
            j = 0
            replies = []
            while pos < n - RATE:
                v = ["Samantha", "Karen", "Daniel", "Moira"][(j + index) % 4]
                text = lines[(j + index) % len(lines)]
                x = say(text, v) * rng.uniform(0.022, 0.065)
                if talk is far:
                    replies.append(reply(pos, x, text))
                put(talk, x, pos)
                pos += len(x) + round(RATE * rng.uniform(0.35, 1.4))
                j += 1
            # Half the desk/media exposure includes an unrelated lamp reply.
            if kind in ("desk_talk", "media") and index:
                pos = RATE // 4
                while pos < n - 2 * RATE:
                    line = int(rng.integers(len(utterances)))
                    x = utterances[line] * 0.037
                    replies.append(reply(pos, x, ANSWERS[line]))
                    put(far, x, pos)
                    pos += len(x) + round(2.5 * RATE)
            mic = echo_path(far) + ambient + rng.normal(0, 0.00042, n)
            save(
                f"{kind}-{index}",
                far,
                mic,
                {
                    "kind": kind,
                    "group": kind,
                    "ratio": None,
                    "voice": None,
                    "style": None,
                    "side": None,
                    "meters": None,
                    "onset_ms": None,
                    "end_ms": None,
                },
                replies,
            )

    if a.quote_interruptions:
        # Force caller and lamp to start their wake phrases together. The
        # preceding neutral reply exercises the transition in the same stream.
        first = "The timer is set."
        lead = say(first, "Samantha")
        for i, (voice, normal, soft) in enumerate(CALLS):
            for idx, style in ((normal, "normal"), (soft, "soft")):
                side = "left" if i % 2 == 0 else "right"
                near = np.zeros(8 * RATE)
                at = 3 * RATE
                caller = caller_path(dry[idx], side, 1)
                caller *= 10 ** ((-36 if style == "normal" else -42) / 20) / rms(
                    caller[:10400]
                )
                put(near, caller, at)
                text = ("Hey Lamp", "Hi Lamp", "Hello Lamp")[
                    i % 3
                ] + ", that's the phrase you can use to ask me for the time."
                phrase = say(text, "Karen")
                playback = np.zeros_like(near)
                put(playback, lead, RATE // 4)
                put(playback, phrase, at)
                replies = [reply(RATE // 4, lead, first), reply(at, phrase, text)]
                echo = echo_path(playback)
                noise = rng.normal(0, 0.00042, len(near))
                for ratio in (-10, 0):
                    gain = (
                        rms(near[at : at + 10400])
                        / rms(echo[at : at + 10400])
                        * 10 ** (-ratio / 20)
                    )
                    group = f"quote-{idx}"
                    for kind, fg in (("quote_overlap", near), ("quote_twin", 0)):
                        save(
                            f"{group}-{ratio}-{kind}",
                            playback * gain,
                            fg + echo * gain + noise,
                            {
                                "kind": kind,
                                "group": group,
                                "source_id": idx,
                                "meters": 1.0,
                                "side": side,
                                "voice": voice,
                                "style": style,
                                "ratio": ratio,
                                "onset_ms": 3000,
                                "end_ms": 4800,
                            },
                            replies,
                        )
    (a.out / "manifest.json").write_text(json.dumps(rows, indent=2))
    print(len(rows), "scenes", sum(r["seconds"] for r in rows), "seconds")


if __name__ == "__main__":
    main()
