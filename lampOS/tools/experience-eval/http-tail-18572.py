#!/usr/bin/env python3
"""Guard the already sealed standalone probe on the promoted dbda control."""

import hashlib
import json
import re
import signal
import socket
import subprocess
import sys
from pathlib import Path

SEQ = 18572
VOICE = "8a4503426fe9485f5347939705f0f36860ccbe61942690cf4a740a35c466e70f"
UPDATE = Path("/var/lib/lampos-update")
CURRENT = Path("/opt/lampOS/voice/current/lamp-voice")
PROC = Path("/proc")
KIT = Path(__file__).resolve().parent
PINS = {
    "lamp-voice": "7a262230dddb233366306bb46791cae81793c1dbc574076e87281f8a96c93c68",
    "http-tail-probe.sh": "e86e2fee1a25ff8577b989aea5cfa050f118a8b10682d33ad8fe9c5099cdec18",
    "http-tail-report.py": "37eddb7b93309bcca22f0c5bffc727aff2bd22882283fe4f000a1b5a28ae84f6",
}


def sha(path):
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for block in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def snapshot():
    if socket.gethostname().split(".")[0] != "lamp-dbda":
        raise ValueError("wrong lamp")
    seq = json.loads((UPDATE / "state.json").read_text())["installed"]["sequence"]
    if seq != SEQ or (UPDATE / "journal.json").exists() or sha(CURRENT) != VOICE:
        raise ValueError("installed release mismatch or update in progress")
    info = subprocess.check_output(
        [
            "systemctl",
            "show",
            "lamp-voice.service",
            "-p",
            "ActiveState",
            "-p",
            "MainPID",
            "-p",
            "InvocationID",
            "-p",
            "NRestarts",
        ],
        text=True,
        timeout=10,
    )
    fields = [line.split("=", 1) for line in info.splitlines()]
    state = dict(fields)
    if len(fields) != 4 or set(state) != {
        "ActiveState",
        "MainPID",
        "InvocationID",
        "NRestarts",
    }:
        raise ValueError("incomplete or duplicate service snapshot")
    if not re.fullmatch(r"[1-9][0-9]*", state["MainPID"]) or not re.fullmatch(
        r"[0-9]+", state["NRestarts"]
    ):
        raise ValueError("invalid PID or restart evidence")
    pid = int(state["MainPID"])
    inv = state["InvocationID"]
    if (
        state["ActiveState"] != "active"
        or pid <= 1
        or not re.fullmatch(r"[0-9a-f]{32}", inv)
        or int(inv, 16) == 0
        or sha(PROC / str(pid) / "exe") != VOICE
    ):
        raise ValueError("running release mismatch")
    state["NRestarts"] = int(state["NRestarts"])
    return {"sequence": seq, "voice_sha256": VOICE, **state}


def run(config, out):
    before = snapshot()
    if out.exists() or any(sha(KIT / name) != pin for name, pin in PINS.items()):
        raise ValueError("existing output or kit hash mismatch")
    print(json.dumps({"guard_before": before}), flush=True)
    try:
        code = subprocess.run(
            ["sh", str(KIT / "http-tail-probe.sh"), config, str(out)], check=False
        ).returncode
    finally:
        try:
            after = snapshot()
            same = before == after
            print(json.dumps({"guard_after": after, "matched": same}), flush=True)
        except (OSError, ValueError, KeyError, subprocess.SubprocessError) as e:
            same = False
            print(
                json.dumps({"guard_after": "failed", "exception": type(e).__name__}),
                flush=True,
            )
    return code if code else (0 if same else 1)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit("http-tail-18572.py SECOND_CONFIG NEW_RESULT_DIR")
    for sig in (signal.SIGHUP, signal.SIGTERM):
        signal.signal(sig, lambda num, _frame: sys.exit(128 + num))
    sys.exit(run(sys.argv[1], Path(sys.argv[2])))
