"""Count provisional recognition offers on the frozen 214-clip offline corpus."""

import argparse
import hashlib
import json
from pathlib import Path

import numpy as np
import vosk

from capture_speech import capture
from report import pair

PAIRS = "b5bac19c9a5da387f823986c08d8a491856c70b38b833a47cc38c374b386975e"
PCM_VAD = "e167d11046753299f73e90d890e20c70f9f85fee8c5bc014ef898b0cab855fe5"
BOUNDARIES = "fb3da883ea8e48f7b3b7ea72e3aeb44734fdaede7710d6d1d12df39de233cadd"


def read_lines(path):
    return [json.loads(line) for line in path.read_bytes().splitlines()]


def checked_clips(index_file, duplex_file, pairs_file):
    if hashlib.sha256(pairs_file.read_bytes()).hexdigest() != PAIRS:
        raise ValueError("expected frozen duplex pairs")
    index = {r["id"]: r for r in json.loads(index_file.read_bytes())}
    pairs = {r["clip"]: r for r in read_lines(pairs_file)}
    clips = read_lines(duplex_file)
    if (
        len(clips) != 214
        or {r["clip"] for r in clips} != pairs.keys()
        or pairs.keys() != index.keys()
    ):
        raise ValueError("incomplete cohort")
    boundaries = [
        [
            r["clip"],
            [[t[k] for k in ("start_ms", "end_ms", "silence_ms")] for t in r["turns"]],
        ]
        for r in sorted(clips, key=lambda r: r["clip"])
    ]
    if (
        hashlib.sha256(
            json.dumps(boundaries, separators=(",", ":")).encode()
        ).hexdigest()
        != BOUNDARIES
    ):
        raise ValueError("turn layout mismatch")
    h = hashlib.sha256()
    for r in sorted(clips, key=lambda r: r["clip"]):
        clip = r["clip"]
        original = hashlib.sha256(Path(index[clip]["wav"]).read_bytes()).hexdigest()
        if (
            original != pairs[clip]["wav_sha256"]
            or original != index[clip]["pcm_file_sha256"]
        ):
            raise ValueError("source WAV digest mismatch")
        pcm = Path(r["pcm"])
        h.update((clip + "\n").encode())
        for path in (pcm, pcm.with_suffix(".vad")):
            h.update(hashlib.sha256(path.read_bytes()).digest())
    if h.hexdigest() != PCM_VAD:
        raise ValueError("room PCM or VAD mismatch")
    return clips, index, pairs


def analyze(clips, index, pairs, model):
    for r in clips:
        clip = r["clip"]
        source = index[clip]
        pinned = pairs[clip]
        if (source["group"], source["finished"]) != (
            pinned["group"],
            pinned["finished"],
        ):
            raise ValueError("cohort label mismatch")
        path = Path(r["pcm"])
        pcm = np.fromfile(path, dtype="<i2")
        vad = path.with_suffix(".vad").read_bytes()
        if len(pcm) != 160 * len(vad) or set(vad) - {0, 1}:
            raise ValueError("incompatible frame lengths")
        for i, (turn, old) in enumerate(zip(r["turns"], pinned["turns"], strict=True)):
            start, end = (turn[k] + 600 for k in ("start_ms", "end_ms"))
            if turn["end_ms"] != old["end_ms"] or not 0 <= start < end <= len(vad) * 10:
                raise ValueError("turn boundary mismatch")
            if (
                max(j * 10 for j in range(start // 10, end // 10 + 1) if vad[j])
                != end - turn["silence_ms"]
            ):
                raise ValueError("last voiced frame mismatch")
            # The capture helper takes the same padded sample coordinates. Only counts leave this function.
            trial = capture(
                {
                    "start_ms": start,
                    "end_ms": end,
                    "play": 0,
                    "voice": "",
                    "script": "",
                },
                pcm,
                vad,
                model,
            )
            events = trial["events"]
            offers = sum(e[1] == "offer" for e in events)
            held = events[-1] if events and events[-1][1] == "offer" else None
            exact = bool(held and held[2] and held[2] == trial["final"])
            withdrawn = sum(e[1] == "withdraw" for e in events)
            if offers > 2 or offers - withdrawn != int(held is not None):
                raise ValueError("inconsistent offer accounting")
            yield {
                "group": source["group"],
                "finished": source["finished"],
                "last": i + 1 == len(r["turns"]),
                "offers": offers,
                "withdrawn": withdrawn,
                "held": held is not None,
                "exact": exact,
                "end_snapshot_exact": bool(trial["end_interim"])
                and trial["end_interim"] == trial["final"],
                "lead": round(end - held[0]) if exact else None,
            }


def summarize(records):
    human = [r for r in records if r["group"] == "human"]
    finished = [r for r in human if r["finished"]]
    for name, group in (
        ("finished_last", [r for r in finished if r["last"]]),
        ("human_last", [r for r in human if r["last"]]),
        ("finished_turns", finished),
        ("human_turns", human),
        ("calls", [r for r in records if r["group"] == "calls"]),
        (
            "qualifiers",
            [r for r in records if r["group"] in ("challenge", "late_qualifiers")],
        ),
        ("all", records),
    ):
        leads = [r["lead"] for r in group if r["exact"]]
        yield {
            "cohort": name,
            "n": len(group),
            "turns_with_offer": sum(r["offers"] > 0 for r in group),
            **{
                k: sum(r[k] for r in group)
                for k in ("offers", "withdrawn", "held", "exact", "end_snapshot_exact")
            },
            "exact_lead_p50_p90_ms": pair(leads) if leads else [],
        }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for k in ("index", "duplex", "pairs", "model"):
        parser.add_argument(k, type=Path)
    args = parser.parse_args()
    clips, index, pairs = checked_clips(args.index, args.duplex, args.pairs)
    vosk.SetLogLevel(-1)
    records = list(analyze(clips, index, pairs, vosk.Model(str(args.model))))
    if len(records) != 272 or sum(r["last"] for r in records) != 214:
        raise ValueError("incomplete turn replay")
    for summary in summarize(records):
        print(json.dumps(summary))
