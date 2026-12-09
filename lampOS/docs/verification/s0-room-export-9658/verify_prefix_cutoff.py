"""Probe one-sided recognition on truncated microphone windows in the frozen synthetic fixture."""

import argparse
import json
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile

import numpy as np
import vosk

repo = Path(__file__).resolve().parent
sys.path.insert(0, str(repo))
from verify_reply_edge import ROOM_SHA, SCORER, check
from verify_word_corroboration import edited

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("scorer", type=Path)
parser.add_argument("model", type=Path)
args = parser.parse_args()
scorer = args.scorer.resolve()
for name, digest in SCORER.items():
    check(scorer / name, digest)
sys.path.insert(0, str(scorer))
import score


def prefix(pcm, model, count):
    dec = vosk.KaldiRecognizer(model, 16000)
    dec.SetWords(True)
    result = []
    if dec.AcceptWaveform(pcm.tobytes()):
        result.extend(json.loads(dec.Result()).get("result", []))
    result.extend(json.loads(dec.FinalResult()).get("result", []))
    if len(result) < count or any(w["conf"] < 0.85 for w in result[:count]):
        return []
    return score.spoken_tokens(score.words(" ".join(w["word"] for w in result[:count])))


archive = repo / "fixtures/synthetic-room.zip"
check(archive, ROOM_SHA)
vosk.SetLogLevel(-1)
model = vosk.Model(str(args.model))
with TemporaryDirectory() as td, ZipFile(archive) as z:
    for name in z.namelist():
        if name.startswith("kit/"):
            z.extract(name, td)
    kit = Path(td) / "kit"
    plays = score.ledger(kit, "s0")[0]
    groups = score.bus_by_play(kit / "s0", plays)
    headers = json.loads(z.read("native-headers.json"))
    frames = np.frombuffer(z.read("native-samples.s16le"), "<i2").reshape(-1, 320)
    for play, group, row in zip(
        plays, groups, json.loads(z.read("joined.json"))["replies"], strict=True
    ):
        n = row["play"]
        indices = [
            i
            for i, (header, _) in enumerate(headers)
            if header["at_us"] // 32_000_000 == n
        ]
        origin = headers[indices[0]][0]["at_us"] - 20_000
        if any(
            headers[i][0]["at_us"] != origin + (j + 1) * 20_000
            for j, i in enumerate(indices)
        ):
            raise ValueError("discontinuous fixture microphone")
        reason, anchor = score.attribution(group)
        if (
            reason
            or play["n"] != n
            or anchor[0] != row["marks_us"]["answer_packet"]
            or len(anchor[1]) != 1
        ):
            raise ValueError("ambiguous fixture anchor")
        expected = score.spoken_tokens(score.words(anchor[1][0]))[:2]
        if not expected:
            raise ValueError("empty expected answer")
        center = round((anchor[0] - origin) * 0.016)
        onset = round((row["marks_us"]["heard"] - origin) * 0.016)
        pcm = frames[indices].flatten()
        for mode in (
            "intact",
            "tone",
            "noise",
            "buzz",
            "muted",
            "noise_without_answer",
            "late_answer",
            "wrong_words",
            "other_source_same_words",
        ):
            if mode in ("intact", "tone", "noise", "buzz", "muted"):
                track = edited(pcm, onset, mode, 55, n)
            elif mode == "noise_without_answer":
                track = edited(pcm, onset, "noise", 55, n)
                track[onset:] = 0
            elif mode == "late_answer":
                track = pcm.copy()
                track[onset + 6400 :] = pcm[onset:-6400]
                track[onset : onset + 6400] = 0
            elif mode == "other_source_same_words":
                # An unrelated source supplies the original phrase. Delay the
                # actual lamp phrase by 1.2 seconds and retain the same ledger.
                step = 19_200
                track = pcm.copy()
                track[onset + step :] = pcm[onset:-step]
            else:
                track = pcm.copy()
            first = None
            for cutoff in (100, 250, 400, 550, 700, 850, 1000):
                words = prefix(
                    track[center - 4800 : center + cutoff * 16], model, len(expected)
                )
                expected_words = (
                    expected
                    if mode != "wrong_words"
                    else ["strawberry", "helicopter"][: len(expected)]
                )
                if words == expected_words:
                    first = cutoff
                    break
            truth = (onset - center) / 16 + {
                "late_answer": 400,
                "other_source_same_words": 1200,
            }.get(mode, 0)
            print(
                json.dumps(
                    {
                        "n": n,
                        "mode": mode,
                        "bound_after_packet_ms": first,
                        "margin_ms": None if first is None else round(first - truth, 2),
                    }
                ),
                flush=True,
            )
