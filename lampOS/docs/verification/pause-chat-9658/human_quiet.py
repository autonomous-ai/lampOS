"""Count quiet offers and exact final transcripts on frozen human and qualifier audio."""

import argparse
import json
import sys
from collections import defaultdict
from pathlib import Path

import numpy as np
import vosk

from quiet_preview import observe, offers
from report import pair


def summarize(args):
    sys.path.append(str(args.verifier.resolve()))
    from corpus_previews import checked_clips

    clips, index, _ = checked_clips(args.index, args.duplex, args.pairs)
    vosk.SetLogLevel(-1)
    model = vosk.Model(str(args.model))
    groups = defaultdict(list)
    for clip in clips:
        meta = index[clip["clip"]]
        pcm_path = Path(clip["pcm"])
        pcm = np.fromfile(pcm_path, dtype="<i2")
        vad = pcm_path.with_suffix(".vad").read_bytes()
        if len(pcm) != len(vad) * 160 or set(vad) - {0, 1}:
            raise ValueError("invalid aligned source")
        for number, turn in enumerate(clip["turns"], start=1):
            start, end = turn["start_ms"] + 600, turn["end_ms"] + 600
            timeline, final, _ = observe(pcm, vad, start, end, model)
            events = offers(timeline)
            held = events[-1] if events and events[-1][1] == "offer" else None
            exact = bool(held and held[2] == final)
            issued = sum(kind == "offer" for _, kind, _ in events)
            pulled = sum(kind == "withdraw" for _, kind, _ in events)
            if issued > 2 or issued - pulled != int(bool(held)):
                raise ValueError("offer accounting differs")
            stat = (
                issued,
                pulled,
                bool(held),
                exact,
                round(end - held[0]) if exact else 0,
            )
            groups["all"].append(stat)
            if meta["group"] == "human" and number == len(clip["turns"]):
                groups["human_last"].append(stat)
                if meta["finished"]:
                    groups["finished_last"].append(stat)
            if meta["group"] in ("challenge", "late_qualifiers"):
                groups["qualifiers"].append(stat)
    for cohort, n in (
        ("finished_last", 70),
        ("human_last", 146),
        ("qualifiers", 46),
        ("all", 272),
    ):
        group = groups[cohort]
        if len(group) != n:
            raise ValueError(f"wrong denominator for {cohort}: {len(group)}")
        yield dict(
            cohort=cohort,
            n=n,
            offers=sum(r[0] for r in group),
            withdrawn=sum(r[1] for r in group),
            held=sum(r[2] for r in group),
            exact=sum(r[3] for r in group),
            lead_all_ms=pair([r[4] for r in group]),
            lead_exact_ms=pair([r[4] for r in group if r[3]])
            if any(r[3] for r in group)
            else [],
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("verifier", "index", "duplex", "pairs", "model"):
        parser.add_argument(name, type=Path)
    for result in summarize(parser.parse_args()):
        print(json.dumps(result, separators=(",", ":")))
