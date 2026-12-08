#!/usr/bin/env python3
"""Count all attempts, then compare the same qualified question in both arms."""

import argparse
import base64
import json
import os
import re
import subprocess
import sys
import tempfile
import zipfile
from collections import Counter, defaultdict
from contextlib import contextmanager
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from board import CANDIDATE, STABLE
from row import schedule

TOPICS = (
    "voice/turn",
    "voice/heard",
    "voice/said",
    "voice/timing",
    "voice/playout",
    "voice/exchange",
)


def package(z, name, directory):
    info = z.getinfo(name)
    if info.file_size > 12 * 1024 * 1024:
        raise ValueError("capture too large")
    out = directory / name
    out.write_bytes(z.read(info))
    return out


def first_answer(tokens, choices):
    # Excluding preambles makes the first confirmed word answer-bearing.
    return re.fullmatch(choices, " ".join(tokens)) is not None


def emitted_answer(texts, choices, scorer):
    if len(texts) != 1 or not isinstance(texts[0], str):
        return None
    # Accept words separated by spaces and ordinary terminal punctuation.
    # Never remove internal punctuation, signs, units or operators to obtain a match.
    phrase = re.fullmatch(
        r"([A-Za-z0-9]+(?:[ \t\r\n]+[A-Za-z0-9]+)*)[.!]?", texts[0].strip()
    )
    if phrase is None:
        return None
    tokens = scorer.spoken_tokens(phrase[1].lower().split())
    return tokens if first_answer(tokens, choices) else None


def decoded_words(rows):
    # The shared decoder supplies raw timed text. Decide on punctuation before
    # extracting words, on both the full and the independent short recording.
    result = []
    for index, (raw, at, confidence) in enumerate(rows):
        pattern = (
            r"([A-Za-z0-9]+)[.!]?" if index == len(rows) - 1 else r"([A-Za-z0-9]+)"
        )
        match = re.fullmatch(pattern, raw.strip())
        if match is None:
            return []
        result.append((match[1].lower(), at, confidence))
    return result


@contextmanager
def room_reader():
    command = [
        str(Path(os.environ["ANSWER_VENV"]) / "bin/python"),
        "-I",
        "-u",
        str(HERE / "scorer" / "kr3_decode.py"),
        os.environ["ANSWER_MODEL"],
    ]
    with subprocess.Popen(
        command,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        env={**os.environ, "HF_HUB_OFFLINE": "1", "OMP_NUM_THREADS": "2"},
    ) as child:
        try:
            if child.stdout.readline() != b"ready\n":
                raise RuntimeError("local word reader did not start")

            def decode(pcm):
                child.stdin.write(base64.b64encode(pcm.astype("<i2").tobytes()) + b"\n")
                child.stdin.flush()
                return decoded_words(json.loads(child.stdout.readline()))

            yield decode
        finally:
            child.stdin.close()


def analyze(src, case, clip, scorer, reader, binding):
    with tempfile.TemporaryDirectory() as tmp, zipfile.ZipFile(src) as z:
        if json.loads(z.read("binding.json")) != binding:
            raise ValueError("capture does not belong to this play and arm")
        if json.loads(z.read("coverage.json")).get("complete") is not True:
            return {
                "input": "unknown",
                "qualifier": case["qualifier"],
                "verdicts": 0,
                "reason": "incomplete_capture",
            }
        folder = Path(tmp)
        group = defaultdict(list)
        for topic in TOPICS:
            path = package(z, topic.replace("/", "_") + ".jsonl", folder)
            previous = None
            for head, encoded in scorer.records(path, topic):
                if previous and (
                    previous["boot"] != head["boot"]
                    or (topic != "voice/timing" and previous["seq"] + 1 != head["seq"])
                ):
                    group["incomplete"].append(topic)
                previous = head
                msg = json.loads(encoded)
                if topic != "voice/timing" or msg.get("event") not in (
                    "state",
                    "heartbeat",
                ):
                    group[topic].append((head, msg))
        verdicts = group["voice/turn"]
        question = scorer.question_receipt(group, case["ask"])
        row = {
            "input": question,
            "verdicts": len(verdicts),
            "qualifier": case["qualifier"],
        }
        reason, anchor = scorer.attribution(group)
        if len(verdicts) == 1:
            counters = json.loads(z.read("counts.json")).get(
                str(verdicts[0][1]["request"]), {}
            )
            row["kept"] = counters.get("kept")
            row["attempt_origins"] = list(counters.get("attempts", {}).values())
        if reason or question != "complete_question":
            return dict(row, reason=reason or question)
        stamp, texts, _, scheduled = anchor
        if not scheduled:
            return dict(row, reason="missing_confirmed_schedule")
        mic = package(z, "mic1_audio.jsonl", folder)
        reason, origin, pcm = next(
            scorer.audio_windows(mic, [(0, 2**63 - 1)], "mic1/audio")
        )
        if reason:
            return dict(row, reason=reason)
        emitted = emitted_answer(texts, case["answer"], scorer)
        if emitted is None:
            return dict(row, reason="answer_form_unverified")
        measured = scorer.score_audio(
            pcm,
            origin,
            clip,
            stamp,
            reader,
            lambda heard: scorer.spoken_tokens(heard) == emitted,
        )
        row["reason"] = measured["reason"]
        if measured["reason"] == "measured":
            row["answer_ms"] = measured["latency_ms"]
        return row


