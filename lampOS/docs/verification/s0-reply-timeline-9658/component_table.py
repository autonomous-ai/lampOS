"""Render the retained s0 component table in milliseconds."""

import hashlib
import json
import math
from itertools import pairwise
from pathlib import Path

HERE = Path(__file__).resolve().parent
IDENTITY = ("play", "request", "verdict_seq")


def load(name):
    report = json.loads((HERE / name).read_text())
    if report["segment"] != "s0":
        raise ValueError("expected s0")
    return report


def index(rows):
    keyed = {tuple(r[k] for k in IDENTITY): r for r in rows}
    if len(keyed) != len(rows):
        raise ValueError("duplicate verdict")
    return keyed


def durations(start, end):
    return end - start if start is not None and end is not None else None


def joined(ledger, phrases, inputs):
    if ledger.keys() != phrases.keys() or ledger.keys() != inputs.keys():
        raise ValueError("different verdict sets")
    for key, reply in ledger.items():
        phrase, edge = phrases[key], inputs[key]
        m = reply["marks_us"]
        end, packet = m["endpoint"], m["answer_packet"]
        output = phrase.get("first_output_phrase_us")
        if phrase["reason"] == "observed":
            if not (
                end <= output <= packet
                and output - end == phrase["decision_to_phrase_us"]
                and packet - output == phrase["phrase_to_packet_us"]
            ):
                raise ValueError("output phrase clock mismatch")
        elif output is not None:
            raise ValueError("unverified phrase")
        person = m["last_input"]
        if edge["reason"] == "input_measured":
            candidate = edge["last_input_us"]
            if end - candidate != edge["input_to_decision_us"]:
                raise ValueError("input clock mismatch")
            if person is None:
                person = candidate
            elif abs(person - candidate) > 1000:
                raise ValueError("input edge differs from full measurement")
        yield (
            reply,
            edge["reason"],
            phrase["reason"],
            [
                durations(person, end),
                durations(end, output),
                durations(output, packet),
                durations(packet, m["speaker_write"]),
                durations(m["speaker_write"], m["heard"]),
                durations(person, packet),
                durations(m["last_input"], m["heard"]),
            ],
        )


def percentiles(values, scale):
    values = sorted(x for x in values if x is not None)
    if not values:
        return ["0", "—", "—"]
    return [str(len(values))] + [
        f"{values[math.ceil(q * len(values)) - 1] / scale:,.1f}" for q in (0.5, 0.9)
    ]


LABELS = [
    "Last sound to decision",
    "Decision to output phrase",
    "Output phrase to packet",
    "Packet to speaker write",
    "Speaker write to heard answer",
    "Last sound to packet",
    "Last sound to heard answer",
]


def table(rows):
    print("# Retained s0 component timings\n")
    print(
        "All durations are milliseconds. The output phrase is the first keyed unfinished "
        "output transcript seen by the coordinator. Content identity and audibility require "
        "separate evidence. The last two columns give cumulative times from the question.\n"
    )
    print(
        "| Play | Request | Verdict seq | Room result | Input result | Output result | "
        + " | ".join(LABELS)
        + " |"
    )
    print("|" + "---|" * (6 + len(LABELS)))
    for reply, edge, phrase, spans in rows:
        cells = [str(reply[k]) for k in IDENTITY] + [reply["reason"], edge, phrase]
        cells.extend("—" if x is None else f"{x / 1000:,.1f}" for x in spans)
        print("| " + " | ".join(cells) + " |")

    for label, group in [
        ("All verdicts", rows),
        (
            "Complete question received",
            [r for r in rows if r[0]["receipt"] == "complete_question"],
        ),
    ]:
        print(f"\n## {label}\n")
        print("| Interval | n | p50 ms | p90 ms |\n|---|---:|---:|---:|")
        for j, name in enumerate(LABELS):
            print(
                "| "
                + " | ".join([name] + percentiles((r[3][j] for r in group), 1000))
                + " |"
            )

    print("\n## Shares of decision-to-packet time\n")
    print(
        "Both intervals share a phrase boundary. Each percentage divides by the same "
        "reply’s decision-to-packet time.\n"
    )
    print("| Interval | n | p50 % | p90 % |\n|---|---:|---:|---:|")
    common = [
        v
        for _, _, _, v in rows
        if v[1] is not None and v[2] is not None and v[1] + v[2] > 0
    ]
    for j in (1, 2):
        share = [100 * v[j] / (v[1] + v[2]) for v in common]
        print("| " + " | ".join([LABELS[j]] + percentiles(share, 1)) + " |")

    print("\n## Shares on acoustically timed replies\n")
    print(
        "Each share uses the same reply’s full acoustic duration. Stage durations must "
        "be ordered, sum to that duration and include both measured sound marks.\n"
    )
    complete = [
        v
        for *_, v in rows
        if v[-1] is not None
        and v[-1] > 0
        and all(x is not None and x >= 0 for x in v[:5])
        and sum(v[:5]) == v[-1]
    ]
    print("| Interval | n | p50 % | p90 % |\n|---|---:|---:|---:|")
    for j, name in enumerate(LABELS[:5]):
        print(
            "| "
            + " | ".join(
                [name] + percentiles((100 * v[j] / v[-1] for v in complete), 1)
            )
            + " |"
        )


