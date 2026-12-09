"""Measure the effect of filling a single known 20 ms hole in synthetic room PCM."""

import hashlib
import json
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from verify_input_component import unpack, write_track

PINS = {
    "score.py": "96838866cf348f09f0049c5e79b2db42adda4cffc9b039a0cc72e19417a4dad0",
    "acoustic.py": "cd00f3c4111aed891ceb9e31bdc6d7511d82327b5c707c58ffe81ecbb42ac1f8",
    "kr3_room.py": "69b98e73e983ba844e709a0145a38c18ae5d0da7c266d157083d4dd28d68b015",
    "kr3_decode.py": "e7c43b297e26d86d8a22a7100466c04c8eedf6bd2436ca4f5c96f5f656823464",
}


def trials(score, kit, play, group, origin, pcm, recognize, frozen):
    refusal, anchor = score.attribution(group)
    if refusal:
        raise ValueError("expected intact attributed fixture")
    stamp, texts, _, _ = anchor
    ref = kit / "clips" / (play["id"] + ".wav")

    def assess(samples):
        return score.score_audio(
            samples,
            origin,
            ref,
            stamp,
            recognize,
            lambda tokens: score.answer_prefix(tokens, texts, play["script"]),
            direct=lambda tokens: score.direct_answer(play["script"], " ".join(tokens)),
        )

    intact = assess(pcm)
    assert intact["reason"] == "measured"
    onset = stamp + round(intact["playout_to_word_ms"] * 1000)
    last = onset - round(intact["latency_ms"] * 1000)
    if (last, onset) != (frozen["last_input"], frozen["heard"]):
        raise ValueError("intact boundaries differ from frozen fixture marks")
    positions = {
        "early_question": last - 650_000,
        "late_question": last - 300_000,
        "at_question_end": last,
        "between_edges": (last + onset) // 2,
        "before_answer": onset - 20_000,
        "at_answer": onset,
        "after_answer": onset + 20_000,
    }
    for site, at in positions.items():
        block = (at - origin) // 20_000
        start = block * 320
        assert 0 <= start <= len(pcm) - 320
        muted = pcm.copy()
        muted[start : start + 320] = 0
        new = assess(muted)
        row = {
            "play": play["n"],
            "site": site,
            "reason": new["reason"],
            "intact_latency_us": onset - last,
        }
        if new["reason"] == "measured":
            input_shift = round(
                1000
                * (
                    (new["playout_to_word_ms"] - new["latency_ms"])
                    - (intact["playout_to_word_ms"] - intact["latency_ms"])
                )
            )
            row.update(
                input_change_us=input_shift,
                answer_change_us=round(
                    1000 * (new["playout_to_word_ms"] - intact["playout_to_word_ms"])
                ),
                latency_change_us=round(
                    1000 * (new["latency_ms"] - intact["latency_ms"])
                ),
                same_direct=new["direct"] == intact["direct"],
            )
        yield row


def experiment(scorer, run_trials=trials):
    for name, digest in PINS.items():
        if hashlib.sha256((scorer / name).read_bytes()).hexdigest() != digest:
            raise ValueError(f"unexpected scorer component {name}")
    sys.path.insert(0, str(scorer))
    import score

    with tempfile.TemporaryDirectory() as temp, score.local_reader() as recognize:
        if recognize is None:
            raise ValueError("the two independent word reads need the offline decoder")
        root = Path(temp)
        ledger, blocks = unpack(root)
        frozen = {r["play"]: r["marks_us"] for r in ledger["replies"]}
        if len(ledger["replies"]) != 10 or set(frozen) != set(range(1, 11)):
            raise ValueError("expected all ten frozen acoustic controls")
        kit = root / "kit"
        write_track(kit, blocks, False, padded=True)
        plays, _ = score.ledger(kit, "s0")
        groups = score.bus_by_play(kit / "s0", plays)
        windows = [(p["start"] - 650_000, p["end"] + 16_000_000) for p in plays]
        audio = score.audio_windows(
            kit / "s0/audio1/mic1_audio.jsonl", windows, wall=True
        )
        rows = []
        for play, group, (reason, origin, pcm) in zip(
            plays, groups, audio, strict=True
        ):
            if reason:
                raise ValueError(f"unexpected fixture audio loss on play {play['n']}")
            rows.extend(
                run_trials(
                    score, kit, play, group, origin, pcm, recognize, frozen[play["n"]]
                )
            )
        return rows


if __name__ == "__main__":
    print(json.dumps(experiment(Path(sys.argv[1]).resolve()), indent=2))
