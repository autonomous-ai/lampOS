"""``pai sim --background``, ``status`` and ``stop``: the simulated robot in a session of its own, so
it outlives the terminal (or SSH session) that started it; and a note of each one running in a
terminal, so ``pai sim status`` names those and ``pai sim stop`` ends them too.

One in the background per user. A running one holds a lock on a file it was given, so "running" means
that process and no other: a pid left over from before a restart is never signalled."""

from __future__ import annotations

import contextlib
import json
import os
import signal
import subprocess
import sys
import time
from collections.abc import Iterator, Sequence
from pathlib import Path

try:
    import fcntl
except ImportError:  # Windows
    import msvcrt
    fcntl = None  # type: ignore[assignment]

START_SECONDS = 15.0
STOP_SECONDS = 10.0


class SimFailed(Exception):
    """Why the background lamp did not start or stop, in words."""


class StartFailed(SimFailed):
    """Keep the original message for JSON and the log path for the terminal."""

    def __init__(self, reason: str, log: Path):
        super().__init__(f"it did not start: {reason} ({log})")
        self.log = log


def folder() -> Path:
    """Where its lock, address and log are: yours alone."""
    state = os.environ.get("XDG_STATE_HOME") or str(Path.home() / ".local" / "state")
    return Path(state) / "physical-ai"


def _exclusive(held: int) -> None:
    if fcntl is not None:
        fcntl.flock(held, fcntl.LOCK_EX | fcntl.LOCK_NB)
        return
    # Windows byte locks also deny reads. Lock past the JSON and rewind for the writer.
    os.lseek(held, 65536, os.SEEK_SET)
    try:
        msvcrt.locking(held, msvcrt.LK_NBLCK, 1)
    except PermissionError as error:
        raise BlockingIOError from error
    finally:
        os.lseek(held, 0, os.SEEK_SET)


def _lock(name: str = "sim.lock") -> int | None:
    """The lock taken, as an open file; None while a background lamp holds it."""
    folder().mkdir(mode=0o700, parents=True, exist_ok=True)
    held = os.open(folder() / name, os.O_RDWR | os.O_CREAT, 0o600)
    try:
        _exclusive(held)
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
    """``pai sim`` with ``options``, detached: where it is (``lamp``, ``pid``, ``log``), and
    whether this call started it (False: one was running already, left as it was)."""
    if os.name != "nt":
        return _start(options)
    # A Windows child takes its own lock. Serialize starters until it reports ready.
    starter = _lock("start.lock")
    if starter is None:
        raise SimFailed("a background pai sim is starting: try again in a moment")
    try:
        return _start(options)
    finally:
        os.close(starter)


def _start(options: Sequence[str]) -> tuple[dict, bool]:
    held = _lock()
    if held is None:
        said = _said()
        if said is None:
            raise SimFailed("a background pai sim is starting: try again in a moment")
        return said, False
    log = folder() / "sim.log"
    try:
        (folder() / "sim.json").unlink(missing_ok=True)
        with open(log, "w", encoding="utf-8") as out:
            os.chmod(log, 0o600)
            if os.name == "nt":
                os.close(held)
                held = None
                detached = {"creationflags": subprocess.DETACHED_PROCESS | subprocess.CREATE_NEW_PROCESS_GROUP}
            else:
                detached = {"start_new_session": True, "pass_fds": (held,)}
            child = subprocess.Popen(
                [sys.executable, "-m", "pai", "--json", "sim", *options],
                stdin=subprocess.DEVNULL, stdout=out, stderr=subprocess.STDOUT,
                env={**os.environ, "PYTHONUNBUFFERED": "1", "LAMP_SIM_BACKGROUND": "1"},
                **detached,
            )
        until = time.monotonic() + START_SECONDS
        while True:
            for line in log.read_text(errors="replace").splitlines():
                if line.startswith('{"robot"'):
                    ready = json.loads(line)
                    said = {"robot": ready["robot"], "pid": ready.get("pid", child.pid), "log": str(log)}
                    (folder() / "sim.json").write_text(json.dumps(said))
                    return said, True
            if child.poll() is not None or time.monotonic() > until:
                if child.poll() is None:
                    child.kill()
                    child.wait()
                last = log.read_text(errors="replace").strip().splitlines()[-1:]
                raise StartFailed(last[0] if last else "it said nothing", log)
            time.sleep(0.05)
    finally:
        if held is not None:
            os.close(held)


