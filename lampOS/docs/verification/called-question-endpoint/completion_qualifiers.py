"""Append a qualifier to A6, the one opening advanced by the veto candidate."""
import argparse
import array
import json
from pathlib import Path
import wave

from fixtures import render


def generate(folder, baseline):
    with baseline.open() as stream:
        rows = [r for line in stream if (r := json.loads(line))["dials"] == "after"
                and r["clip"] == "A6"]
    if len(rows) != 1 or len(rows[0]["turns"]) != 1:
        raise ValueError("expected one control turn for A6")
    turn = rows[0]["turns"][0]
    speech_end = turn["end_ms"] - turn["silence_ms"]
    ask = next(r for r in json.loads((folder / "manifest.json").read_text()) if r["id"] == "A6")
    with wave.open(ask["wav"]) as stream:
        original = stream.readframes(stream.getnframes())
    suffix = array.array("h", render("Rishi", "in French?"))
    first = next(i for i, value in enumerate(suffix) if abs(value) > 150)
    suffix = suffix[max(0, first - 80):].tobytes()
    for gap in (650, 850, 1000, 1150, 1250, 1490):
        at = (speech_end + gap) * 32
        path = folder / f"A6-transfer-{gap}.wav"
        with wave.open(str(path), "wb") as stream:
            stream.setparams((1, 2, 16000, 0, "NONE", ""))
            stream.writeframes(original[:at].ljust(at, bytes(1)) + suffix)
        yield dict(id=path.stem, wav=str(path.resolve()), called_finals=ask["called_finals"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("baseline", type=Path)
    args = parser.parse_args()
    (args.folder / "completion-qualifiers.json").write_text(
        json.dumps(list(generate(args.folder, args.baseline))) + "\n")
