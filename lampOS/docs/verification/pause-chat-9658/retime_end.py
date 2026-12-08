"""Replay earlier End on frozen PCM. Print aggregate local recognition outcomes."""

import argparse
import json
from collections import defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
import vosk
from capture_speech import capture
from corpus_previews import checked_clips
from report import pair


def boundaries(vad, start, end, quiet_ms):
    """First eligible quiet run, and the same wait after the retrospective last voice."""
    quiet = voiced = 0
    first = end
    last_voice = None
    for offset in range(start, end, 10):
        if vad[offset // 10]:
            last_voice = offset + 10
            quiet = 0
            voiced += 10
        else:
            quiet += 10
            if voiced >= 300 and quiet == quiet_ms and first == end:
                first = offset + 10
    if last_voice is None:
        raise ValueError("missing voiced frame")
    return first, min(end, last_voice + quiet_ms), last_voice


def init_worker(model_path):
    global model
    vosk.SetLogLevel(-1)
    model = vosk.Model(str(model_path))


def run_clip(item):
    clip, group, finished = item
    path = Path(clip["pcm"])
    pcm = np.fromfile(path, dtype="<i2")
    vad = path.with_suffix(".vad").read_bytes()
    if len(pcm) != len(vad) * 160 or set(vad) - {0, 1}:
        raise ValueError("incompatible PCM or VAD")
    records = []

    def recognize(start, stop):
        row = {"start_ms": start, "end_ms": stop, "play": 0, "voice": "", "script": ""}
        trial = capture(row, pcm, vad, model)
        return trial["final"], trial["end_interim"]

    for i, turn in enumerate(clip["turns"]):
        start, end = (turn[k] + 600 for k in ("start_ms", "end_ms"))
        if not 0 <= start < end <= len(vad) * 10 or start % 10 or end % 10:
            raise ValueError("invalid turn")

        stock, original_preview = recognize(start, end)
        cache = {end: (stock, original_preview)}
        policies = [("stock_repeat", end)]
        for wait in (300, 600):
            first, tail, last_voice = boundaries(vad, start, end, wait)
            if last_voice - 10 != end - turn["silence_ms"]:
                raise ValueError("stock last voice mismatch")
            policies += [(f"first_{wait}", first), (f"tail_{wait}", tail)]
        for label, stop in policies:
            if label == "stock_repeat":
                words, preview = recognize(start, end)
            else:
                if stop not in cache:
                    cache[stop] = recognize(start, stop)
                words, preview = cache[stop]
            records.append(
                {
                    "group": group,
                    "finished": finished,
                    "last": i + 1 == len(clip["turns"]),
                    "policy": label,
                    "earlier_ms": end - stop,
                    "cuts_voiced": stop < last_voice,
                    "stock_empty": not stock,
                    "same": words == stock,
                    "preview_matches_stock": bool(stock)
                    and preview == stock
                    and words == stock,
                    "stock_preview": bool(stock) and original_preview == stock,
                }
            )
    return records


def main(args):
    clips, index, pairs = checked_clips(args.index, args.duplex, args.pairs)
    items = []
    for r in clips:
        source = index[r["clip"]]
        group, finished = (source[k] for k in ("group", "finished"))
        if (group, finished) != tuple(
            pairs[r["clip"]][k] for k in ("group", "finished")
        ):
            raise ValueError("cohort mismatch")
        items.append((r, group, finished))
    groups = defaultdict(list)
    with ProcessPoolExecutor(
        args.jobs, initializer=init_worker, initargs=(args.model,)
    ) as workers:
        for records in workers.map(run_clip, items):
            for r in records:
                names = ["all_turns"]
                if r["group"] == "human":
                    names += ["human_turns"]
                    if r["last"]:
                        names += ["human_last"]
                        if r["finished"]:
                            names += ["finished_last"]
                elif r["group"] in ("challenge", "late_qualifiers"):
                    names += ["qualifier_turns"]
                elif r["group"] == "calls":
                    names += ["call_turns"]
                for name in names:
                    groups[name, r["policy"]].append(r)
    expected = {
        "all_turns": 272,
        "human_turns": 194,
        "human_last": 146,
        "finished_last": 70,
        "qualifier_turns": 46,
        "call_turns": 32,
    }
    for (name, policy), rows in sorted(groups.items()):
        if len(rows) != expected[name]:
            raise ValueError("cohort coverage mismatch")
        same = [r for r in rows if r["same"]]
        print(
            json.dumps(
                {
                    "cohort": name,
                    "policy": policy,
                    "n": len(rows),
                    "stock_empty": sum(r["stock_empty"] for r in rows),
                    "earlier": sum(r["earlier_ms"] > 0 for r in rows),
                    "end_advance_ms_p50_p90": pair([r["earlier_ms"] for r in rows]),
                    "cuts_later_voiced": sum(r["cuts_voiced"] for r in rows),
                    "changed_final": len(rows) - len(same),
                    "changed_with_later_voiced": sum(
                        not r["same"] and r["cuts_voiced"] for r in rows
                    ),
                    "matching_end_preview": sum(
                        r["preview_matches_stock"] for r in rows
                    ),
                    "stock_matching_preview": sum(r["stock_preview"] for r in rows),
                }
            )
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("index", "duplex", "pairs", "model"):
        parser.add_argument(key, type=Path)
    parser.add_argument("--jobs", type=int, default=1)
    main(parser.parse_args())
