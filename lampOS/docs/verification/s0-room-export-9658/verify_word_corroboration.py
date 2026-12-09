"""Compare an unmodified room scorer timestamp with a second, offline first-word recognizer."""

import argparse
import json
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile

import numpy as np
import vosk
from verify_reply_edge import ROOM_SHA, SCORER, challenge, check


def first_word(pcm, model):
    decoder = vosk.KaldiRecognizer(model, 16_000)
    decoder.SetWords(True)
    words = []
    for at in range(0, len(pcm), 800):
        if decoder.AcceptWaveform(pcm[at : at + 800].tobytes()):
            words.extend(json.loads(decoder.Result()).get("result", []))
    words.extend(json.loads(decoder.FinalResult()).get("result", []))
    return words[0] if words else None


def edited(pcm, onset, kind, gap, play):
    if kind == "intact":
        return pcm
    if kind == "muted":
        return np.zeros_like(pcm)
    if kind == "tone":
        return challenge(pcm, onset, gap, 50)
    start = onset - 16 * gap
    track = pcm.copy()
    rng = np.random.default_rng(9658 + play)
    # Same burst at each time. Its position is the only within-play change.
    noise = rng.standard_normal(800)
    if kind == "buzz":
        phase = np.arange(800) * 2 * np.pi / 16_000
        noise = (
            np.sin(390 * phase)
            + 0.45 * np.sin(780 * phase)
            + 0.25 * np.sin(1170 * phase)
        )
    envelope = np.minimum(1, np.minimum(np.arange(800), np.arange(799, -1, -1)) / 64)
    track[start : start + 800] = (
        np.rint(noise * envelope * 2500).clip(-32768, 32767).astype("<i2")
    )
    return track


def run(scorer, archive, model_path):
    for name, digest in SCORER.items():
        check(scorer / name, digest)
    check(archive, ROOM_SHA)
    sys.path.insert(0, str(scorer.resolve()))
    import score

    vosk.SetLogLevel(-1)
    model = vosk.Model(str(model_path))
    variants = [("intact", 0), ("muted", 0), ("tone", 55), ("tone", 100)]
    variants.extend(
        (kind, ms) for kind in ("noise", "buzz") for ms in (55, 85, 115, 145)
    )
    with (
        TemporaryDirectory() as temp,
        ZipFile(archive) as z,
        score.local_reader() as recognize,
    ):
        if recognize is None:
            raise ValueError("set both offline Whisper paths")
        for name in z.namelist():
            if name.startswith("kit/"):
                z.extract(name, temp)
        kit = Path(temp) / "kit"
        plays = score.ledger(kit, "s0")[0]
        groups = score.bus_by_play(kit / "s0", plays)
        frames = np.frombuffer(z.read("native-samples.s16le"), "<i2").reshape(-1, 320)
        headers = json.loads(z.read("native-headers.json"))
        ledger = json.loads(z.read("joined.json"))["replies"]
        for play, group, row in zip(plays, groups, ledger, strict=True):
            n = row["play"]
            idx = [
                i for i, (h, _) in enumerate(headers) if h["at_us"] // 32_000_000 == n
            ]
            origin = headers[idx[0]][0]["at_us"] - 20_000
            if any(
                headers[i][0]["at_us"] != origin + 20_000 * (j + 1)
                for j, i in enumerate(idx)
            ):
                raise ValueError("discontinuous microphone")
            reason, anchor = score.attribution(group)
            if (
                reason
                or n != play["n"]
                or row["marks_us"]["answer_packet"] != anchor[0]
                or len(anchor[1]) != 1
            ):
                raise ValueError("ambiguous anchor")
            expected = score.spoken_tokens(score.words(anchor[1][0]))[0]
            center = round((anchor[0] - origin) * 0.016)
            onset = round((row["marks_us"]["heard"] - origin) * 0.016)
            pcm = frames[idx].flatten()
            for kind, gap in variants:
                track = edited(pcm, onset, kind, gap, n)
                if kind != "muted" and not np.array_equal(track[onset:], pcm[onset:]):
                    raise ValueError("challenge touched original speech")
                result = score.score_audio(
                    track,
                    origin,
                    kit / "clips" / (play["id"] + ".wav"),
                    anchor[0],
                    recognize,
                    lambda words, texts=anchor[1], script=play["script"]: (
                        score.answer_prefix(words, texts, script)
                    ),
                )
                candidate = (
                    None
                    if result["reason"] != "measured"
                    else center + 16 * result["playout_to_word_ms"]
                )
                contexts = []
                for lead in (300, 500):
                    start = center - lead * 16
                    item = first_word(track[start : center + 24000], model)
                    if item:
                        words = score.spoken_tokens(score.words(item["word"]))
                        stamped = start + 16_000 * item["start"]
                        contexts.append(
                            [
                                bool(words and words[0] == expected),
                                item["conf"],
                                round((stamped - onset) / 16, 2),
                            ]
                        )
                    else:
                        contexts.append(None)
                error = (
                    None if candidate is None else round((candidate - onset) / 16, 2)
                )
                agree = all(c and c[0] and c[1] >= 0.8 for c in contexts)
                accepted = (
                    error is not None
                    and agree
                    and all(abs(c[2] - error) <= 45 for c in contexts)
                    and abs(contexts[0][2] - contexts[1][2]) <= 40
                )
                print(
                    json.dumps(
                        {
                            "play": n,
                            "kind": kind,
                            "gap": gap,
                            "reason": result["reason"],
                            "error_ms": error,
                            "accepted": bool(accepted),
                            "contexts": contexts,
                        }
                    ),
                    flush=True,
                )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scorer", type=Path)
    parser.add_argument("model", type=Path)
    args = parser.parse_args()
    run(
        args.scorer,
        Path(__file__).resolve().parent / "fixtures/synthetic-room.zip",
        args.model,
    )
