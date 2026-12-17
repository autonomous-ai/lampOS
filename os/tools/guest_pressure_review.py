"""Check saved disk-pressure receipts across separate launches. Never start a VM."""
import argparse
import json
from pathlib import Path
import re
import sys

import guest_cuts as cuts
import guest_matrix as matrix
from guest_migration import read, require


def cases(baseline):
    return {name: (route, fault) for name, (base, route, _, fault) in cuts.cases()
            if base == baseline and fault in ("full", "inodes", "blocks", "space")}


def held(row, exhaust):
    matrix.check_product(row["product"], "legacy")
    require(row["product"]["pending"] is False and row["automatic_retry"] is False
            and all(row[k] is True for k in ("reported", "stopped", "preserved", "forgotten"))
            and all(row["parts"][k] is True for k in ("voice", "light", "expression", "body")),
            "incomplete hold")
    if exhaust:
        require(row["reminder"] is True and re.fullmatch("[0-9a-f]{64}", row["proof"])
                and re.fullmatch("[0-9a-f]{32}", row["boot"]), "incomplete held proof")


def audit(row):
    require(row["ok"] is True and row["integrity"] is True and row["baseline_match"] is True
            and all(type(row[k]) is int and row[k] > 0 for k in ("entries", "tables"))
            and type(row["differing_tables"]) is int and row["differing_tables"] == 0
            and row["search_data_only"] is False, "inventory mismatch")
    # Only the main SQLite file's byte layout may differ after a clean boot.
    changed = row["memory_bytes_changed"]
    differences = row["differences"]
    require(type(changed) is bool and type(row["entries_changed"]) is int
            and row["entries_changed"] == int(changed)
            and differences == ({"changed": 1} if changed else {})
            and (not changed or type(differences["changed"]) is int), "unexpected drift")


def check(folder, baseline, pin, sequence, route, fault, disks, nonces):
    name = folder.name
    stages = matrix.stages(name)
    require(folder.is_dir() and not folder.is_symlink()
            and {p.stem for p in folder.glob("*.json")} == set(stages), "wrong stage set")
    for stage in stages:
        path = folder / (stage + ".json")
        require(path.is_file() and not path.is_symlink(), "missing receipt")
        rows = read(path)
        expected = ["boundary", "held" if route == "held" else "injected"] if stage == "cut" else [stage]
        require(isinstance(rows, list) and [r["event"] for r in rows] == expected + ["host"],
                "unexpected events")
        host, row = rows[-1], rows[-2]
        if stage == "cut":
            disk, nonce = host["disk"], host["nonce"]
            fields = matrix.key(name, pin, nonce)
            require(host["fresh"] is True and host["power_cut"] is False
                    and re.fullmatch("[0-9a-f]{64}", disk)
                    and disk not in disks and nonce not in nonces, "clone or nonce reused")
            disks.add(disk)
            nonces.add(nonce)
            require(all(type(r["sequence"]) is int and r["sequence"] == sequence for r in rows[:-1])
                    and type(row["status"]) is int and row["status"] > 0, "wrong cut")
        else:
            require(type(row["baseline"]) is int and row["baseline"] == baseline, "wrong baseline")
        require(host["stage"] == stage and host["offline"] is True and host["disk"] == disk
                and all(r[k] == v for r in rows for k, v in fields.items()), "foreign evidence")
        if route == "held":
            held(row, fault in cuts.EXHAUSTION)
            if fault in cuts.EXHAUSTION:
                if stage == "cut":
                    require(row["enospc"] == fault and row["receipt_under_pressure"] is True,
                            "late hold")
                    proof, boot = row["proof"], row["boot"]
                else:
                    require(row["rebooted"] is True and row["boot"] != boot and row["proof"] == proof,
                            "hold changed across reboot")
        elif stage == "cut":
            matrix.check_pressure(row, fault)
            matrix.check_reversal_trace(row)
            matrix.check_product(row["product"], "legacy")
            if route == "incomplete":
                require(row["product"]["pending"] is True, "missed incomplete undo")
                require(row.get("outcome_blocked") is True, "missing outcome fault")
        elif stage == "recover":
            matrix.check_product(row["product"], "legacy")
            require(row["ok"] is True and row["product"]["pending"] is False, "unfinished recovery")
        elif stage == "audit":
            audit(row)
            snapshot = host["snapshot"]
            require(re.fullmatch("[0-9a-f]{64}", snapshot), "missing snapshot")
        elif stage == "retry":
            matrix.check_product(row["product"], "candidate")
            require(row["ok"] is True and row["product"]["pending"] is False
                    and type(row["sequence"]) is int and row["sequence"] == sequence
                    and host["before_boot"] == snapshot, "retry mismatch")


def review(baseline, pin, sequence, folders):
    expected = cases(baseline)
    require(len(expected) == 69 and type(sequence) is int and sequence > 21525, "invalid plan")
    disks, nonces, done = set(), set(), set()
    for folder in folders:
        found = False
        for path in folder.iterdir():
            if path.name in expected:
                found = True
                require(path.name not in done, "duplicate case")
                check(path, baseline, pin, sequence, *expected[path.name], disks, nonces)
                done.add(path.name)
        require(found, "empty batch")
    require(done == set(expected), "incomplete disk matrix")
    return dict(baseline=baseline, sequence=sequence, envelope_sha256=pin, cases=len(done), ok=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=int, choices=cuts.BASELINES)
    parser.add_argument("pin")
    parser.add_argument("sequence", type=int)
    parser.add_argument("folders", nargs="+", type=Path)
    args = parser.parse_args()
    try:
        print(json.dumps(review(**vars(args)), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, AttributeError, RecursionError):
        sys.exit("disk receipts incomplete or inconsistent")
