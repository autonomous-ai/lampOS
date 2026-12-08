"""Repeat an offline, same-question STT experiment on synthetic Mac voices."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import time
import wave

import numpy as np


def digest(data):
    return hashlib.sha256(data).hexdigest()


def fixture(row, output):
    path = output / f"{row['voice']}-{row['play']}.wav"
    if not path.exists():
        subprocess.run(
            [
                "/usr/bin/say",
                "-v",
                row["voice"],
                "--file-format=WAVE",
                "--data-format=LEI16@16000",
                "-o",
                path,
                row["script"],
            ],
            check=True,
        )
    if digest(path.read_bytes()) != row["wav_sha256"]:
        raise ValueError("synthesized waveform differs from frozen voice")
    with wave.open(str(path)) as wav:
        samples = np.frombuffer(wav.readframes(wav.getnframes()), dtype="<i2")
    scaled = np.clip(samples.astype(float) * row["linear_gain"], -32768, 32767).astype(
        "<i2"
    )
    length = (9600 + len(samples) + 159) // 160 * 160 + 40000
    audio = np.zeros(length)
    audio[9600 : 9600 + len(samples)] = scaled
    state = 0x2545F4914F6CDD1D
    mask = (1 << 64) - 1
    for i in range(length):
        state ^= (state << 13) & mask
        state ^= state >> 7
        state ^= (state << 17) & mask
        audio[i] += ((state >> 11) / (1 << 53) * 2 - 1) * 40
    pcm = np.clip(audio, -32768, 32767).astype("<i2")
    if digest(pcm.tobytes()) != row["pcm_sha256"]:
        raise ValueError("capture PCM differs from frozen front end")
    vad = np.unpackbits(np.frombuffer(bytes.fromhex(row["vad_bits"]), dtype="u1"))[
        : len(pcm) // 160
    ]
    if digest(vad.tobytes()) != row["vad_sha256"]:
        raise ValueError("VAD differs from frozen front end")
    return pcm, vad


def capture(model, pcm, vad, delay):
    def decode(pcm):
        began = time.perf_counter_ns()
        segments, _ = model.transcribe(
            pcm.astype("float32") / 32768,
            language="en",
            temperature=0,
            beam_size=3,
            vad_filter=False,
            condition_on_previous_text=False,
        )
        words = " ".join(s.text.strip() for s in segments if s.text.strip())
        return words, round((time.perf_counter_ns() - began) / 1e6, 3)

    speech = np.flatnonzero(vad)
    start = max(0, int(speech[0]) - 30)
    end = int(speech[-1]) + delay // 10
    assert delay % 10 == 0 and end < len(vad)
    voiced = quiet = last_count = 0
    ready = -1
    attempts = []
    for i in range(start, end):
        voiced += int(vad[i])
        quiet = 0 if vad[i] else quiet + 1
        if (
            quiet != 15
            or voiced < 50
            or i * 10 < ready
            or (attempts and voiced - last_count < 15)
        ):
            continue
        text, cost = decode(pcm[start * 160 : (i + 1) * 160])
        ready = i * 10 + cost
        attempts.append(
            dict(
                submitted_ms=i * 10,
                ready_ms=ready,
                cost_ms=cost,
                text=text,
                later_voice=bool(any(vad[i + 1 : end + 1])),
            )
        )
        last_count = voiced
        if len(attempts) == 2:
            break
    final, cost = decode(pcm[start * 160 : (end + 1) * 160])
    return dict(
        start_ms=start * 10,
        end_ms=end * 10,
        final=final,
        final_decode_ms=cost,
        attempts=attempts,
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("work", type=Path)
    parser.add_argument(
        "--local-model",
        type=Path,
        help="local faster-whisper base.en directory; omit to verify PCM only",
    )
    args = parser.parse_args()
    args.work.mkdir(exist_ok=True, parents=True)
    model = None
    if args.local_model:
        from faster_whisper import WhisperModel

        model = WhisperModel(
            str(args.local_model),
            device="cpu",
            compute_type="int8",
            cpu_threads=2,
            num_workers=1,
            local_files_only=True,
        )
    rows = Path(__file__).with_name("end-readiness.jsonl").read_text().splitlines()
    for line in rows:
        row = json.loads(line)
        pcm, vad = fixture(row, args.work)
        if model:
            row.update(capture(model, pcm, vad, row["detector_quiet_ms"]))
        print(
            json.dumps(
                row
                if model
                else dict(voice=row["voice"], play=row["play"], pcm_verified=True)
            ),
            flush=True,
        )
