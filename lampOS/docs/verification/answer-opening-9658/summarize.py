"""Summarize the fixed-synthesis prompt comparison against blinded word marks."""

import json
import math
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent
ARMS = ("original", "candidate")
JUDGES = ("maple", "ash")


def quantiles(values):
    if not values:
        return {"n": 0, "p50_ms": None, "p90_ms": None}
    ordered = sorted(values)
    return {
        "n": len(ordered),
        "p50_ms": ordered[math.ceil(len(ordered) * 0.5) - 1],
        "p90_ms": ordered[math.ceil(len(ordered) * 0.9) - 1],
    }


def passed_onset(arm):
    if any(arm[judge]["quality"] != "pass" for judge in JUDGES):
        return None
    first = arm["maple"]["first"]
    if not first or first != arm["ash"]["first"]:
        return None
    marks = arm["continuous"]
    if marks[0] is None or marks[first - 1] is None:
        return None
    return marks[first - 1] - marks[0]


def main(log):
    ledger = json.loads((ROOT / "ledger.json").read_text())
    cases = {}
    excluded = []
    for line in log.read_text().splitlines():
        if line.startswith("OPENING-SKIP "):
            excluded.append(line)
        if not line.startswith("OPENING "):
            continue
        row = json.loads(line.split(" ", 1)[1])
        key = (row["id"], row["profile"], row["early_ms"])
        if key in cases:
            raise ValueError(f"Duplicate host row {key}")
        for arm in ARMS:
            emitted = " ".join(row[arm]["pieces"]).split()
            judged = " ".join(ledger[row["id"]][arm]["phrases"]).split()
            if emitted != judged:
                raise ValueError(f"Words differ from judged reply {key} {arm}")
            if row[arm]["packet_ms"] is None or row[arm]["tools"]:
                raise ValueError(f"Unexpected outcome {key} {arm}")
        cases[key] = row

    if len(cases) + 2 * len(excluded) != len(ledger) * 9 * 2:
        raise ValueError("Incomplete paired replay")
    report = {"excluded": excluded, "groups": []}
    for early in (500, 1000):
        for controls in (False, True):
            rows = [r for (play, _, when), r in cases.items()
                    if when == early and (not play.startswith("s0-")) == controls]
            packets = [[r[arm]["packet_ms"] for arm in ARMS] for r in rows]
            good = []
            for row in rows:
                offsets = [passed_onset(ledger[row["id"]][arm]) for arm in ARMS]
                if None not in offsets:
                    good.append([row[arm]["packet_ms"] + offset
                                 for arm, offset in zip(ARMS, offsets)])
            groups = {}
            for name, pairs in (("packets", packets), ("accepted_first_word", good)):
                groups[name] = {
                    arm: {**quantiles([p[i] for p in pairs]),
                          "within_1500": sum(p[i] <= 1500 for p in pairs)}
                    for i, arm in enumerate(ARMS)
                }
                groups[name]["paired_saving"] = quantiles([a - b for a, b in pairs])
            report["groups"].append({"early_ms": early, "controls": controls, **groups})
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main(Path(sys.argv[1]))
