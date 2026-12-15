#!/usr/bin/env python3
"""Run the active checkout's offline conversation in a disposable virtual lamp."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
from contextlib import ExitStack

WORKSPACE = Path(__file__).resolve().parents[2]
STEPS = ["call", "tool", "follow-up", "room", "interrupt", "stop", "confirmation", "reminder",
         "name_pause_request"]
MODULE = "second_provider::tests::rebuild_proof"


def artifacts(command, *packages):
    args = ["cargo", command, "--locked", "--message-format=json-render-diagnostics"]
    if command == "test":
        args.extend(["--lib", "--no-run"])
    for package in packages:
        args.extend(["-p", package])
    run = subprocess.run(args, cwd=WORKSPACE, stdout=subprocess.PIPE, text=True, check=True)
    found = {}
    for line in run.stdout.splitlines():
        event = json.loads(line)
        if event.get("reason") == "compiler-artifact" and event.get("executable"):
            found[event["target"]["name"]] = event["executable"]
    return found


def stop(child):
    if child.poll() is None:
        child.terminate()
        try:
            child.wait(timeout=3)
        except subprocess.TimeoutExpired:
            child.kill()
            child.wait()


def ready(child, marker):
    deadline = time.monotonic() + 10
    while not marker.exists():
        if child.poll() is not None or time.monotonic() >= deadline:
            raise RuntimeError(f"{marker} never ready (exit {child.poll()})")
        time.sleep(0.05)


def results(output, expected=STEPS):
    rows = []
    for line in output.splitlines():
        if "PROOF {" in line:
            row = json.loads(line.split("PROOF ", 1)[1])
            rows.append(row["step"])
            print(json.dumps(row, ensure_ascii=False), flush=True)
    if rows != expected:
        raise RuntimeError(f"expected {expected}, observed {rows}")


def run(root, bins, test):
    for name in ("schedule", "actions", "bus", "output-caps"):
        (root / name).mkdir(mode=0o700)
    socket = root / "schedule/call.sock"
    bus = root / "bus"
    # Do not inherit provider settings, owner state or device paths.
    env = dict(PATH=os.environ["PATH"], HOME=str(root), TMPDIR=str(root), PROOF_ROOT=str(root))
    with ExitStack() as stack:
        def launch(args, **settings):
            child = subprocess.Popen(args, cwd=root, env={**env, **settings})
            stack.callback(stop, child)
            return child

        schedule = launch([bins["lamp-schedule"], "serve", "--enable", "--dir",
                           root / "schedule/store", "--socket", socket, "--zone", "UTC",
                           "--bus-root", bus, "--boot-id", "virtual-proof", "--trust-clock"])
        ready(schedule, socket)
        actions = launch([bins["lamp-actions"], "--dir", root / "actions", "--bus-root", bus,
                          "--caps-dir", root / "output-caps"],
                         LAMP_SCHEDULE_TOOLS="on", LAMP_SCHEDULE_SOCKET=str(socket))
        ready(actions, root / "actions/ready")
        for case, expected in (("rebuild_conversation", STEPS[:8]), ("name_pause_request", STEPS[8:])):
            proof = subprocess.run(
                [test, f"{MODULE}::{case}", "--exact", "--ignored", "--nocapture", "--test-threads=1"],
                cwd=root, env=env, stdout=subprocess.PIPE, text=True, timeout=60)
            if proof.returncode:
                print(proof.stdout, file=sys.stderr)
                print(f"FAIL {case}", file=sys.stderr)
                proof.check_returncode()
            results(proof.stdout, expected)
        if any(p.poll() is not None for p in (schedule, actions)):
            raise RuntimeError("a product program exited during the conversation")


def main():
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=WORKSPACE, text=True)
    print(f"Virtual lamp {revision.strip()} | scripted STT, model, TTS and timing", flush=True)
    bins = artifacts("build", "lamp-actions", "lamp-schedule")
    test = artifacts("test", "lamp-voice")["lamp_voice"]
    with tempfile.TemporaryDirectory(prefix="lp-", dir="/tmp") as directory:
        run(Path(directory).resolve(), bins, test)
    print("PASS 9/9")


if __name__ == "__main__":
    main()
