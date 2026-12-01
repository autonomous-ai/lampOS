"""Build the #9204 replay manifests from local Pipecat shards and macOS voices."""
import argparse
import array
import json
from pathlib import Path
import subprocess
import tempfile
import wave

import pyarrow.parquet as parquet


QUESTIONS = [
    "Hey Lamp, what time is it?",
    "Hey Lamp, how long have I been here?",
    "Hey Lamp, is anyone else here?",
    "Hey Lamp, what reminders do I have?",
]
PAUSES = [
    ("Hey Lamp, set a timer for", 850, "five minutes."),
    ("Hey Lamp, I would like to", 1000, "hear the rest of the story."),
    ("Hey Lamp,", 950, "how long have I been here?"),
    ("What time is it", 950, "in Tokyo?"),
    ("Could you remind me", 1100, "to call the dentist tomorrow?"),
    ("Hey Lamp, what reminders do I have", 1000, "for tomorrow morning?"),
    ("Hey Lamp, add milk, eggs,", 900, "and tea to my shopping list."),
    ("Hey Lamp, check the time and", 1020, "tell me my next reminder."),
]


def decode(data, output):
    subprocess.run(
        ["ffmpeg", "-loglevel", "error", "-y", "-i", "pipe:0", "-ar", "16000",
         "-ac", "1", "-c:a", "pcm_s16le", str(output)],
        input=data, check=True,
    )


def spoken(voice, words):
    with tempfile.TemporaryDirectory() as scratch:
        aiff = Path(scratch) / "phrase.aiff"
        wav = aiff.with_suffix(".wav")
        subprocess.run(["say", "-v", voice, "-r", "185", "-o", str(aiff), words], check=True)
        decode(aiff.read_bytes(), wav)
        with wave.open(str(wav)) as stream:
            samples = array.array("h", stream.readframes(stream.getnframes()))
        active = [index for index, value in enumerate(samples) if abs(value) > 150]
        return samples[max(0, active[0] - 80):active[-1] + 81].tobytes()


def scenes(folder):
    for voice in ("Samantha", "Daniel", "Fred"):
        lines = [(question, 0, "") for question in QUESTIONS] + PAUSES
        for index, (first, gap_ms, last) in enumerate(lines):
            path = folder / f"scene-{voice}-{index:02}.wav"
            samples = spoken(voice, first)
            if last:
                samples += bytes(32 * gap_ms) + spoken(voice, last)
            with wave.open(str(path), "wb") as stream:
                stream.setparams((1, 2, 16000, 0, "NONE", ""))
                stream.writeframes(samples)
            yield dict(id=path.stem, wav=str(path), finished=True,
                       group="hesitation" if last else "direct")


def human(folder, shard, step):
    # Select IDs first to avoid retaining decoded speech from the whole shard.
    source = parquet.ParquetFile(shard)
    rows = source.read(columns=["id", "language", "synthetic"]).to_pylist()
    eligible = sorted(row["id"] for row in rows
                      if not row["synthetic"] and row["language"] in ("eng", "spa"))
    selected = set(eligible[::step])
    for batch in source.iter_batches(batch_size=32, columns=["id", "endpoint_bool", "audio"]):
        for row in batch.to_pylist():
            if row["id"] in selected:
                path = folder / (row["id"] + ".wav")
                decode(row["audio"]["bytes"], path)
                yield dict(id=path.stem, wav=str(path), finished=row["endpoint_bool"], group="human")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("shard4", type=Path)
    parser.add_argument("shard5", type=Path)
    args = parser.parse_args()
    folder = args.output.resolve()
    folder.mkdir(parents=True, exist_ok=True)
    develop = list(human(folder, args.shard4, 4)) + list(scenes(folder))
    holdout = list(human(folder, args.shard5, 1))
    for name, clips in [("develop", develop), ("holdout", holdout)]:
        (folder / f"{name}.json").write_text(json.dumps(clips, indent=2) + "\n")