def percentile(values):
    return (
        [round(float(x)) for x in np.percentile(values, [50, 90])] if values else None
    )


def summary(records):
    result = {}
    for arm in ("off", "on"):
        group = [r for (a, _), r in records.items() if a == arm]
        result[arm] = {
            "planned": 50,
            "completed_captures": len(group),
            "complete_audible_answer_independently_verified": None,
            "reasons": dict(Counter(r["reason"] for r in group)),
            "inputs": dict(Counter(r["input"] for r in group)),
            "multiple_verdicts": sum(r["verdicts"] > 1 for r in group),
            "kept_true": sum(r.get("kept") is True for r in group),
            "kept_false": sum(r.get("kept") is False for r in group),
            "kept_unknown": sum(r.get("kept") is None for r in group),
            "observed_attempt_origins": dict(
                Counter(x for r in group for x in r.get("attempt_origins", []))
            ),
        }
    both = [
        i
        for i in range(1, 51)
        if all("answer_ms" in records.get((arm, i), {}) for arm in ("off", "on"))
    ]
    sets = {arm: [records[arm, i]["answer_ms"] for i in both] for arm in ("off", "on")}
    deltas = [a - b for a, b in zip(sets["off"], sets["on"])]
    result["matched"] = {
        "n": len(both),
        "off_ms": percentile(sets["off"]),
        "on_ms": percentile(sets["on"]),
        "saving_ms": percentile(deltas),
    }
    paired = [
        (records["off", i], records["on", i])
        for i in range(1, 51)
        if ("off", i) in records and ("on", i) in records
    ]

    def concern(r):
        return r["input"] == "possible_input_cutoff" or r["verdicts"] > 1

    qualifiers = [(a, b) for a, b in paired if a["qualifier"]]
    known = [
        (a, b)
        for a, b in qualifiers
        if all(
            concern(r) or (r["input"] == "complete_question" and r["verdicts"] == 1)
            for r in (a, b)
        )
    ]
    result["matched_qualifiers"] = {
        "n": len(qualifiers),
        "classifiable": len(known),
        "unknown": len(qualifiers) - len(known),
        "new_suspected_splits": sum(concern(b) and not concern(a) for a, b in known),
    }
    return result


def validate_run(events, plan):
    """Match an uninterrupted prefix of the sealed schedule plus the restore receipt."""
    if not events:
        raise ValueError("empty run log")
    receipt = events[-1].get("restore")
    if (
        not isinstance(receipt, dict)
        or receipt.get("restored") is not True
        or (receipt.get("sequence"), receipt.get("sha256")) != (18572, STABLE[18572])
    ):
        raise ValueError("missing verified 18572 restore receipt; partial data only")
    expected = []
    for block, (arm, plays) in enumerate(plan):
        expected.append({"block": block, "arm": arm})
        for pair, key in plays:
            expected.extend(
                [
                    {"block": block, "pair": pair, "key": key, "attempted": True},
                    {"block": block, "pair": pair, "completed": True},
                ]
            )
    blocks, complete, invocations = {}, set(), set()
    config = None
    if len(events) - 1 > len(expected):
        raise ValueError("extra play events")
    for event, wanted in zip(events[:-1], expected):
        if "arm" in wanted:
            ident = event.get("identity", {})
            invocation = ident.get("invocation", "")
            if (
                event != {**wanted, "identity": ident}
                or ident.get("voice") != CANDIDATE
                or ident.get("flag") != wanted["arm"]
                or not re.fullmatch("[0-9a-f]{32}", invocation)
                or not int(invocation, 16)
                or invocation in invocations
                or not re.fullmatch("[0-9a-f]{64}", ident.get("config", ""))
                or (config is not None and ident["config"] != config)
            ):
                raise ValueError("unexpected block identity")
            config = ident["config"]
            invocations.add(invocation)
            blocks[event["block"]] = event
        elif event != wanted:
            raise ValueError("unexpected play sequence")
        elif event.get("completed"):
            complete.add((event["block"], event["pair"]))
    return blocks, complete


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    sys.path.insert(0, str(HERE / "scorer"))
    import score

    if json.loads((args.out / "schedule.json").read_text()) != json.loads(
        json.dumps(schedule())
    ):
        raise ValueError("schedule does not match the sealed kit")
    cases = json.loads((HERE / "cases.json").read_text())
    events = [
        json.loads(l) for l in (args.out / "events.jsonl").read_text().splitlines()
    ]
    blocks, complete = validate_run(events, schedule())
    records = {}
    with room_reader() as reader:
        for block, (arm, plays) in enumerate(schedule()):
            for pair, key in plays:
                if (block, pair) in complete:
                    identity = blocks[block]["identity"]
                    records[arm, pair] = analyze(
                        args.out / f"{arm}-{pair:02d}.zip",
                        cases[key],
                        HERE / "clips" / (key + ".wav"),
                        score,
                        reader,
                        {
                            "arm": arm,
                            "invocation": identity["invocation"],
                            "pair": pair,
                            "key": key,
                            "voice": CANDIDATE,
                        },
                    )
    print(
        json.dumps(
            dict(
                **summary(records),
                attempted=sum(bool(e.get("attempted")) for e in events),
                restore_verified=any(
                    (e.get("restore") or {}).get("restored") for e in events
                ),
            ),
            sort_keys=True,
        )
    )


if __name__ == "__main__":
    main()
