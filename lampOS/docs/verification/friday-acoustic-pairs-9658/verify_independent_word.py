"""Exercise the retained reader on the frozen synthetic room, including its ordinary CLI."""

import argparse
import base64
import hashlib
import json
from pathlib import Path
import subprocess
import sys
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import numpy as np
from independent_word import Reader, words
from test_retained_word import RetainedWord

ROOM_SHA = "476552d015f9fe1e5ca217a7e4c78deff2548b5f3fbd7ac0444fb29d9f5250bb"


def altered(pcm, onset, mode, gap, n):
    x = pcm.copy()
    if mode == "muted":
        x.fill(0)
    if mode == "delayed_answer":
        x[onset + 6400 :] = pcm[onset:-6400]
        x[onset : onset + 6400] = 0
    if mode in ("tone", "noise", "buzz"):
        phase = np.arange(800) * 2 * np.pi / 16000
        if mode == "tone":
            burst = 4000 * np.sin(600 * phase)
        else:
            env = np.minimum(1, np.minimum(np.arange(800), np.arange(799, -1, -1)) / 64)
            wave = (
                np.random.default_rng(9658 + n).standard_normal(800)
                if mode == "noise"
                else np.sin(390 * phase)
                + 0.45 * np.sin(780 * phase)
                + 0.25 * np.sin(1170 * phase)
            )
            burst = 2500 * env * wave
        start = onset - 16 * gap
        x[start : start + 800] = np.rint(burst).clip(-32768, 32767).astype("<i2")
    return x


def cli(model, pcm, packet, word):
    case = RetainedWord("test_native_clock_and_denominator")
    case.setUp()
    try:
        path = case.mic
        lines = path.read_text().splitlines()
        for i, (h, info) in enumerate(case.frames, 1):
            end = packet + round((h["at_us"] - case.epoch) * 0.016)
            payload = (
                json.dumps(info).encode()
                + b"\n"
                + pcm[end - 320 : end].astype("<i2").tobytes()
            )
            lines[i] = json.dumps(
                dict(header=h, payload_b64=base64.b64encode(payload).decode())
            )
        path.write_text("\n".join(lines) + "\n")
        for segment, count in [("s0", 80), ("c", 400)]:
            if segment == "c":
                from event_questions import REFERENCE_SHA, pinned_table

                table = pinned_table(
                    Path(__file__).with_name("c-last-word-ms-400.tsv"), REFERENCE_SHA
                )
                from test_event_playout import WALL

                extension = []
                for n, r in enumerate(table[80:], 81):
                    mac = WALL * 1000000 + (n - 1) * 32000000000 - 180000000
                    extension.append(
                        f"{n}\t{r['id']}\t{mac}\t{mac + 16000000000}\t180000000\twhole\n"
                    )
                (case.kit / "plays-c.tsv").write_text(
                    case.ledger.read_text() + "".join(extension)
                )
                (case.kit / "c").symlink_to(case.kit / "s0", target_is_directory=True)
            p = subprocess.run(
                [
                    sys.executable,
                    "-I",
                    str(Path(__file__).with_name("retained_word.py")),
                    str(case.kit),
                    segment,
                    str(model),
                ],
                check=True,
                capture_output=True,
            )
            result = json.loads(p.stdout)
            r = result["rows"][1]
            if (
                p.stderr
                or len(result["rows"]) != count
                or result["aligned"] != 1
                or abs(r["mic_word_us"] - case.epoch - (word - packet) * 62.5) > 40_000
            ):
                raise ValueError("synthetic native CLI failed")
    finally:
        case.doCleanups()


def run(archive, model):
    if hashlib.sha256(archive.read_bytes()).hexdigest() != ROOM_SHA:
        raise ValueError("wrong frozen fixture")
    reader = Reader(model)
    with ZipFile(archive) as z:
        said = {}
        for line in z.read("kit/s0/bus/voice_said.jsonl").splitlines():
            r = json.loads(line)
            if "payload_b64" in r:
                payload = json.loads(base64.b64decode(r["payload_b64"]))
                said[payload["request"]] = words(payload["text"])
        headers = json.loads(z.read("native-headers.json"))
        frames = np.frombuffer(z.read("native-samples.s16le"), "<i2").reshape(-1, 320)
        for row in json.loads(z.read("joined.json"))["replies"]:
            n = row["play"]
            idx = [i for i, (h, _) in enumerate(headers) if h["at_us"] // 32000000 == n]
            origin = headers[idx[0]][0]["at_us"] - 20000
            word = round((row["marks_us"]["heard"] - origin) * 0.016)
            packet = round((row["marks_us"]["answer_packet"] - origin) * 0.016)
            pcm = frames[idx].flatten()
            if n == 1:
                cli(model, pcm, packet, word)
            variants = [
                ("intact", 0),
                ("muted", 0),
                ("wrong_words", 0),
                ("delayed_answer", 0),
            ]
            variants.extend(
                (k, t) for k in ("tone", "noise", "buzz") for t in (55, 85, 115, 145)
            )
            for kind, gap in variants:
                track = altered(pcm, word, kind, gap, n)
                why, mark = reader.locate(
                    track, packet, ["helicopter"] if kind == "wrong_words" else said[n]
                )
                truth = word + (6400 if kind == "delayed_answer" else 0)
                print(
                    json.dumps(
                        dict(
                            play=n,
                            kind=kind,
                            gap=gap,
                            why=why,
                            error_ms=None
                            if mark is None
                            else round((mark - truth) / 16, 3),
                        )
                    ),
                    flush=True,
                )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("fixture", type=Path)
    parser.add_argument("vosk_model", type=Path)
    a = parser.parse_args()
    run(a.fixture, a.vosk_model)
