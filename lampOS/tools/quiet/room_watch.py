"""Read-only lamp side of the no-name leg. Only status and totals leave the lamp."""

import json
import os
import re
import select
import socket
import subprocess
import sys
import threading
import time
from pathlib import Path


def send_status(text):
    # Keep concurrent heartbeat and verdict lines intact even on unbuffered SSH.
    data = (text + "\n").encode()
    if os.write(1, data) != len(data):
        os._exit(1)


class Invalid(Exception):
    pass


def require(ok, reason):
    if not ok:
        raise Invalid(reason)


def latest(topic):
    raw = (Path("/run/lampos-bus") / topic / "latest").read_bytes()
    header, body = raw.split(b"\n", 1)
    return json.loads(header), json.loads(body)


def guard(previous):
    header, view = latest("humans/faces/tracked")
    require(view["faces"] == [], "face")
    require(0 <= time.time() * 1000 - header["at_unix_ms"] < 2000, "eyes-stale")
    boot, seq = header["boot"], header["seq"]
    if previous:
        require(previous[0] == boot and seq - previous[1] in (0, 1), "eyes-gap")
    before = time.monotonic_ns() // 1000
    _, lease = latest("voice/privacy")
    require(lease["physical_muted"] is False, "slide-closed-or-unknown")
    require(lease["permitted"] is True, "muted-or-denied")
    now = time.monotonic_ns() // 1000
    observed, expires = lease["observed_us"], lease["expires_at_us"]
    require(
        type(observed) is int
        and type(expires) is int
        and 0 < observed <= now
        and 0 < expires - observed <= 50000,
        "privacy-invalid",
    )
    # Distinguish expiry during the local read from an already expired lease.
    # Both stop immediately. Never retry a missed permit or extend its lifetime.
    require(before < expires, "privacy-stale")
    require(now < expires, "privacy-expired-during-read")
    return boot, seq


def identity(build):
    state = json.loads(Path("/var/lib/lampos-update/state.json").read_text())[
        "installed"
    ]
    require(str(state["sequence"]) == build, "wrong-build")
    ids = [state["commit"]]
    for part in ("name", "voice", "ears"):
        unit = "lamp-" + part
        info = subprocess.check_output(
            ["systemctl", "show", unit, "-p", "InvocationID,ActiveState,MainPID"],
            text=True,
            timeout=5,
        )
        data = dict(line.split("=", 1) for line in info.splitlines())
        require(data["ActiveState"] == "active" and data["InvocationID"], "inactive")
        require(
            os.path.samefile(
                "/proc/" + data["MainPID"] + "/exe",
                f"/opt/lampOS/{part}/current/{unit}",
            ),
            "wrong-binary",
        )
        ids.append(data["InvocationID"])
    return ids


class Counts:
    def __init__(self):
        self.hits = self.minutes = 0
        self.played = set()
        self.audio = set()
        self.beat = None

    def add(self, at, msg):
        if msg.startswith("lamp-name: last minute:"):
            steps = int(re.search(r" steps=(\d+)", msg)[1])
            lost = int(re.search(r" sound_lost=(\d+)", msg)[1])
            require(steps > 0 and lost == 0, "sound-gap")
            require(self.beat is None or at - self.beat <= 70, "detector-gap")
            self.beat = at
            self.minutes += 1
        elif msg.startswith("lamp-name: heard its name:"):
            score = float(
                re.match(r"lamp-name: heard its name: score=(\d+\.\d+) ", msg)[1]
            )
            self.hits += score >= 0.9
        match = re.match(r"lamp-voice(?: second| provider)?: request (\d+)(.*)$", msg)
        if match:
            request, rest = match.groups()
            if rest.startswith(": its answer is played: ") or re.fullmatch(
                r": (?:said by a called name held with the look|after a called name held "
                r"with the look, within the call's carry): the call's line, let out "
                r"\(LAMP_NAME_ALONE_LOOKS\)",
                rest,
            ):
                self.played.add(request)
            if re.match(
                r" piece \d+ handed to the speaker: [1-9]\d* ms of audio$"
                r"| first answer audio \d+ ms(?: after the words were heard)?(?:$|: its fixed line, )",
                rest,
            ):
                self.audio.add(request)

    def result(self, start, end):
        require(
            1800 <= end - start <= 1815
            and self.minutes >= 29
            and self.beat is not None
            and self.beat >= end,
            "incomplete",
        )
        return {
            "hearings": self.hits,
            "hearings_per_hour": 2 * self.hits,
            "played": len(self.played),
            "played_per_hour": 2 * len(self.played),
            "audio_requests": len(self.audio),
            "minutes_seen": self.minutes,
            "passed": not (self.hits or self.played or self.audio),
        }


