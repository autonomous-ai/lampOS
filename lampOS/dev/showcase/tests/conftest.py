"""Run a team program against the fake lamp, as a developer runs it: python main.py, with LAMP set."""

from __future__ import annotations

import os
import re
import subprocess
import sys
import threading
import time
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).parent))
from fake_lamp import FakeLamp  # noqa: E402

PROGRAMS = Path(__file__).parent.parent / "programs"


class Program:
    """A program running against a fake lamp; its output lines are kept as they come."""

    def __init__(self, lamp: FakeLamp, name: str, *args: str, constants: dict[str, str] | None = None,
                 tmp: Path | None = None) -> None:
        source = PROGRAMS / name / "main.py"
        if constants:  # a copy with shorter times, e.g. {"SETTLE_MIN, FOCUS_MIN, BREAK_MIN, LONG_AWAY_MIN": "..."}
            text = source.read_text()
            for left, right in constants.items():
                text, n = re.subn(rf"^{re.escape(left)} = .*$", f"{left} = {right}", text, count=1, flags=re.M)
                assert n == 1, f"no {left} = in {name}"
            assert tmp is not None
            source = tmp / f"{name}.py"
            source.write_text(text)
        env = dict(os.environ, LAMP=f"127.0.0.1:{lamp.port}", PYTHONUNBUFFERED="1")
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
        raise AssertionError(f"timed out waiting for {what or ready}; output:\n" + "\n".join(self.lines[-30:]))

    def said(self, text: str) -> bool:
        return any(text in line for line in self.lines)

    def stop(self) -> None:
        if self.process.poll() is None:
            self.process.terminate()
            try:
                self.process.wait(5)
            except subprocess.TimeoutExpired:
                self.process.kill()


@pytest.fixture
def fake():
    lamp = FakeLamp()
    yield lamp
    lamp.close()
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


def calls(lamp: FakeLamp, service: str) -> list:
    return [request for name, request in lamp.calls if name == service]


def published(lamp: FakeLamp, topic: str) -> list:
    return [payload for name, payload in lamp.published if name == topic]


def moves(lamp: FakeLamp, name: str) -> list:
    return [r["move"] for r in calls(lamp, "body/mood") if "move" in r and r["move"]["name"] == name]


def states(lamp: FakeLamp, name: str) -> list[str]:
    return [state for _, gesture, state, _ in lamp.gestures if gesture == name]
