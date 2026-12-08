"""Count quality and packet coverage on intended questions and recognized speech."""

import json
import math
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent


def ranks(values):
    seq = sorted(values)
    return [seq[math.ceil(q * len(seq)) - 1] if seq else None for q in (0.5, 0.9)]


def report(rows, judgments, readings):
    scripts = {r["play"]: r["script"] for r in readings}
    if len(scripts) != 22 or any(scripts[r["play"]] != r["script"] for r in readings):
        raise ValueError("expected the same intended questions for both voices")
    pairs = {(r["order"], r["input"], r["play"]): r for r in rows}
    groups = [
        (order, voice)
        for order in ("ascending", "descending")
        for voice in ("script", "Samantha", "Daniel")
    ]
    if len(pairs) != len(rows) or pairs.keys() != {
        (o, v, p) for o, v in groups for p in scripts
    }:
        raise ValueError("unexpected, missing or duplicate engine result")
    labels = {(j["request"], tuple(j["spoken"])): j for j in judgments}
    needed = {(scripts[r["play"]], tuple(r["pieces"])) for r in rows}
    if len(labels) != len(judgments) or labels.keys() != needed:
        raise ValueError("judgments differ from emitted answers")
    for j in judgments:
        for model in ("claude", "codex"):
            if j[model]["full"] not in ("pass", "fail", "uncertain") or j[model][
                "opening"
            ] not in ("direct", "filler", "unusable"):
                raise ValueError("incomplete rating")

    def judgment(r):
        return labels[scripts[r["play"]], tuple(r["pieces"])]

    def passed(j):
        return all(j[k]["full"] == "pass" for k in ("claude", "codex"))

    def direct(j):
        return passed(j) and all(
            j[k]["opening"] == "direct" for k in ("claude", "codex")
        )

    out = []
    for order, voice in groups:
        cases = [pairs[order, voice, n] for n in sorted(scripts)]
        ref = [pairs[order, "script", n] for n in sorted(scripts)]
        result = {
            "order": order,
            "input": voice,
            "n": len(cases),
            "both_pass": sum(passed(judgment(r)) for r in cases),
            "both_pass_direct": sum(direct(judgment(r)) for r in cases),
            "same_pieces_as_script": sum(
                r["pieces"] == s["pieces"] for r, s in zip(cases, ref, strict=True)
            ),
            "gained_pass": sum(
                passed(judgment(r)) and not passed(judgment(s))
                for r, s in zip(cases, ref, strict=True)
            ),
            "lost_pass": sum(
                not passed(judgment(r)) and passed(judgment(s))
                for r, s in zip(cases, ref, strict=True)
            ),
            "excluded": dict(
                Counter(r["fit_exclusion"] for r in cases if r["fit_exclusion"])
            ),
        }
        for clock in ("field_stt_packet_ms", "host_stt_packet_ms"):
            if voice == "script" and clock == "host_stt_packet_ms":
                continue
            times = []
            qualified = []
            first_direct = []
            for r in cases:
                if r[clock] is None or r["reference_to_endpoint_ms"] is None:
                    continue
                ms = r[clock] - r["detector_quiet_ms"] + r["reference_to_endpoint_ms"]
                times.append(ms)
                if passed(judgment(r)):
                    qualified.append(ms)
                if direct(judgment(r)):
                    first_direct.append(ms)
            result[clock] = {
                "timed": len(times),
                "played_to_packet_ms": ranks(times),
                "within_1500": sum(ms <= 1500 for ms in times),
                "timed_both_pass": len(qualified),
                "passed_played_to_packet_ms": ranks(qualified),
                "pass_within_1500": sum(ms <= 1500 for ms in qualified),
                "direct_pass_within_1500": sum(ms <= 1500 for ms in first_direct),
            }
        differences = [
            r["field_stt_packet_ms"] - s["field_stt_packet_ms"]
            for r, s in zip(cases, ref, strict=True)
            if passed(judgment(r))
            and passed(judgment(s))
            and r["field_stt_packet_ms"] is not None
            and s["field_stt_packet_ms"] is not None
        ]
        result["paired_common_pass_n"] = len(differences)
        result["recognized_minus_script_ms"] = ranks(differences)
        out.append(result)
    return out


if __name__ == "__main__":

    def lines(name):
        return [json.loads(l) for l in (HERE / name).read_text().splitlines()]

    print(
        json.dumps(
            report(
                lines("recognized-engine.jsonl"),
                json.loads((HERE / "recognized-quality.json").read_text()),
                lines("end-readiness.jsonl"),
            ),
            indent=2,
        )
    )
