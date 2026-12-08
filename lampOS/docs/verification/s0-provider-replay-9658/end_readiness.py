"""Overlay observed host transcript readiness on the same question's engine replay."""

from collections import Counter
import json
import math
from pathlib import Path
import sys


def plain(text):
    return " ".join("".join(c if c.isalnum() else " " for c in text).lower().split())


def percentiles(values):
    values = sorted(values)
    return [
        values[math.ceil(len(values) * p) - 1] if values else None for p in (0.5, 0.9)
    ]


def report(root, runs, *, require_no_later_speech=False):
    engine = {
        (r["play"], r["condition"]): r
        for r in json.loads((root / "end-interim.json").read_text())
        if r["called_question"]
    }
    judged = {
        r["play"]: r
        for r in json.loads((root / "matched-questions.json").read_text())
        if r.get("arrival_ms") == 500 and r.get("off_ms") is not None
    }
    assert {play for play, _ in engine} == set(judged)
    out = {}
    for voice in sorted({r["voice"] for r in runs}):
        trials = [r for r in runs if r["voice"] == voice]
        assert len(trials) == len(judged) and {r["play"] for r in trials} == set(judged)
        pairs, strict, kinds = [], [], Counter()
        for r in trials:
            play = r["play"]
            offers = [
                p
                for p in r["attempts"]
                if p["ready_ms"] < r["end_ms"]
                and p["text"].strip()
                and (not require_no_later_speech or not p["later_voice"])
            ]
            latest = offers[-1] if offers else None
            same = latest is not None and plain(latest["text"]) == plain(r["final"])
            exact = plain(r["final"]) == plain(r["script"])
            condition = "same" if same else "changed"
            measurement = engine[play, condition]
            off = measurement["off_ms"]
            on = measurement["on_ms"] if latest is not None else off
            assert off == judged[play]["off_ms"]
            kinds["offered"] += latest is not None
            kinds["reused"] += same
            kinds["discarded"] += latest is not None and not same
            kinds["no_offer"] += latest is None
            kinds["final_reproduces_script"] += exact
            kinds["reused_with_script"] += same and exact
            kinds["fallback_chats"] += (
                measurement["chats_on"] - 1 if latest is not None else 0
            )
            pairs.append((off, on))
            if exact and judged[play]["both_judges_pass"]:
                strict.append((off, on))

        def metrics(pairs):
            return dict(
                n=len(pairs),
                baseline_ms=percentiles(a for a, b in pairs),
                end_ms=percentiles(b for a, b in pairs),
                paired_saving_ms=percentiles(a - b for a, b in pairs),
                at_or_below_1500=sum(b <= 1500 for a, b in pairs),
            )

        out[voice] = dict(
            counts=kinds,
            all_profiles=metrics(pairs),
            exact_question_and_two_judges=metrics(strict),
        )
    return out


if __name__ == "__main__":
    root = Path(__file__).resolve().parent
    rows = [json.loads(line) for line in Path(sys.argv[1]).read_text().splitlines()]
    print(
        json.dumps(
            {
                "latest_ready": report(root, rows),
                "no_later_speech": report(root, rows, require_no_later_speech=True),
            },
            indent=2,
        )
    )
