#!/usr/bin/env python3
"""Run one Python program on a fresh pai sim. Use the active interpreter throughout."""

import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import queue
import re
import subprocess
import sys
import threading


@contextmanager
def simulator(drop=False, fast=False):
    command = [sys.executable, "-m", "pai", "sim", "--port", "0", "--json"]
    if fast:
        command.append("--fast")
    if drop:
        command.append("--drop")
    with subprocess.Popen(command, stdout=subprocess.PIPE, text=True) as sim:
        try:
            # Read only our child's first JSON line, even if another sim is running.
            ready = queue.Queue()
            threading.Thread(target=lambda: ready.put(sim.stdout.readline()), daemon=True).start()
            try:
                line = ready.get(timeout=20)
            except queue.Empty:
                raise SystemExit("Timed out starting pai sim") from None
            if not line:
                raise SystemExit("pai sim exited before reporting its address")
            host = json.loads(line).get("robot", "")
            if not re.fullmatch(r"127\.0\.0\.1:[1-9][0-9]{0,4}", host):
                raise SystemExit("Expected a loopback address from pai sim")
            yield host
        finally:
            sim.terminate()
            try:
                sim.wait(timeout=5)
            except subprocess.TimeoutExpired:
                sim.kill()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("program", type=Path, nargs="?", default=Path(__file__).with_name("desk.py"))
    parser.add_argument("--drop", action="store_true", help="simulate a refused gesture")
    parser.add_argument("--fast", action="store_true", help="skip delays and periodic sensors")
    parser.add_argument("--timeout", type=int, default=60, help="program limit in seconds")
    args = parser.parse_args()
    if not args.program.is_file() or args.timeout < 1:
        parser.error("supply an existing Python program and a positive timeout")
    with simulator(args.drop, args.fast) as target:
        print(f"Virtual lamp at {target}", flush=True)
        try:
            result = subprocess.run(
                [sys.executable, str(args.program.resolve())],
                env=dict(os.environ, ROBOT=target),
                timeout=args.timeout,
            )
        except subprocess.TimeoutExpired:
            raise SystemExit(f"Program exceeded {args.timeout} seconds") from None
        sys.exit(result.returncode)
