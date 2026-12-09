"""Measure each matched play once against End-only, including the two blind verdicts."""
import argparse
import hashlib
import json
from collections import defaultdict
from pathlib import Path

from end_packet_report import raw
from packet_clocks import identity
from replay import HERE, HOLDER_SHA, rows
from report import pair

DATA = HERE / "declared-chat"


def answer_key(question, pieces):
    return hashlib.sha256(json.dumps(
        [question, [piece.strip() for piece in pieces]], ensure_ascii=False
    ).encode()).hexdigest()


def judgments():
    grades = defaultdict(dict)
    for judge in ("Claude", "Codex"):
        prefix = DATA / "quality" / judge.lower()
        packet = json.loads(prefix.with_name(prefix.name + "-packet.json").read_bytes())
        verdicts = json.loads(prefix.with_name(prefix.name + "-verdict.json").read_bytes())
        items = {r["item"]: r for r in packet["items"]}
        if len(verdicts) != 67 or len(items) != 67 or {r["item"] for r in verdicts} != items.keys():
            raise ValueError(f"incomplete {judge} packet")
        for row in verdicts:
            item = items[row["item"]]
            key = answer_key(item["question"], item["spoken_pieces"])
            if (judge in grades[key] or row["full"] not in ("pass", "fail")
                    or row["opening"] not in ("direct", "filler") or not row["reason"].strip()):
                raise ValueError(f"invalid {judge} judgment")
            grades[key][judge] = row
    return grades


def report(holder):
    field = {identity(r): r for r in rows(HERE / "end-packet-rows.jsonl")}
    room = {r["play"]: r for r in json.loads(raw(holder, HOLDER_SHA))["replies"]}
    asks = {(r["voice"], r["play"]): r["question"] for r in rows(HERE / "speech.jsonl")}
    grades = judgments()
    log = (DATA / "packets.txt").read_text()
    if len(field) != 84 or "test result: ok. 1 passed" not in log:
        raise ValueError("incomplete replay")
    groups = defaultdict(list)
    assessed = set()
    for line in log.splitlines():
        if not line.startswith("END_PACKETS "):
            continue
        new = json.loads(line.removeprefix("END_PACKETS "))
        voice, order, play = identity(new)
        old = field.pop(identity(new))
        if old["requests"] != new["requests"]:
            raise ValueError("changed admission")
        states = []
        for arm in (old, new):
            key = answer_key(asks[voice, play], arm["spoken"])
            assessed.add(key)
            judges = grades[key]
            if set(judges) != {"Claude", "Codex"}:
                raise ValueError("missing judge")
            states.append(all(j["full"] == "pass" for j in judges.values()))
        h = room[play]
        if (h["reference_to_endpoint_ms"] is None or h["receipt"] != "complete_question"
                or h["cue_status"] != "reported_absent"):
            continue
        saving = old["packet_ms"][1] - new["packet_ms"][1]
        projected = (h["reference_to_endpoint_ms"] + h["route_offsets_ms"]["first_answer_audio_ms"]
                     + old["packet_ms"][1] - old["packet_ms"][0] - saving)
        groups[voice, order].append((saving, projected, *states))
    if field or assessed != grades.keys() or len(groups) != 4:
        raise ValueError("missing or foreign trial or judgment")
    for (voice, order), group in sorted(groups.items()):
        if len(group) != 18:
            raise ValueError("incorrect complete-question coverage")
        yield dict(voice=voice, order=order, n=len(group),
                   additional_saving_ms=pair([r[0] for r in group]),
                   reference_to_packet_ms=pair([r[1] for r in group]),
                   within_1500=sum(t <= 1500 for _, t, _, _ in group),
                   both_full_control=sum(old for _, _, old, _ in group),
                   both_full_candidate=sum(new for _, _, _, new in group),
                   lost_full=sum(old and not new for _, _, old, new in group),
                   gained_full=sum(new and not old for _, _, old, new in group),
                   within_1500_and_both_full=sum(t <= 1500 and new for _, t, _, new in group))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("holder", type=Path)
    for row in report(parser.parse_args().holder):
        print(json.dumps(row, separators=(",", ":")))
