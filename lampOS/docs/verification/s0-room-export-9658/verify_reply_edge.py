"""Stress the original room-word scorer with a synthetic sound just before the answer."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
from zipfile import ZipFile

import numpy as np

HERE = Path(__file__).resolve().parent
SCORER = {
    "score.py": "96838866cf348f09f0049c5e79b2db42adda4cffc9b039a0cc72e19417a4dad0",
    "acoustic.py": "cd00f3c4111aed891ceb9e31bdc6d7511d82327b5c707c58ffe81ecbb42ac1f8",
    "kr3_room.py": "69b98e73e983ba844e709a0145a38c18ae5d0da7c266d157083d4dd28d68b015",
    "kr3_decode.py": "e7c43b297e26d86d8a22a7100466c04c8eedf6bd2436ca4f5c96f5f656823464",
}
ROOM_SHA = "476552d015f9fe1e5ca217a7e4c78deff2548b5f3fbd7ac0444fb29d9f5250bb"


def check(path, digest):
    if hashlib.sha256(path.read_bytes()).hexdigest() != digest:
        raise ValueError(f"unexpected {path.name}")


def challenge(pcm, word_sample, offset_ms, duration_ms):
    track = pcm.copy()
    if duration_ms:
        start = word_sample - offset_ms * 16
        samples = duration_ms * 16
        # A repeatable narrow-band sound. Its leading sample is not answer speech.
        tone = np.rint(4000 * np.sin(np.arange(samples) * 2 * np.pi * 600 / 16000))
        track[start:start+samples] = tone.astype(np.int16)
    return track


def run(scorer):
    for name, digest in SCORER.items():
        check(scorer / name, digest)
    archive = HERE / "fixtures/synthetic-room.zip"
    check(archive, ROOM_SHA)
    sys.path.insert(0, str(scorer.resolve()))
    import score

    variants = [(0, 0), (75, 50), (100, 50), (125, 50), (150, 50), (200, 50)]
    results = {variant: [] for variant in variants}
    with TemporaryDirectory() as temp, ZipFile(archive) as z, score.local_reader() as recognize:
        if recognize is None:
            raise ValueError("set ANSWER_MODEL and ANSWER_VENV for the offline decoder")
        for name in z.namelist():
            if name.startswith("kit/"):
                z.extract(name, temp)
        kit = Path(temp) / "kit"
        plays = score.ledger(kit, "s0")[0]
        groups = score.bus_by_play(kit / "s0", plays)
        frames = np.frombuffer(z.read("native-samples.s16le"), "<i2").reshape(-1, 320)
        headers = json.loads(z.read("native-headers.json"))
        ledger = json.loads(z.read("joined.json"))["replies"]
        if len(frames) != len(headers) or len(ledger) != 10:
            raise ValueError("incomplete frozen fixture")
        for play, group, row in zip(plays, groups, ledger, strict=True):
            n = row["play"]
            indices = [i for i, (h, _) in enumerate(headers) if h["at_us"] // 32_000_000 == n]
            origin = headers[indices[0]][0]["at_us"] - 20_000
            if any(headers[i][0]["at_us"] != origin + (j + 1) * 20_000 for j, i in enumerate(indices)):
                raise ValueError("fixture sample clock is discontinuous")
            pcm = frames[indices].flatten()
            reason, anchor = score.attribution(group)
            if reason or play["n"] != n or row["marks_us"]["answer_packet"] != anchor[0]:
                raise ValueError("unattributed play")
            expected = round((row["marks_us"]["heard"] - origin) * 16 / 1000)
            center = round((anchor[0] - origin) * 16 / 1000)
            for offset, duration in variants:
                track = challenge(pcm, expected, offset, duration)
                result = score.score_audio(
                    track, origin, kit / "clips" / (play["id"] + ".wav"), anchor[0], recognize,
                    lambda heard: score.answer_prefix(heard, anchor[1], play["script"]),
                )
                error = None
                if result["reason"] == "measured":
                    error = round(result["playout_to_word_ms"] - (expected - center) / 16, 2)
                results[offset, duration].append((result["reason"], error))
    for (offset, duration), rows in results.items():
        errors = [error for _, error in rows if error is not None]
        yield {"offset_before_word_ms": offset, "sound_duration_ms": duration, "plays": len(rows),
               "reasons": dict(Counter(reason for reason, _ in rows)),
               "min_error_ms": min(errors, default=None), "max_error_ms": max(errors, default=None)}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scorer", type=Path)
    for row in run(parser.parse_args().scorer):
        print(json.dumps(row))
