"""``lm sim --background`` and ``lm sim stop``: the simulated lamp in a session of its own, so it
outlives the terminal (or SSH session) that started it.

One at a time per user. The running one holds a lock on a file it was given, so "running" means
that process and no other: a pid left over from before a restart is never signalled."""

from __future__ import annotations

import json
import os
import signal
import subprocess
import sys
import time
from collections.abc import Sequence
from pathlib import Path

try:
    import fcntl
except ImportError:  # Windows
    fcntl = None  # type: ignore[assignment]

START_SECONDS = 15.0
STOP_SECONDS = 10.0


class SimFailed(Exception):
    """Why the background lamp did not start or stop, in words."""


def folder() -> Path:
    """Where its lock, address and log are: yours alone."""
    state = os.environ.get("XDG_STATE_HOME") or str(Path.home() / ".local" / "state")
    return Path(state) / "lampos-kit"


def _lock() -> int | None:
    """The lock taken, as an open file; None while a background lamp holds it."""
    if fcntl is None:
        raise SimFailed("--background needs macOS or Linux: run lm sim in a second terminal")
    folder().mkdir(mode=0o700, parents=True, exist_ok=True)
    held = os.open(folder() / "sim.lock", os.O_RDWR | os.O_CREAT, 0o600)
    try:
        fcntl.flock(held, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        os.close(held)
        return None
    return held


def _said() -> dict | None:
    try:
        said = json.loads((folder() / "sim.json").read_text())
    except (OSError, ValueError):
        return None
    return said if isinstance(said, dict) else None


def start(options: Sequence[str]) -> tuple[dict, bool]:
    """``lm sim`` with ``options``, detached: where it is (``lamp``, ``pid``, ``log``), and
    whether this call started it (False: one was running already, left as it was)."""
    held = _lock()
    if held is None:
        said = _said()
        if said is None:
            raise SimFailed("a background lm sim is starting: try again in a moment")
        return said, False
    log = folder() / "sim.log"
    try:
        (folder() / "sim.json").unlink(missing_ok=True)
        with open(log, "w", encoding="utf-8") as out:
            os.chmod(log, 0o600)
            child = subprocess.Popen(
                [sys.executable, "-m", "lamp", "--json", "sim", *options],
                stdin=subprocess.DEVNULL, stdout=out, stderr=subprocess.STDOUT,
                env={**os.environ, "PYTHONUNBUFFERED": "1"},
                start_new_session=True,  # no hang-up from the terminal reaches it
                pass_fds=(held,),  # it keeps the lock for as long as it lives
            )
        until = time.monotonic() + START_SECONDS
        while True:
            for line in log.read_text(errors="replace").splitlines():
                if line.startswith('{"lamp"'):
                    said = {"lamp": json.loads(line)["lamp"], "pid": child.pid, "log": str(log)}
                    (folder() / "sim.json").write_text(json.dumps(said))
                    return said, True
            if child.poll() is not None or time.monotonic() > until:
                if child.poll() is None:
                    child.kill()
                    child.wait()
                last = log.read_text(errors="replace").strip().splitlines()[-1:]
                raise SimFailed(f"it did not start: {last[0] if last else 'it said nothing'} ({log})")
            time.sleep(0.05)
    finally:
        os.close(held)


def stop() -> str | None:
    """Ends the background lamp, and gives its address; None when none is running."""
    held = _lock()
    if held is not None:
        os.close(held)
        return None
    said = _said()
    if said is None or not isinstance(said.get("pid"), int):
        raise SimFailed(f"a background lm sim runs, but {folder() / 'sim.json'} does not say which process")
    for end in (signal.SIGTERM, signal.SIGKILL):
        try:
            os.killpg(said["pid"], end)  # its own session: its programs go with it
        except ProcessLookupError:
            pass
        until = time.monotonic() + STOP_SECONDS
        while time.monotonic() < until:
            held = _lock()
            if held is not None:
                (folder() / "sim.json").unlink(missing_ok=True)
                os.close(held)
                return str(said.get("lamp"))
            time.sleep(0.05)
    raise SimFailed(f"process {said['pid']} did not end")