def journal(cursor):
    args = [
        "journalctl",
        "-q",
        "-b",
        "-u",
        "lamp-name",
        "-u",
        "lamp-voice",
        "--no-pager",
        "-o",
        "json",
        "--cursor=" + cursor if cursor else "--since=-90s",
    ]
    lines = subprocess.check_output(args, timeout=8).splitlines()
    if cursor:
        require(lines and json.loads(lines.pop(0))["__CURSOR"] == cursor, "journal-gap")
    return [json.loads(line) for line in lines]


def collect(build):
    original = identity(build)
    rows = journal(None)
    start = time.monotonic()
    counts = Counts()
    for row in rows:
        at = int(row["__MONOTONIC_TIMESTAMP"]) / 1e6
        if start - at <= 70:
            counts.add(at, row["MESSAGE"])
    require(
        counts.beat is not None and not (counts.hits or counts.played or counts.audio),
        "detector-stale-or-busy",
    )
    counts.minutes = 0
    cursor = rows[-1]["__CURSOR"]
    send_status("ready")
    finished = None
    while True:
        readable = select.select([sys.stdin], [], [], 15 if finished is None else 5)[0]
        now = time.monotonic()
        if finished is None:
            require(now - start <= 1815, "timeout")
        if readable:
            require(
                finished is None and sys.stdin.readline() == "done\n", "interrupted"
            )
            # Receipt follows afplay exit, including SSH and startup skew.
            finished = now
        for row in journal(cursor):
            cursor = row["__CURSOR"]
            at = int(row["__MONOTONIC_TIMESTAMP"]) / 1e6
            if at < start:
                continue
            msg = row["MESSAGE"]
            if (
                finished is None
                or at < finished
                or msg.startswith("lamp-voice")
                and at <= finished + 10
            ):
                counts.add(at, msg)
            elif msg.startswith("lamp-name: last minute:") and counts.beat < finished:
                # This reports loss for the preceding minute, including the
                # final playback samples. Ignore post-playback hearings.
                counts.add(at, msg)
        if finished is not None:
            require(now - finished <= 80, "missing-final-report")
            if now - finished >= 10 and counts.beat >= finished:
                require(identity(build) == original, "service-changed")
                return counts.result(start, finished)


def protective_watch():
    previous = None
    since = last = time.monotonic()
    try:
        while True:
            previous = guard(previous)
            now = time.monotonic()
            if now - last >= 0.2:
                send_status("watch")
                last = now
            if now - since >= 900 and not clear.is_set():
                clear.set()
            time.sleep(0.02)
    except Exception as error:  # noqa: BLE001 - stop on any fault without exporting journal or bus data.
        send_status(str(error) if isinstance(error, Invalid) else "guard-unavailable")
        os._exit(1)


if __name__ == "__main__":
    try:
        require(socket.gethostname().split(".")[0] == sys.argv[1], "wrong-host")
        clear = threading.Event()
        threading.Thread(target=protective_watch, daemon=True).start()
        while not clear.wait(0.5):
            if select.select([sys.stdin], [], [], 0)[0]:
                raise Invalid("interrupted")
        report = collect(sys.argv[2])
        send_status(json.dumps(report))
        os._exit(0)
    except Exception as error:  # noqa: BLE001 - stop on any fault without exporting journal or bus data.
        send_status(
            str(error) if isinstance(error, Invalid) else "evidence-unavailable"
        )
        sys.exit(1)
