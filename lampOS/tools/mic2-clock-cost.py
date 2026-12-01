#!/usr/bin/env python3
"""Run the pinned, isolated mic2 benchmark. No unit changes or installation."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

def main():
    if len(sys.argv) != 3:
        raise SystemExit("usage: mic2-clock-cost.py LAMP_VOICE SHA256")
    binary = Path(sys.argv[1]).resolve(strict=True)
    with binary.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    if digest != sys.argv[2]:
        raise SystemExit("artifact SHA-256 mismatch")
    replay = subprocess.check_output([str(binary), "bench-mic2-clock", "replay"], timeout=30)
    for row in json.loads(replay):
        print(json.dumps({"replay": 1, **row}), flush=True)
    arms = {"off": [], "on": []}
    for switch in ("off", "on", "on", "off"):
        env = dict(os.environ, LAMP_SECOND_PREPARED_SEEN=switch)
        arm = subprocess.run([str(binary), "bench-mic2-clock", "500"],
                             env=env, capture_output=True, timeout=20)
        if arm.returncode:
            print(json.dumps({"completed_arms": sum(map(len, arms.values())),
                              "exit_status": arm.returncode}))
            return 2
        row = json.loads(arm.stdout)
        if row["blocks"] != 500:
            raise ValueError("incomplete arm")
        print(json.dumps({"enabled": int(switch == "on"), **row}), flush=True)
        arms[switch].append(row)
    def per_block(rows):
        return sum(r["cpu_ns"] for r in rows) / sum(r["blocks"] for r in rows)
    delta = per_block(arms["on"]) - per_block(arms["off"])
    stamped = sum(row["stamped"] for row in arms["on"])
    print(json.dumps({"added_cpu_ns_per_block": round(delta),
                      "budget_ns_per_10ms_block": 100_000,
                      "stamped_on": stamped}))
    return 0 if stamped and delta < 100_000 else 3

if __name__ == "__main__":
    sys.exit(main())
