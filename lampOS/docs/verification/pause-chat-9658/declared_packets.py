"""Replay the complete local text streams on the original per-play final and audio waits."""
import argparse
import json
from pathlib import Path

from end_packet_report import CASE_SHA, raw
from packet_clocks import identity
from replay import rows


def cases(cadence, streams):
    results = rows(streams)
    cases = list(map(json.loads, raw(cadence, CASE_SHA).splitlines()))
    if len(results) != 84 or list(map(identity, results)) != list(map(identity, cases)):
        raise ValueError("incomplete or reordered service run")
    for case, result in zip(cases, results, strict=True):
        if (result["status"] != "complete" or result["calls"] or result["first_call_ms"] is not None
                or not result["chunks"] or result["tools"] != 12):
            raise ValueError("text-only replay cannot represent this service result")
        times, pieces = zip(*result["chunks"], strict=True)
        if sorted(times) != list(times) or not all(isinstance(piece, str) for piece in pieces):
            raise ValueError("invalid first-content stream")
        yield dict(case, first_ms=times[0], offsets=[t - times[0] for t in times], pieces=pieces)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cadence", type=Path)
    parser.add_argument("streams", type=Path)
    args = parser.parse_args()
    for row in cases(args.cadence, args.streams):
        print(json.dumps(row, separators=(",", ":")))
