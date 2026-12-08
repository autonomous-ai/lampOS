#!/usr/bin/env python3
"""Desk Mac controller. Stage first as in README. No SSH or sound in --plan."""

import argparse
import io
import json
import os
import random
import re
import select
import signal
import subprocess as sp
import sys
import time
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
SSH = [
    "ssh",
    "-T",
    "-oBatchMode=yes",
    "-oConnectTimeout=5",
    "-oServerAliveInterval=3",
    "-oServerAliveCountMax=2",
    "lamp-dbda",
]
BOARD = "sudo -n /usr/bin/python3 -Es /var/lib/lamp-row-9216/board.py "
CAPTURE = "sudo -n /usr/bin/python3 -Es /var/lib/lamp-row-9216/capture.py"
END = 1796804520
ARMS = ("off", "on", "on", "off")


def schedule():
    keys = list(json.loads((HERE / "cases.json").read_text()))
    rng = random.Random(9216)
    halves = []
    for h in range(2):
        entries = keys + [keys[(i + 5 * h) % len(keys)] for i in range(10)]
        rng.shuffle(entries)
        halves.append([(25 * h + i + 1, key) for i, key in enumerate(entries)])
    return list(zip(ARMS, (halves[0], halves[0], halves[1], halves[1])))


def board(action):
    out = sp.check_output(SSH + [BOARD + action], timeout=90, text=True)
    return json.loads(out) if out.strip() else None


def one(key, output, level, arm, invocation, pair):
    if (
        arm not in ARMS
        or not re.fullmatch(r"[0-9a-f]{32}", invocation)
        or not key.replace("-", "").isalnum()
        or pair not in range(1, 51)
    ):
        raise ValueError("invalid play identity")
    with sp.Popen(
        SSH + [f"{CAPTURE} {arm} {invocation} {pair} {key}"], stdout=sp.PIPE
    ) as capture:
        try:
            if (
                not select.select([capture.stdout], [], [], 15)[0]
                or capture.stdout.readline() != b"READY\n"
            ):
                raise RuntimeError("lamp declined play")
            with sp.Popen(
                [
                    "/usr/bin/afplay",
                    "-v",
                    str(level),
                    str(HERE / "clips" / (key + ".wav")),
                ]
            ) as play:
                try:
                    limit = time.monotonic() + 11
                    while play.poll() is None:
                        if capture.poll() is not None or time.monotonic() > limit:
                            raise RuntimeError("capture or playback interrupted")
                        time.sleep(0.10)
                    if play.returncode:
                        raise RuntimeError("play failed")
                finally:
                    if play.poll() is None:
                        play.kill()
            data, _ = capture.communicate(timeout=28)
            if capture.returncode or len(data) > 12 * 1024 * 1024:
                raise RuntimeError("capture incomplete")
            with zipfile.ZipFile(io.BytesIO(data)) as z:
                if z.testzip() is not None or "counts.json" not in z.namelist():
                    raise RuntimeError("invalid capture")
            temp = output.with_suffix(".part")
            temp.write_bytes(data)
            temp.replace(output)
        finally:
            if capture.poll() is None:
                capture.kill()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--plan", action="store_true")
    parser.add_argument("--out", type=Path)
    parser.add_argument("--level", type=float)
    parser.add_argument("--holder-confirmed-empty-and-quiet", action="store_true")
    args = parser.parse_args()
    if args.plan:
        print(json.dumps(schedule()))
        return
    if not (
        args.out
        and args.level
        and 0 < args.level <= 1
        and args.holder_confirmed_empty_and_quiet
    ):
        parser.error("supply private --out, calibrated --level and holder confirmation")
    sp.run(
        ["shasum", "-a", "256", "-c", "SHA256SUMS"],
        cwd=HERE,
        stdout=sp.DEVNULL,
        check=True,
    )
    if (
        not (Path(os.environ.get("ANSWER_VENV", "")) / "bin/python").is_file()
        or not os.environ.get("ANSWER_MODEL")
        or not Path(os.environ["ANSWER_MODEL"]).is_dir()
    ):
        parser.error("install the pinned scorer and local word model before collecting")
    os.umask(0o077)
    args.out.mkdir(mode=0o700, parents=True, exist_ok=False)
    plan = schedule()
    (args.out / "schedule.json").write_text(json.dumps(plan))
    (args.out / "level.json").write_text(json.dumps(args.level))
    with (args.out / "events.jsonl").open("x", buffering=1) as events:

        def log(**data):
            events.write(json.dumps(data) + "\n")

        # The board's timer also restores if SSH disappears mid-install.
        # Never undo another session if install failed its ownership preflight.
        board("install")
        try:
            for index, (arm, plays) in enumerate(plan):
                identity = board(arm)
                log(block=index, arm=arm, identity=identity)
                for pair, key in plays:
                    if time.time() + 60 >= END:
                        return
                    # A full product follow-up window with no new playback. Check
                    # continuous resting on the lamp across this interval, too.
                    sp.run(SSH + [BOARD + "settle"], check=True, timeout=65)
                    log(block=index, pair=pair, key=key, attempted=True)
                    one(
                        key,
                        args.out / f"{arm}-{pair:02d}.zip",
                        args.level,
                        arm,
                        identity["invocation"],
                        pair,
                    )
                    log(block=index, pair=pair, completed=True)
        finally:
            log(restore=board("restore"))


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    main()
