"""Run the camera and microphone row twice during a staffed real-lamp booking."""
from __future__ import annotations

import argparse
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import pai
import run

ROW = next(p for p in run.PROGRAMS if p.id == "py07")
JOINTS = {"base_yaw", "shoulder", "elbow", "head_roll", "head_pitch"}


def state(address):
    with pai.connect(address, timeout=5) as lamp:
        volume = lamp.latest("speaker/volume", timeout=3)
        privacy = lamp.latest("voice/privacy", timeout=3)
        if (lamp.latest("voice/mute", timeout=3).get("muted") is not False
                or privacy.get("permitted") is not True or privacy.get("physical_muted") is True
                or volume.get("muted") is not False or not 0 < volume["volume"] <= 100):
            raise ValueError("inputs or speaker unavailable")
        light = lamp.latest("light/state", timeout=3)
        return volume["volume"], light["on"], light["colour"], light["level"]


def checked(row):
    # Reject extra fields, including program output, and unexpected string data.
    end = row["end"]
    joints, light = end["joints"], end["light"]
    if (set(row) != {"program", "source", "exit", "actions", "end"}
            or row["program"] != "py07" or row["source"] != run.digest(ROW)
            or row["exit"] != 0 or row["actions"] != []
            or set(end) != {"joints", "light"} or set(joints) != JOINTS
            or not all(type(v) in (float, int) and math.isfinite(v) for v in joints.values())
            or set(light) != {"on", "colour", "level"} or light["on"] is not True
            or light["colour"] != "warm" or type(light["level"]) is not int):
        raise ValueError("unexpected py07 recording")
    return row


def capture(address, folder):
    folder.mkdir(mode=0o700)  # A new directory only. Never overwrite real/ or a prior pair.
    before = state(address)
    pair = []
    for label in ("first", "second"):
        if state(address) != before or run.asked_to_sit(address):
            raise ValueError("check the lamp before recording")
        with tempfile.TemporaryDirectory() as scratch:
            result = subprocess.run(
                [sys.executable, str(run.HERE / "run.py"), "--lamp", address, "--real", scratch, "py07"],
                stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
            )
            if state(address) != before:
                raise ValueError("check mute, volume and light before releasing the lock")
            if result.returncode or result.stderr:
                raise ValueError("recording failed or reported a setup warning")
            row = checked(json.loads((Path(scratch) / "py07.json").read_text()))
        pair.append(row)
        (folder / label).mkdir()
        (folder / label / "py07.json").write_text(json.dumps(row, indent=1) + "\n")
    if run.compare(pair[1], pair[0]):
        raise ValueError("recordings differ")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--locked-clear-standing", action="store_true", required=True,
                        help="lock held, person present, space clear, height 100%%, inputs open")
    parser.add_argument("folder", type=Path, help="new private output directory")
    args = parser.parse_args()
    try:
        capture(os.environ["ROBOT"], args.folder)
    except Exception:
        # Device errors can include addresses. No tracebacks or captured output in the report.
        print("py07 incomplete. Check the lamp and its settings. Do not use a partial pair.", file=sys.stderr)
        return 1
    print(f"py07 steady, source {run.digest(ROW)}. Review both files before updating the reference.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
