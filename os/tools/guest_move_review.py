"""Recheck saved operation receipts against an independent full calibration."""
import argparse
from pathlib import Path
import re

from guest_migration import read, require
from guest_move_matrix import check, parse


def review(plan, pin, folders):
    expected = plan["rows"]
    require(re.fullmatch("[0-9a-f]{64}", pin) and plan["envelope_sha256"] == pin,
            "wrong envelope")
    require(type(plan["sequence"]) is int and re.fullmatch("[0-9a-f]{64}", plan["shape"]),
            "invalid calibration")
    require(isinstance(expected, list) and expected and len(set(expected)) == len(expected)
            and len({parse(case)[0] for case in expected}) == 1, "invalid plan")
    disks, nonces, done = set(), set(), set()
    for folder in folders:
        requested = read(folder / "requested.json")
        cases = requested["rows"]
        require(requested == dict(plan, rows=cases) and isinstance(cases, list) and cases,
                "different calibration")
        for case in cases:
            require(case in expected and case not in done, "unexpected or repeated case")
            path = folder / case
            cut, recover = (read(path / name) for name in ("cut.json", "recover.json"))
            require(all(isinstance(pair, list) and len(pair) == 2 for pair in (cut, recover)),
                    "missing event pair")
            nonce = cut[0]["nonce"]
            require(re.fullmatch("[0-9a-f]{32}", nonce) and nonce not in nonces,
                    "invalid or reused nonce")
            for record, event in zip(cut + recover, ("boundary", "host", "recover", "host")):
                require(record["event"] == event and record["case"] == case
                        and record["envelope_sha256"] == pin and record["nonce"] == nonce,
                        "unmatched receipt")
            require(cut[0]["shape"] == plan["shape"] and cut[0]["sequence"] == plan["sequence"],
                    "wrong layout or release")
            check(case, (cut, recover), disks)
            nonces.add(nonce)
            done.add(case)
    return [case for case in expected if case not in done]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("plan", type=Path)
    parser.add_argument("pin")
    parser.add_argument("folders", nargs="+", type=Path)
    args = parser.parse_args()
    calibration = read(args.plan)
    missing = review(calibration, args.pin, args.folders)
    print("Operation receipts checked", len(calibration["rows"]) - len(missing),
          "missing", len(missing))
    if missing:
        print("First missing", missing[0])
        raise SystemExit(1)
