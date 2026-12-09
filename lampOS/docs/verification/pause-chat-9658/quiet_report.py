"""Score extra private preparations on exactly the Friday reference cohort."""

import argparse
import json
from collections import defaultdict
from pathlib import Path

from end_packet_report import raw
from packet_clocks import identity
from replay import HERE, HOLDER_SHA, rows
from report import pair


def report(holder):
    field = {identity(r): r for r in rows(HERE / "end-packet-rows.jsonl")}
    room = {r["play"]: r for r in json.loads(raw(holder, HOLDER_SHA))["replies"]}
    log = (HERE / "quiet-replay/packets.txt").read_text()
    if "test result: ok. 1 passed" not in log or len(field) != 84:
        raise ValueError("incomplete field or quiet replay")
    groups = defaultdict(list)
    for line in log.splitlines():
        if not line.startswith("QUIET_PACKETS "):
            continue
        r = json.loads(line.removeprefix("QUIET_PACKETS "))
        key = identity(r)
        f = field.pop(key)
        if r["spoken"] != f["spoken"]:
            raise ValueError("different admitted answer")
        h = room[r["play"]]
        saving = r["packet_ms"][0] - r["packet_ms"][1]
        projected = None
        if (
            h["receipt"] == "complete_question"
            and h["cue_status"] == "reported_absent"
            and h["reference_to_endpoint_ms"] is not None
        ):
            projected = (
                h["reference_to_endpoint_ms"]
                + h["route_offsets_ms"]["first_answer_audio_ms"]
                + f["packet_ms"][1]
                - f["packet_ms"][0]
                - saving
            )
        groups[key[:2]].append((saving, projected, *r["requests"]))
    if field or len(groups) != 4:
        raise ValueError("missing or foreign cases")
    for (voice, order), group in sorted(groups.items()):
        timed = [r for r in group if r[1] is not None]
        if (len(group), len(timed)) != (21, 18):
            raise ValueError("wrong field coverage")
        yield dict(
            voice=voice,
            order=order,
            trials=len(group),
            timed=len(timed),
            saving_ms=pair([r[0] for r in timed]),
            reference_to_packet_ms=pair([r[1] for r in timed]),
            within_1500=sum(r[1] <= 1500 for r in timed),
            requests=[sum(r[2] for r in group), sum(r[3] for r in group)],
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("holder", type=Path)
    for row in report(parser.parse_args().holder):
        print(json.dumps(row, separators=(",", ":")))
