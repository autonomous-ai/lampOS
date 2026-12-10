"""Read retained empty-room s0/c recordings. Emit numeric acoustic diagnostics only."""

import argparse
import base64
from bisect import bisect_left
from dataclasses import dataclass, field
import json
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import numpy as np
from event_playout import TOPICS, read_plays
from event_questions import QUESTIONS, REFERENCE_SHA, measure, pinned_table
from independent_word import Reader, words
from whole_answer import native_groups, number, strict_json

HERE = Path(__file__).resolve().parent
REASON = {
    "aligned": 0,
    "not_question": 1,
    "partial_play": 2,
    "no_answer": 3,
    "unresolved_native": 4,
    "unverified_text": 5,
    "overlapping_source": 6,
    "capture_gap": 7,
    "clock": 8,
    "short_window": 9,
    "unconfirmed_words": 10,
    "phonetic_disagreement": 11,
    "outside_anchor": 12,
    "bad_reference": 13,
    # A sound in the 100 ms before the first word (independent_word, 10 Dec).
    "sound_before_word": 14,
}
DECL = {"type": "lamp_msgs/Audio", "version": 1, "kind": "event", "period_ms": 20}
MIC = "mic1/audio"


@dataclass
class Window:
    row: dict
    text: list
    mono: int
    wall: int
    clock: str
    last_us: int
    output_until: int
    frames: list = field(default_factory=list)


def anchor(play, group, totals, eligible, last_ms, next_wall):
    event = measure(play, group, totals, eligible)
    row = dict(play=play["n"], eligible=int(eligible), answered=event["answered"])
    if "request" in event:
        row.update(
            request=event["request"],
            seq=event["verdict_seq"],
            boot_hi=int(group["voice/turn"][0][0]["boot"][:8], 16),
            boot_lo=int(group["voice/turn"][0][0]["boot"][8:], 16),
        )
    if not eligible:
        return row, "not_question", None
    if not play["whole"]:
        return row, "partial_play", None
    if not event["answered"]:
        return row, "no_answer", None
    if event["basis"] != "cue_free":
        return row, "unresolved_native", None
    req = row["request"]
    # Competing playout, speech or exchange in the attribution window can make a
    # correctly recognized word belong to another source.
    for topic in (*TOPICS, "voice/said", "voice/exchange"):
        if any(b.get("request") != req for _, b in group[topic]):
            return row, "overlapping_source", None
        if len({h["boot"] for h, _ in group[topic]}) > 1:
            return row, "unresolved_native", None
    said = [b for _, b in group["voice/said"]]
    if (
        not said
        or len(said) != totals["voice/said"][req]
        or not said[-1]["finished"]
        or any(b["finished"] for b in said[:-1])
    ):
        return row, "unverified_text", None
    expected = words("".join(b["text"] for b in said))
    if not expected:
        return row, "unverified_text", None
    h, b = next((h, b) for h, b in group["voice/playout"] if b["level"] > 0)
    mono = b["start_us"]
    if group["voice/turn"][0][0]["at_us"] > mono:
        return row, "unresolved_native", None
    last_positive = b["end_us"]
    for _, chunk in group["voice/playout"]:
        if chunk["start_us"] < mono or chunk["level"] <= 0:
            continue
        if chunk["start_us"] - last_positive >= 250_000:
            break
        last_positive = chunk["end_us"]
    output_until = min(
        [last_positive + 150_000]
        + [
            item["stamp"]["at_us"]
            for _, item in group["voice/timing"]
            if item["event"] in ("cancelled", "interrupted")
        ]
    )
    wall = h["at_unix_ms"] * 1000 + mono - h["at_us"]
    last_us = (play["mac_start"] + play["offset"]) // 1000 + last_ms * 1000
    if (
        wall - 450_000 <= last_us
        or wall + 1_550_000 >= next_wall
        or wall + 1_550_000 > play["end"] + 25_000_000
    ):
        return row, "overlapping_source", None
    return (
        row,
        None,
        Window(
            row, expected, mono, wall, b["stamp"]["clock_id"], last_us, output_until
        ),
    )


