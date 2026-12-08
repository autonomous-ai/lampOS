"""Build the paired pause-chat replay input from frozen synthetic and holder clocks."""

import argparse
import hashlib
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
HOLDER_SHA = "27066eb7a61a1d8366597b7bb06ad8d3c04cc0b1d9a2d63cb1e6238ca62d03cf"


def rows(path):
    return [json.loads(line) for line in path.read_text().splitlines()]


def generate(holder, clock):
    raw = holder.read_bytes()
    if hashlib.sha256(raw).hexdigest() != HOLDER_SHA:
        raise ValueError("expected retained s0 holder ledger")
    field = {
        r["play"]: r["route_intervals_ms"]
        for r in json.loads(raw)["replies"]
        if r["play"]
    }
    readings = rows(HERE / "speech.jsonl")
    speech = {(r["voice"], r["play"]): r for r in readings}
    plays = {r["play"] for r in readings}
    expected = {(v, play) for v in ("Samantha", "Daniel") for play in plays}
    if len(plays) != 22 or len(readings) != 44 or set(speech) != expected:
        raise ValueError("expected both readings of 22 plays")
    answers = rows(HERE / "replies.jsonl")
    seen = set()
    for reply in answers:
        key = reply["input"], reply["play"]
        identity = (*key, reply["order"])
        if identity in seen or reply["stop"] != "stop" or not reply["pieces"]:
            raise ValueError("duplicate or incomplete model stream")
        seen.add(identity)
        s = speech[key]
        f = field[s["play"]]
        if s["final"] != reply["heard"]:
            raise ValueError("model request differs from final words")
        yield {
            "play": s["play"],
            "voice": s["voice"],
            "order": reply["order"],
            "end_ms": s["end_ms"],
            "words": s["final"],
            "end_interim": s["end_interim"],
            "events": s["events"],
            "pieces": [p["text"] for p in reply["pieces"]],
            "final_ms": f["line_end_to_words"]
            if clock == "field"
            else max(1, round(s["final_ready_ms"] - s["end_ms"])),
            "first_ms": reply["pieces"][0]["at_ms"]
            if clock == "local"
            else f["words_to_first_event"],
        }
    if seen != {
        (*key, order) for key in speech for order in ("ascending", "descending")
    }:
        raise ValueError("missing voice, order or play")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("holder", type=Path)
    parser.add_argument("clock", choices=["field", "local", "field-chat-only"])
    args = parser.parse_args()
    for trial in generate(args.holder, args.clock):
        print(json.dumps(trial, ensure_ascii=False))
