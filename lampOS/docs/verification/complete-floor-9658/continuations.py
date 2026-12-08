"""Build the 18 synthetic continuations around the two silence floors on macOS."""

import argparse
import array
import json
import subprocess
import tempfile
import wave
from pathlib import Path

QUESTIONS = [
    ("A3", "Moira", "before it ripens?"),
    ("A10", "Samantha", "and then plus seven?"),
    ("A13", "Moira", "if it is seawater?"),
]


def suffix(voice, words, directory):
    aiff = directory / "suffix.aiff"
    subprocess.run(["say", "-v", voice, "-o", str(aiff), words], check=True)
    raw = subprocess.check_output(
        [
            "ffmpeg",
            "-loglevel",
            "error",
            "-i",
            str(aiff),
            "-ac",
            "1",
            "-ar",
            "16000",
            "-f",
            "s16le",
            "-",
        ]
    )
    samples = array.array("h", raw)
    start = next(i for i, x in enumerate(samples) if abs(x) > 150)
    return samples[start:].tobytes()


def generate(source, baseline, output):
    stock = {}
    for line in baseline.read_text().splitlines():
        row = json.loads(line)
        if row["profile"] == "stock" and row["dials"] == "after":
            stock[row["clip"]] = row["turns"][-1]
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as temp:
        for key, voice, words in QUESTIONS:
            turn = stock[key]
            if (turn["basis"], turn["silence_ms"]) != ("model_complete", 400):
                raise ValueError(f"{key} needs a complete 400 ms baseline End")
            speech_end = turn["end_ms"] - turn["silence_ms"]
            with wave.open(str(source / (key + ".wav")), "rb") as stream:
                if (
                    stream.getnchannels(),
                    stream.getsampwidth(),
                    stream.getframerate(),
                ) != (1, 2, 16000):
                    raise ValueError("expected mono 16 kHz S16LE")
                original = stream.readframes(stream.getnframes())
            continuation = suffix(voice, words, Path(temp))
            for gap in (320, 340, 360, 380, 400, 420):
                boundary = (speech_end + gap) * 32
                path = output / f"{key}-pause-{gap}.wav"
                with wave.open(str(path), "wb") as stream:
                    stream.setparams((1, 2, 16000, 0, "NONE", ""))
                    stream.writeframes(
                        original[:boundary].ljust(boundary, b"\0") + continuation
                    )
                yield {"id": path.stem, "wav": str(path.resolve())}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    print(json.dumps(list(generate(args.source, args.baseline, args.output))))
