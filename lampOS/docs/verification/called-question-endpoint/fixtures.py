"""Render synthetic A/B/C scenes and model separately timed spontaneous Nova finals."""
import argparse
import array
import json
from pathlib import Path
import subprocess
import tempfile
import wave


def render(voice, text):
    with tempfile.TemporaryDirectory() as d:
        aiff = Path(d) / "phrase.aiff"
        subprocess.run(["say", "-v", voice, "-o", str(aiff), text], check=True)
        return subprocess.check_output(["ffmpeg", "-loglevel", "error", "-i", str(aiff),
                                        "-ac", "1", "-ar", "16000", "-f", "s16le", "-"])


def scenes(folder, delivery):
    for row in json.loads(Path(__file__).with_name("scenes.json").read_text()):
        path = (folder / (row["id"] + ".wav")).resolve()
        audio = bytearray()
        finals = []
        for index, text in enumerate(row["parts"]):
            if index:
                audio.extend(bytes(row["pause_ms"] * 32))
            audio.extend(render(row["voice"], text))
            end = len(audio) // 320 * 10
            # Nova uses a 300 ms endpointing setting. These coverage and
            # transport times are assumptions, never observed provider data.
            if delivery:
                finals.append(dict(at_ms=end + delivery, through_ms=end + 300, words=text))
        with wave.open(str(path), "wb") as stream:
            stream.setparams((1, 2, 16000, 0, "NONE", ""))
            stream.writeframes(audio)
        yield dict(id=row["id"], wav=str(path), called_finals=finals)


def continuations(folder, baseline, stress=False):
    with baseline.open() as stream:
        rows = {r["clip"]: r["turns"][-1] for line in stream
                if (r := json.loads(line))["dials"] == "after"}
    cases = {"A0": ("Samantha", "Hey Lamp, what is two plus two?", "in base three?"),
             "A5": ("Kathy", "Hey Lamp, what is ten minus three?", "and then minus two?")}
    for key, (voice, question, continuation) in cases.items():
        with wave.open(str(folder / (key + ".wav"))) as stream:
            original = stream.readframes(stream.getnframes())
        speech_end = rows[key]["end_ms"] - rows[key]["silence_ms"]
        suffix = render(voice, continuation)
        if stress:
            # Keep 5 ms before the first sample above 150 counts, so the
            # programmed gap is close to audible onset across both voices.
            samples = array.array("h", suffix)
            first = next(i for i, value in enumerate(samples) if abs(value) > 150)
            suffix = samples[max(0, first - 80):].tobytes()
        for gap in ((1390, 1430, 1460, 1480, 1490, 1510) if stress else (1330,)):
            join = (speech_end + gap) * 32
            data = original[:join].ljust(join, bytes(1)) + suffix
            name = f"{key}-{gap}" if stress else key + "-continued"
            path = (folder / (name + ".wav")).resolve()
            with wave.open(str(path), "wb") as stream:
                stream.setparams((1, 2, 16000, 0, "NONE", ""))
                stream.writeframes(data)
            yield dict(id=name, wav=str(path),
                       called_finals=[dict(at_ms=speech_end+600, through_ms=speech_end+300, words=question)])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--delivery-ms", type=int, default=500)
    parser.add_argument("--continue-baseline", type=Path,
                        help="Build the two long-pause controls using an existing off-arm JSONL and WAVs")
    parser.add_argument("--stress-qualifiers", action="store_true",
                        help="Place the two qualifiers on either side of the ordinary endpoint")
    args = parser.parse_args()
    if args.stress_qualifiers and not args.continue_baseline:
        parser.error("--stress-qualifiers needs --continue-baseline")
    if args.delivery_ms and (args.delivery_ms <= 300 or args.delivery_ms % 10):
        parser.error("delivery must be zero or a 10 ms block after coverage at 300 ms")
    args.output.mkdir(parents=True, exist_ok=True)
    if args.continue_baseline:
        name = "stress.json" if args.stress_qualifiers else "continuations.json"
        (args.output / name).write_text(json.dumps(list(
            continuations(args.output, args.continue_baseline, args.stress_qualifiers))))
    else:
        (args.output / "manifest.json").write_text(json.dumps(list(scenes(args.output, args.delivery_ms))))
