"""Replay the frozen local chat deltas at their recorded rate, twice as fast or together."""

import argparse
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

from recognized_report import ranks, report

HERE = Path(__file__).resolve().parent
ARMS = ("recorded", "twice_as_fast", "together")
CLOCKS = ("field_stt_packet_ms", "host_stt_packet_ms")


def rows(name):
    return [json.loads(line) for line in (HERE / name).read_text().splitlines()]


def retime(answer, arm):
    pieces = answer["pieces"]
    stamps = [p["at_ms"] for p in pieces]
    if not pieces or not pieces[0]["text"].strip() or stamps != sorted(stamps):
        raise ValueError("expected a nonblank first delta and ordered times")
    first = stamps[0]
    elapsed = [s - first for s in stamps]
    if arm == "twice_as_fast":
        elapsed = [d // 2 for d in elapsed]
    elif arm == "together":
        elapsed = [0] * len(pieces)
    elif arm != "recorded":
        raise ValueError("unknown arm")
    return dict(
        answer,
        pieces=[
            dict(piece, at_ms=first + delay)
            for piece, delay in zip(pieces, elapsed, strict=True)
        ],
    )


def run(ledger):
    captured = rows("recognized-streams.jsonl")
    baseline = rows("recognized-engine.jsonl")
    readings = rows("end-readiness.jsonl")
    judgments = json.loads((HERE / "recognized-quality.json").read_text())
    cargo = shutil.which("cargo") or str(Path.home() / ".cargo/bin/cargo")
    results = []
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "streams.jsonl"
        for arm in ARMS:
            path.write_text(
                "".join(json.dumps(retime(a, arm)) + "\n" for a in captured)
            )
            cmd = [
                cargo,
                "test",
                "--locked",
                "-p",
                "lamp-voice",
                "--lib",
                "replay_recognized_questions",
                "--",
                "--ignored",
                "--nocapture",
            ]
            proc = subprocess.run(
                cmd,
                cwd=HERE.parents[2],
                env={
                    **os.environ,
                    "LAMP_S0_RECOGNIZED_STREAMS": str(path),
                    "LAMP_S0_TIMELINE": str(ledger),
                },
                check=False,
                capture_output=True,
                text=True,
            )
            if proc.returncode:
                raise RuntimeError((proc.stdout + proc.stderr)[-4000:])
            outcomes = [
                json.loads(line.removeprefix("RECOGNIZED "))
                for line in proc.stdout.splitlines()
                if line.startswith("RECOGNIZED ")
            ]
            summary = report(outcomes, judgments, readings)
            for old, new in zip(baseline, outcomes, strict=True):
                if old.keys() != new.keys():
                    raise ValueError("engine result fields changed")
                allowed = {
                    k
                    for k in CLOCKS
                    if arm != "recorded" and old[k] is not None and new[k] is not None
                }
                if any(old[k] != new[k] for k in old.keys() - allowed):
                    raise ValueError(
                        f"frozen baseline, identity or emitted answer changed on play {old['play']}"
                    )
            for group in summary:
                voice, order = group["input"], group["order"]
                if voice == "script":
                    continue
                for clock in CLOCKS:
                    saved = [
                        b[clock] - n[clock]
                        for b, n in zip(baseline, outcomes, strict=True)
                        if b["input"] == voice
                        and b["order"] == order
                        and b[clock] is not None
                    ]
                    stats = group[clock]
                    results.append(
                        {
                            "arm": arm,
                            "input": voice,
                            "order": order,
                            "clock": clock,
                            "timed": stats["timed"],
                            "both_pass": group["both_pass"],
                            "packet_ms": stats["played_to_packet_ms"],
                            "saving_ms": ranks(saved),
                            "within": stats["within_1500"],
                            "pass_within": stats["pass_within_1500"],
                            "direct_pass_within": stats["direct_pass_within_1500"],
                        }
                    )
    return results


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("holder_ledger", type=Path)
    print(json.dumps(run(parser.parse_args().holder_ledger.resolve()), indent=2))