def collect(path, windows):
    ends = [w.wall + 1_550_000 for w in windows]
    if any(w.wall - 450_000 <= end for w, end in zip(windows[1:], ends)):
        raise ValueError("overlapping search windows")
    previous_wall = -1
    declared = False
    with path.open("rb") as f:
        for line in f:
            r = strict_json(line)
            if "declaration" in r:
                d = r["declaration"]
                if (
                    set(r) != {"topic", "declaration"}
                    or r["topic"] != MIC
                    or d != DECL
                    or any(type(d[k]) is not type(v) for k, v in DECL.items())
                ):
                    raise ValueError("invalid mic declaration")
                declared = True
                continue
            if not declared or set(r) != {"header", "payload_b64"}:
                raise ValueError("invalid mic envelope")
            h = r["header"]
            if (
                (h["source"], h["topic"], h["enc"], h["type"], h["kind"])
                != ("ears", MIC, "json+pcm", "lamp_msgs/Audio", "event")
                or not isinstance(h["boot"], str)
                or not re.fullmatch("[a-f0-9]{16}", h["boot"])
            ):
                raise ValueError("invalid microphone source")
            wall = number(h["at_unix_ms"]) * 1000
            if wall < previous_wall:
                raise ValueError("microphone wall clock reversed")
            previous_wall = wall
            i = bisect_left(ends, wall)
            if i == len(windows) or wall < windows[i].wall - 450_000:
                continue
            tail = windows[i].frames
            if len(tail) >= 160:
                raise ValueError("excess frames inside search window")
            head, pcm = base64.b64decode(r["payload_b64"], validate=True).split(
                b"\n", 1
            )
            meta = strict_json(head)
            if (
                number(meta["sample_rate"]) != 16000
                or number(meta["channels"]) != 1
                or meta["sample_format"] != "S16LE"
                or len(pcm) != 640
            ):
                raise ValueError("invalid microphone samples")
            tail.append(
                (
                    h["boot"],
                    number(h["seq"]),
                    number(meta["sequence"]),
                    number(h["at_us"]),
                    wall,
                    h.get("clock"),
                    pcm,
                )
            )
    if not declared:
        raise ValueError("missing mic declaration")


def locate(window, reader):
    f = window.frames
    if not f:
        return "short_window", None
    boot, seq, block, first = f[0][:4]
    origin = first - 20_000
    for i, (b, s, n, at, wall, clock, _) in enumerate(f):
        if b != boot or s != seq + i or n != block + i or (i and at <= f[i - 1][3]):
            return "capture_gap", None
        if (
            (clock is not None and clock != window.clock)
            or abs((wall - at) - (window.wall - window.mono)) > 5000
            or abs(at - first - i * 20_000) > 8000
        ):
            return "clock", None
    samples = np.frombuffer(b"".join(frame[-1] for frame in f), "<i2")
    why, pos = reader.locate(
        samples, round((window.mono - origin) * 0.016), window.text
    )
    if pos is None:
        return why, None
    stamp = origin + round(pos * 62.5)
    if stamp > window.output_until:
        return "outside_anchor", None
    return why, stamp


def report(kit, segment, reader):
    plays = read_plays(kit / ("plays-" + segment + ".tsv"))
    refs = {
        int(r["n"]): (r["id"], r["last_word_ms"])
        for r in pinned_table(HERE / "c-last-word-ms-400.tsv", REFERENCE_SHA)
    }
    questions = {
        int(r["play"]): r["clip"]
        for r in pinned_table(HERE / "question-plays.tsv", QUESTIONS)
    }
    expected = 80 if segment == "s0" else 400
    if len(plays) != expected or any(
        p["n"] != i
        or refs[i][0] != p["clip"]
        or (i in questions and questions[i] != p["clip"])
        for i, p in enumerate(plays, 1)
    ):
        raise ValueError("unexpected retained play identities")
    folder = kit / segment
    groups, totals = native_groups(
        folder, plays, (*TOPICS, "voice/exchange", "voice/said")
    )
    rows = []
    windows = []
    for i, (p, g) in enumerate(zip(plays, groups, strict=True)):
        eligible = p["n"] in questions
        last = refs[p["n"]][1]
        if eligible and (
            not last.isdecimal()
            or int(last) * 1_000_000 > p["mac_end"] - p["mac_start"]
            and p["whole"]
        ):
            rows.append(
                dict(
                    play=p["n"],
                    eligible=1,
                    answered=sum(
                        b["verdict"] == "answered" for _, b in g["voice/turn"]
                    ),
                    reason=REASON["bad_reference"],
                )
            )
            continue
        row, why, w = anchor(
            p,
            g,
            totals,
            eligible,
            int(last) if eligible else 0,
            plays[i + 1]["start"] if i + 1 < len(plays) else p["end"] + 25_000_001,
        )
        rows.append(row)
        if w:
            windows.append(w)
        else:
            row["reason"] = REASON[why]
    collect(folder / "audio1/mic1_audio.jsonl", windows)
    for w in windows:
        why, at = locate(w, reader)
        w.row["reason"] = REASON[why]
        if at is not None:
            w.row.update(
                mic_word_us=at,
                playout_us=w.mono,
                last_frame_to_mic_word_us=w.wall + at - w.mono - w.last_us,
            )
    total = sum(totals["native_answered"].values())
    outside = total - sum(r["answered"] for r in rows)
    if outside < 0:
        raise ValueError("native coverage mismatch")
    return dict(
        segment=int(segment == "c"),
        played=len(rows),
        eligible=sum(r["eligible"] for r in rows),
        answered_verdicts=total,
        outside_verdicts=outside,
        aligned=sum(r["reason"] == 0 for r in rows),
        rows=rows,
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kit", type=Path)
    parser.add_argument("segment", choices=["s0", "c"])
    parser.add_argument("vosk_model", type=Path)
    a = parser.parse_args()
    try:
        result = report(a.kit, a.segment, Reader(a.vosk_model))
    except (ValueError, KeyError, IndexError, TypeError, RuntimeError, OSError):
        sys.exit("Invalid retained input or model")
    print(json.dumps(result, allow_nan=False, separators=(",", ":")))
