"""Run a showcase program against the fake lamp, as a developer runs it: python main.py, with LAMP set.

The programs are the showcase's own folders (showcase/<name>/main.py). Every program a test starts must
not have crashed: a traceback in its output fails the test, whatever the test asserted; nor asked a joint
past where it reaches on a product lamp (the kit's warning, "past its reach on this lamp"). The fake lamp
takes a lamp's time, as lm sim does; a test marked ``fast`` has it take none."""

from __future__ import annotations

import os
import re
import signal
import subprocess
import sys
import threading
import time
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).parent))
from fake_lamp import FakeLamp  # noqa: E402

SHOWCASE = Path(__file__).resolve().parent.parent


class Program:
    """A program running against a fake lamp; its output lines are kept as they come."""

    def __init__(self, lamp: FakeLamp, name: str, *args: str, constants: dict[str, str] | None = None,
                 tmp: Path | None = None) -> None:
        source = SHOWCASE / name / "main.py"
        assert source.is_file(), f"no program {source}"
        if constants:  # a copy with shorter times, e.g. {"SETTLE_MIN, FOCUS_MIN, BREAK_MIN": "0.05, 0.15, 0.05"}
            text = source.read_text()
            for left, right in constants.items():
                text, n = re.subn(rf"^{re.escape(left)} = .*$", f"{left} = {right}", text, count=1, flags=re.M)
                assert n == 1, f"no {left} = in {name}"
            assert tmp is not None
            source = tmp / f"{name}.py"
            source.write_text(text)
        env = dict(os.environ, LAMP=lamp.address, PYTHONUNBUFFERED="1")
        self.name = name
        self.lamp = lamp
        self.process = subprocess.Popen([sys.executable, str(source), *args], env=env, stdout=subprocess.PIPE,
                                        stderr=subprocess.STDOUT, text=True)
        self.lines: list[str] = []
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self) -> None:
        for line in self.process.stdout:  # type: ignore[union-attr]
            self.lines.append(line.rstrip("\n"))

    def wait_for(self, ready, timeout: float = 10.0, what: str = "") -> None:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            if ready():
                return
            time.sleep(0.05)
        raise AssertionError(f"timed out waiting for {what or ready}; "
                             f"fake sends (not child delivery): {self.lamp.send_diagnostics()}; output:\n"
                             + "\n".join(self.lines[-30:]))

    def ends(self, timeout: float = 40.0) -> int:
        """Wait for the program to end by itself; its exit code."""
        self.wait_for(lambda: self.process.poll() is not None, timeout=timeout, what=f"{self.name} to end")
        time.sleep(0.2)  # the last lines
        return self.process.returncode

    def alive(self) -> bool:
        return self.process.poll() is None

    def interrupt(self) -> int:
        """Ctrl-C, as a developer stops it: its exit code."""
        self.process.send_signal(signal.SIGINT)
        return self.ends(10)

    def said(self, text: str) -> bool:
        return any(text in line for line in self.lines)

    def crashed(self) -> bool:
        return self.said("Traceback")

    def stop(self) -> None:
        if self.process.poll() is None:
            self.process.terminate()
            try:
                self.process.wait(5)
            except subprocess.TimeoutExpired:
                self.process.kill()


def pytest_configure(config):
    config.addinivalue_line("markers", "fast: the fake lamp's gestures, moves and says take no time")


@pytest.fixture
def fake(request):
    lamp = FakeLamp(fast=request.node.get_closest_marker("fast") is not None)
    yield lamp
    if os.environ.get("LAMP_HOST_WAIT_PROBE") == "1":
        print(f"native-wait-probe: {lamp.send_diagnostics()}")
    lamp.close()
    assert getattr(lamp, "_native_wait_error", None) is None
    assert lamp.violations == []


@pytest.fixture
def run(fake, tmp_path):
    started: list[Program] = []

    def start(name: str, *args: str, constants: dict[str, str] | None = None) -> Program:
        program = Program(fake, name, *args, constants=constants, tmp=tmp_path)
        started.append(program)
        return program

    yield start
    for program in started:
        program.stop()
    for program in started:
        assert not program.crashed(), f"{program.name} crashed:\n" + "\n".join(program.lines[-30:])
        assert not program.said("past its reach"), f"{program.name} asked past a joint's reach:\n" + "\n".join(program.lines)


def calls(lamp: FakeLamp, service: str) -> list:
    return [request for name, request in lamp.calls if name == service]


def published(lamp: FakeLamp, topic: str) -> list:
    return [payload for name, payload in lamp.published if name == topic]


def moves(lamp: FakeLamp, name: str) -> list:
    return [r["move"] for r in calls(lamp, "body/mood") if "move" in r and r["move"]["name"] == name]


def requests(lamp: FakeLamp, name: str) -> list:
    """The whole body/mood requests of a move or gesture of this name, who asks included."""
    return [r for r in calls(lamp, "body/mood") if (r.get("move") or {}).get("name", r.get("gesture")) == name]


def states(lamp: FakeLamp, name: str) -> list[str]:
    return [state for _, gesture, state, _ in lamp.gestures if gesture == name]