def verdict_table(ledger, phrases, report):
    for field, name in (
        ("joined_sha256", "s0-prefix.json"),
        ("phrases_sha256", "s0-output-phrase.json"),
    ):
        if hashlib.sha256((HERE / name).read_bytes()).hexdigest() != report[field]:
            raise ValueError("verdict report has different source bytes")
    verdicts = index(report["rows"])
    if verdicts.keys() != ledger.keys() or verdicts.keys() != phrases.keys():
        raise ValueError("different verdict identities")

    print("\n## Answered verdict within the decision-to-packet interval\n")
    print(
        "The verdict time is the voice publisher’s mark for accepting the turn. "
        "Listed calls cover the whole exchange. Their start and finish times are unknown. "
        "Each row gives three successive intervals in milliseconds.\n"
    )
    labels = (
        "Decision to verdict",
        "Verdict to output phrase",
        "Output phrase to packet",
    )
    print(
        "| Play | Request | Verdict seq | Verdict result | Listed calls | "
        + " | ".join(labels)
        + " |"
    )
    print("|---:|---:|---:|---|---:|---:|---:|---:|")
    observed = []
    for key, reply in ledger.items():
        v, p = verdicts[key], phrases[key]
        cells = [str(x) for x in key] + [v["reason"], str(v.get("listed_calls", "—"))]
        if v["reason"] == "observed":
            m = reply["marks_us"]
            stamps = (
                m["endpoint"],
                v["verdict_at_us"],
                p["first_output_phrase_us"],
                m["answer_packet"],
            )
            intervals = tuple(b - a for a, b in pairwise(stamps))
            if (
                v["phrase_order"] != "at_or_after_verdict"
                or p["reason"] != "observed"
                or min(intervals) < 0
                or intervals
                != (
                    v["decision_to_verdict_us"],
                    v["verdict_to_phrase_us"],
                    v["phrase_to_packet_us"],
                )
                or sum(intervals[:2]) != p["decision_to_phrase_us"]
                or intervals[2] != p["phrase_to_packet_us"]
                or sum(intervals[1:]) != v["verdict_to_packet_us"]
            ):
                raise ValueError(
                    "verdict table needs three verified, ordered intervals"
                )
            observed.append((reply, v.get("listed_calls"), intervals))
            cells.extend(f"{t / 1000:,.1f}" for t in intervals)
        else:
            cells.extend(["—"] * 3)
        print("| " + " | ".join(cells) + " |")

    print(
        "\nEach share divides the interval by the decision-to-packet time on that same reply. "
        "The denominator changes only when the cohort changes.\n"
    )
    print("| Cohort | Interval | n | p50 ms | p90 ms | p50 share % | p90 share % |")
    print("|---|---|---:|---:|---:|---:|---:|")
    for cohort, selected in (
        ("All observed", observed),
        (
            "Complete question",
            [r for r in observed if r[0]["receipt"] == "complete_question"],
        ),
        ("Zero listed calls", [r for r in observed if r[1] == 0]),
        (
            "One or more listed calls",
            [r for r in observed if r[1] is not None and r[1] > 0],
        ),
    ):
        for j, label in enumerate(labels):
            times = percentiles((spans[j] for _, _, spans in selected), 1000)
            shares = percentiles(
                (100 * spans[j] / sum(spans) for _, _, spans in selected if sum(spans)),
                1,
            )
            if times[0] != shares[0]:
                raise ValueError("undefined share")
            print("| " + " | ".join([cohort, label, *times, *shares[1:]]) + " |")

    print("\n## Sound-to-sound shares with the verdict observed\n")
    print(
        "Each row uses the same two timed recordings and all six intervals sum to the measured duration on each play.\n"
    )
    print("| Interval | n | p50 ms | p90 ms | p50 share % | p90 share % |")
    print("|---|---:|---:|---:|---:|---:|")
    acoustic = []
    for reply, _, spans in observed:
        marks = reply["marks_us"]
        if marks["last_input"] is None or marks["heard"] is None:
            continue
        full = (
            marks["endpoint"] - marks["last_input"],
            *spans,
            marks["speaker_write"] - marks["answer_packet"],
            marks["heard"] - marks["speaker_write"],
        )
        if (
            min(full) < 0
            or sum(full) != marks["heard"] - marks["last_input"]
            or not sum(full)
        ):
            raise ValueError("inconsistent acoustic total")
        acoustic.append(full)
    for j, label in enumerate(
        (
            "Last sound to decision",
            *labels,
            "Packet to speaker write",
            "Speaker write to heard answer",
        )
    ):
        times = percentiles((spans[j] for spans in acoustic), 1000)
        shares = percentiles((100 * spans[j] / sum(spans) for spans in acoustic), 1)
        print("| " + " | ".join([label, *times, *shares[1:]]) + " |")


if __name__ == "__main__":
    ledger = index(load("s0-prefix.json")["replies"])
    phrases = index(load("s0-output-phrase.json")["rows"])
    inputs = index(load("s0-input-component.json")["rows"])
    table(list(joined(ledger, phrases, inputs)))
    verdict_table(ledger, phrases, load("s0-verdict-stage.json"))
