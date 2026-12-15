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


# #10529. Keep each pass condition visible even if its assertion fails.
CHECKS = dict([
    ("slow_answer", "A slow answer gives exactly one wait cue at 1.5 s and none after the answer begins."),
    ("failed_tool", "A tool that fails says so once and no second confirmation follows."),
    ("memory_round_trip", "A save asked aloud is kept, recalled later and forgotten only after a clear yes."),
    ("reminder_after_pause", "13a. A reminder due during speech waits for one second of quiet and is said once."),
    ("skill_quiet", "13b. An optional skill line waits through speech, 15 s of quiet and the 60 s hold after a conversation."),
    ("cut_history", "An interrupted answer stops within the turn and the next answer knows where it was cut."),
    ("head_touch", "A stroke gives a pat reply without sleep and a stationary 3 s hold gives sleep."),
])


def check(test, case, root, env):
    proof = subprocess.run(
        [test, case, "--exact", "--ignored", "--nocapture", "--test-threads=1"],
        cwd=root, env=env, stdout=subprocess.PIPE, text=True, timeout=60)
    if proof.returncode or "1 passed;" not in proof.stdout:
        print(proof.stdout, file=sys.stderr)
        raise RuntimeError(f"{case} did not pass exactly once (exit {proof.returncode})")
    return proof.stdout


def run(root, bins, tests):
    for name in ("schedule", "actions", "bus", "output-caps", "memory"):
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
        voice = tests["lamp_voice"]
        failures = []
        for case, expected in [("rebuild_conversation", STEPS[:8]), ("name_pause_request", STEPS[8:]),
                               *((name, [name]) for name in CHECKS)]:
            try:
                if case in CHECKS:
                    print(f"{case} | {CHECKS[case]}", flush=True)
                if case == "memory_round_trip":
                    mem = root / "memory"
                    memory = launch([bins["lamp-memory"], "--memory-days", "--dir", mem / "store",
                                     "--socket", mem / "m.sock"])
                    ready(memory, mem / "ready")
                    check(voice, "second_provider::tests::person_scope_seen::memory_round_trip", root, env)
                    if memory.poll() is not None:
                        raise RuntimeError("Memory exited during the check")
                    output = 'PROOF ' + json.dumps(dict(step=case, input="save, recall, no, yes",
                        outcome="one item forgotten", reason="recalled blue, retained after no, gone after yes"))
                elif case == "reminder_after_pause":
                    check(voice, "coordinator::tests::reminders::reminder_after_pause", root, env)
                    output = 'PROOF ' + json.dumps(dict(step=case, input="13a reminder during speech",
                        outcome="said once", reason="one second of quiet, audio retired, one completion"))
                elif case == "skill_quiet":
                    check(voice, "coordinator::tests::say::skill_quiet", root, env)
                    output = 'PROOF ' + json.dumps(dict(step=case, input="13b optional skill during speech",
                        outcome="held", reason="no start before 15 s quiet or 60 s after conversation"))
                elif case == "head_touch":
                    check(voice, "hand_controls::tests::touch_input", root, env)
                    output = check(tests["lamp_skills"], "head_pat_reply", root, env)
                else:
                    output = check(voice, f"{MODULE}::{case}", root, env)
                results(output, expected)
            except (RuntimeError, subprocess.TimeoutExpired, ValueError, KeyError) as error:
                print(f"FAIL {case} | {error}", file=sys.stderr, flush=True)
                failures.append(case)
        if failures:
            raise RuntimeError("Failed checks: " + ", ".join(failures))
        if any(p.poll() is not None for p in (schedule, actions)):
            raise RuntimeError("a product program exited during the conversation")


def main():
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=WORKSPACE, text=True)
    print(f"Virtual lamp {revision.strip()} | scripted STT, model, TTS and timing", flush=True)
    bins = artifacts("build", "lamp-actions", "lamp-schedule", "lamp-memory")
    tests = artifacts("test", "lamp-voice", "lamp-skills")
    with tempfile.TemporaryDirectory(prefix="lp-", dir="/tmp") as directory:
        run(Path(directory).resolve(), bins, tests)
    print("PASS 15/15 (13a and 13b passed)")


if __name__ == "__main__":
    main()
