#!/usr/bin/env python3
"""Count all attempts, then compare the same qualified question in both arms."""

import argparse
import json
import re
import sys
import tempfile
import zipfile
from collections import Counter, defaultdict
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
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
    # A deliberately narrow, predeclared first-answer form. Abstain on
    # explanatory preambles, contradictions and forms outside these fixtures.
    s = " ".join(tokens)
    return bool(
        re.match(
            r"^(?:(?:the answer is|it is|it's|that is|that's) )?(?:"
            + choices
            + r")(?:\b|$)",
            s,
        )
    )


def analyze(src, case, clip, scorer, reader):
    with tempfile.TemporaryDirectory() as tmp, zipfile.ZipFile(src) as z:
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
        measured = scorer.score_audio(
            pcm,
            origin,
            clip,
            stamp,
            reader,
            lambda tokens: scorer.answer_prefix(tokens, texts, case["ask"]),
        )
        row["reason"] = measured["reason"]
        if measured["reason"] == "measured":
            # Attribute the first heard words to this answer, then require the
            # predeclared form in the full emitted opening as well.
            matches = first_answer(
                scorer.spoken_tokens(scorer.words(texts[0])), case["answer"]
            )
            if matches:
                row["answer_ms"] = measured["latency_ms"]
            else:
                row["reason"] = "answer_form_unverified"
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
            "completed": len(group),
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

    result["matched_qualifiers"] = {
        "n": sum(a["qualifier"] for a, b in paired),
        "new_suspected_splits": sum(
            a["qualifier"] and concern(b) and not concern(a) for a, b in paired
        ),
    }
    return result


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
    complete = {(e["block"], e["pair"]) for e in events if e.get("completed")}
    records = {}
    with score.local_reader() as reader:
        if reader is None:
            raise ValueError("local word reader required")
        for block, (arm, plays) in enumerate(schedule()):
            for pair, key in plays:
                if (block, pair) in complete:
                    records[arm, pair] = analyze(
                        args.out / f"{arm}-{pair:02d}.zip",
                        cases[key],
                        HERE / "clips" / (key + ".wav"),
                        score,
                        reader,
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
