#!/usr/bin/env python3
"""One bounded private recording. Stdout is a ready line then a ZIP for the desk Mac."""

import io
import json
import os
import re
import shutil
import signal
import subprocess as sp
import sys
import tempfile
import time
import zipfile
from pathlib import Path

import board

TOPICS = (
    "mic1/audio",
    "voice/turn",
    "voice/heard",
    "voice/said",
    "voice/timing",
    "voice/playout",
    "voice/exchange",
)
BUS_HASH = "ed8de75d091dffb32e2a95047d8b1b6fe6abe66aa6da29a15ec5faaf1b38ea22"


def journal(invocation, since, lower):
    raw = sp.check_output(
        [
            "journalctl",
            "--quiet",
            "--no-pager",
            "-o",
            "json",
            "--since",
            "@" + str(since),
            "_SYSTEMD_INVOCATION_ID=" + invocation,
        ],
        timeout=8,
    )
    found = {}
    for line in raw.splitlines():
        event = json.loads(line)
        if int(event["__MONOTONIC_TIMESTAMP"]) < lower:
            continue
        match = re.search(
            r"lamp-voice second: request (\d+): (.+)", event.get("MESSAGE", "")
        )
        if not match:
            continue
        request, msg = match.groups()
        attempt = re.fullmatch(r"chat attempt=(\d+) origin=([a-z_]+) model=\S+", msg)
        kept = re.fullmatch(r"tools: .* prepared=([yn])", msg)
        if attempt or kept:
            row = found.setdefault(request, {"attempts": {}, "kept": None})
            if attempt:
                row["attempts"][attempt[1]] = attempt[2]
            if kept:
                row["kept"] = kept[1] == "y"
    return found


def main():
    state = json.loads(board.STATE.read_text())
    ident = board.check(state)
    board.require(
        board.latest("voice/state", 3).get("state") == "resting", "lamp is busy"
    )
    arm, invocation, pair, key = sys.argv[1:]
    board.require(
        arm == state["arm"]
        and invocation == ident["invocation"]
        and re.fullmatch(r"[0-9a-f]{32}", invocation)
        and pair.isdecimal()
        and 1 <= int(pair) <= 50
        and re.fullmatch(r"A[0-9]+(?:-(?:transfer-)?[0-9]+)?", key),
        "shot or arm mismatch",
    )
    binding = {
        "arm": arm,
        "invocation": invocation,
        "pair": int(pair),
        "key": key,
        "voice": ident["voice"],
    }
    bus = next(
        (
            Path(s)
            for s in (
                shutil.which("lamp-bus"),
                "/opt/lampOS/bus/current/lamp-bus",
                "/usr/local/bin/lamp-bus",
            )
            if s and Path(s).is_file() and board.sha(Path(s)) == BUS_HASH
        ),
        None,
    )
    board.require(bus is not None, "release lamp-bus missing")
    board.require(shutil.disk_usage(board.WORK).free > 64 * 1024 * 1024, "low RAM disk")
    since, lower = int(time.time()), time.monotonic_ns() // 1000
    with tempfile.TemporaryDirectory(prefix="mic-", dir=board.WORK) as work:
        path = Path(work)
        log = path / "recorder.log"
        with (
            log.open("wb") as diagnostics,
            sp.Popen(
                [
                    str(bus),
                    "record",
                    work,
                    *TOPICS,
                    "--seconds",
                    "20",
                    "--max-mb",
                    "12",
                ],
                stdout=sp.DEVNULL,
                stderr=diagnostics,
            ) as recorder,
        ):
            try:
                deadline = time.monotonic() + 5
                mic = path / "mic1_audio.jsonl"
                while not (mic.is_file() and mic.stat().st_size > 24000):
                    board.require(
                        recorder.poll() is None and time.monotonic() < deadline,
                        "room microphone unavailable",
                    )
                    board.empty_room()
                    time.sleep(0.1)
                board.require(
                    board.latest("voice/state", 3)["state"] == "resting",
                    "busy before play",
                )
                print("READY", flush=True)
                deadline = time.monotonic() + 23
                while recorder.poll() is None:
                    board.require(
                        time.monotonic() < deadline and time.time() < board.END,
                        "capture deadline",
                    )
                    board.empty_room()
                    time.sleep(0.25)
                board.require(recorder.returncode == 0, "recorder failed")
            finally:
                if recorder.poll() is None:
                    recorder.kill()
        clean = set()
        for line in log.read_text().splitlines():
            found = re.fullmatch(
                r"lamp-bus: record: [0-9]+ of (\S+) in .+, 0 missed", line
            )
            if found:
                clean.add(found[1])
        board.check(state)
        output = io.BytesIO()
        with zipfile.ZipFile(output, "w", zipfile.ZIP_DEFLATED, compresslevel=1) as z:
            z.writestr("binding.json", json.dumps(binding))
            z.writestr("coverage.json", json.dumps({"complete": clean == set(TOPICS)}))
            for topic in TOPICS:
                name = topic.replace("/", "_") + ".jsonl"
                z.write(path / name, name)
            z.writestr(
                "counts.json", json.dumps(journal(state["invocation"], since, lower))
            )
        sys.stdout.buffer.write(output.getvalue())


if __name__ == "__main__":
    os.umask(0o077)
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    signal.signal(signal.SIGHUP, lambda *_: sys.exit(129))
    main()