@contextlib.contextmanager
def session(lamp: str) -> Iterator[Path | None]:
    """Windows has no Unix process groups. Let the simulator close its own bridge on stop."""
    background = os.environ.get("LAMP_SIM_BACKGROUND")
    stop = folder() / f"{os.getpid()}.stop" if os.name == "nt" else None
    if stop is not None:
        stop.unlink(missing_ok=True)
    held = None
    if background and os.name == "nt":
        held = _lock()
        if held is None:
            raise SimFailed("a background pai sim is already running")
    try:
        with contextlib.nullcontext() if background else foreground(lamp):
            yield stop
    finally:
        if held is not None:
            os.close(held)
        if stop is not None:
            stop.unlink(missing_ok=True)


@contextlib.contextmanager
def foreground(lamp: str) -> Iterator[None]:
    """Notes a simulated robot running in this terminal, for as long as it does: a file of its own,
    locked by this process. Nothing is noted where it cannot be, and the robot runs all the same."""
    note, held = folder() / "foreground" / f"{os.getpid()}.json", None
    with contextlib.suppress(OSError):
        note.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        held = os.open(note, os.O_RDWR | os.O_CREAT, 0o600)
        _exclusive(held)
        os.ftruncate(held, 0)
        os.write(held, json.dumps({"robot": lamp, "pid": os.getpid()}).encode())
    try:
        yield
    finally:
        if held is not None:
            os.close(held)
            with contextlib.suppress(PermissionError):
                note.unlink(missing_ok=True)


def _running(note: Path) -> bool:
    """Whether the process that wrote it still holds it."""
    try:
        held = os.open(note, os.O_RDWR)
    except OSError:
        return False
    try:
        _exclusive(held)
    except BlockingIOError:
        return True
    finally:
        os.close(held)
    return False


def _in_terminals() -> list[tuple[Path, dict]]:
    found = []
    for note in sorted((folder() / "foreground").glob("*.json")):
        if not _running(note):
            note.unlink(missing_ok=True)  # left by one that was killed
            continue
        with contextlib.suppress(OSError, ValueError):
            said = json.loads(note.read_text())
            if isinstance(said, dict) and isinstance(said.get("pid"), int) and isinstance(said.get("robot"), str):
                found.append((note, said))
    return found


def running(port: int | None = None) -> list[dict]:
    """Live simulators, oldest registration first. Each note is written once at startup."""
    found = []
    held = _lock()
    if held is not None:
        os.close(held)
    else:
        said = _said()
        if said is None:
            raise SimFailed("a background pai sim is starting: try again in a moment")
        found.append((folder() / "sim.json", str(said.get("robot")), "background"))
    found.extend((note, said["robot"], "terminal") for note, said in _in_terminals())
    live = []
    for note, robot, where in found:
        if port is None or robot.endswith(f":{port}"):
            with contextlib.suppress(FileNotFoundError):  # stopped since the lock check
                live.append((note.stat().st_mtime_ns, {"robot": robot, "where": where}))
    return [row for _, row in sorted(live, key=lambda pair: pair[0])]


def stop(port: int | None = None) -> str | None:
    """Ends the background lamp, else the one running in a terminal, and gives its address; None
    when none is running. ``port`` names which, when there are several."""
    held = _lock()
    if held is not None:
        os.close(held)
    else:
        said = _said()
        if said is None or not isinstance(said.get("pid"), int):
            raise SimFailed(f"a background pai sim runs, but {folder() / 'sim.json'} does not say which process")
        if port is None or said.get("robot", "").endswith(f":{port}"):
            if os.name == "nt":
                return _stop_windows(said, folder() / "sim.lock")
            return _stop_background(said)
    running = [(note, said) for note, said in _in_terminals()
               if port is None or said["robot"].endswith(f":{port}")]
    if not running:
        return None
    if len(running) > 1:
        where = ", ".join(said["robot"] for _, said in running)
        raise SimFailed(f"{len(running)} simulated robots run in terminals ({where}): pai sim stop --port N ends one")
    note, said = running[0]
    if os.name == "nt":
        return _stop_windows(said, note)
    for end in (signal.SIGTERM, signal.SIGKILL):
        with contextlib.suppress(ProcessLookupError):
            os.kill(said["pid"], end)  # it alone: its group is the terminal's job
        until = time.monotonic() + STOP_SECONDS
        while time.monotonic() < until:
            if not _running(note):
                note.unlink(missing_ok=True)
                return said["robot"]
            time.sleep(0.05)
    raise SimFailed(f"process {said['pid']} did not end")


def _stop_background(said: dict) -> str:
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
                return str(said.get("robot"))
            time.sleep(0.05)
    raise SimFailed(f"process {said['pid']} did not end")


def _stop_windows(said: dict, note: Path) -> str:
    # Never send a signal to a PID from disk. A stale note cannot terminate another program.
    (folder() / f"{said['pid']}.stop").touch()
    until = time.monotonic() + STOP_SECONDS
    while time.monotonic() < until:
        if not _running(note):
            return said["robot"]
        time.sleep(0.05)
    raise SimFailed(f"process {said['pid']} did not end")
