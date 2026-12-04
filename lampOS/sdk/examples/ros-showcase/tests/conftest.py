"""Run a showcase program against the fake lamp, as a developer runs it: python main.py, with LAMP set.

The programs are the showcase's own folders (showcase/<name>/main.py). Every program a test starts must
not have crashed: a traceback in its output fails the test, whatever the test asserted; nor asked a joint
past where it reaches on a product lamp (the kit's warning, "past its reach on this lamp"). The fake lamp
takes a lamp's time, as lm sim does; a test marked ``fast`` has it take none."""

from __future__ import annotations

import asyncio
import json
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
import lampos.testing as door_testing  # noqa: E402
from fake_lamp import FakeLamp  # noqa: E402
from lampos import Keyring  # noqa: E402
from lampos.client import Lamp as PairingLamp  # noqa: E402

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
        # No LAMP: `lamp.connect()` takes the one pairing in LAMPOS_HOME (the fake door's, paired by `door` below).
        env = {k: v for k, v in os.environ.items() if k != "LAMP"}
        env.update(LAMPOS_HOME=str(lamp.home), PYTHONUNBUFFERED="1")
        self.name = name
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
    config.addinivalue_line("markers", "no_sound: paired without the `sound` grant (no ears/* topics listed)")


GRANTS = ["bus", "look", "hear", "body", "light", "speak", "air", "sound", "agent"]  # what the programs' topics and services need


@pytest.fixture
def fake(request, tmp_path, monkeypatch):
    """The showcase's fake lamp (fake_lamp.py, a kit FakeBridge with the lamp's topics and a body that keeps the
    rules) behind the fake door: lampos.testing.FakeLamp(ros=True) is paired from a keyring in ``fake.home``, and
    proxies every `ros` connection to this bridge (lampos.testing's own `_ros_fake_bridge` is swapped for it)."""
    lamp = FakeLamp(fast=request.node.get_closest_marker("fast") is not None)
    loop = asyncio.new_event_loop()
    threading.Thread(target=loop.run_forever, daemon=True).start()

    def on_loop(coroutine):
        return asyncio.run_coroutine_threadsafe(coroutine, loop).result(30)

    monkeypatch.setattr(door_testing, "_ros_fake_bridge", lambda fake=None: lamp)
    no_sound = request.node.get_closest_marker("no_sound") is not None
    doors = door_testing.FakeLamp(ros=True, grants=[g for g in GRANTS if not (no_sound and g == "sound")])
    # The door turns a publish on light/request into its own light call, never passing it to the bridge:
    # keep each claim here too, so a test reads what a program asked (published(fake, "light/request")).
    claim = doors._ros_light_claim

    async def claimed(ws, payload):
        lamp.published.append(("light/request", json.loads(payload)))
        await claim(ws, payload)

    doors._ros_light_claim = claimed
    on_loop(doors.__aenter__())
    lamp.home = tmp_path / "lampos-home"
    lamp.home.mkdir()
    monkeypatch.setenv("LAMPOS_HOME", str(lamp.home))  # a test's own lamp.connect() takes the pairing too
    monkeypatch.delenv("LAMP", raising=False)
    on_loop(PairingLamp.pair(doors.code, doors.host, pin=doors.pin, port=doors.port, name="showcase", keyring=Keyring(str(lamp.home))))
    yield lamp
    lamp.close()  # first: the programs' ends, then the door
    on_loop(doors.__aexit__(None, None, None))
    loop.call_soon_threadsafe(loop.stop)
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
