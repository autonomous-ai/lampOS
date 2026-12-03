"""examples/ros_latency.py on the fake door: the SHAPE of its table only (the numbers of a fake mean nothing)."""

from __future__ import annotations

import asyncio
import importlib.util
import json
import threading
import time
from pathlib import Path

import pytest

from lampos import Keyring
from lampos.client import Lamp as DoorLamp
from lampos.ros import door
from lampos.testing import FakeLamp

_REAL_OPEN_DOOR = door.open_door  # before the package conftest's autouse fixture sends it to the plain fake

EXAMPLE = Path(__file__).resolve().parents[2] / "examples" / "ros_latency.py"


@pytest.fixture(autouse=True)
def _real_door(monkeypatch):
    """conftest.py sends `door.open_door` to the kit's plain fake (no pairing); the probe is a paired computer."""
    monkeypatch.setattr(door, "open_door", _REAL_OPEN_DOOR)


@pytest.fixture
def probe():
    spec = importlib.util.spec_from_file_location("ros_latency", EXAMPLE)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


@pytest.fixture
def paired(tmp_path, monkeypatch):
    """A fake door (ROS layer on, grants bus, look, light, speak, agent), paired in a LAMPOS_HOME of its own, whose presence is
    said five times a second."""
    loop = asyncio.new_event_loop()
    threading.Thread(target=loop.run_forever, daemon=True).start()

    def on_loop(coroutine):
        return asyncio.run_coroutine_threadsafe(coroutine, loop).result(30)

    fake = FakeLamp(ros=True, grants=["bus", "look", "light", "speak", "agent"])
    on_loop(fake.__aenter__())
    home = tmp_path / "home"
    home.mkdir()
    on_loop(DoorLamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, name="probe", keyring=Keyring(str(home))))
    monkeypatch.setenv("LAMPOS_HOME", str(home))
    monkeypatch.delenv("LAMP", raising=False)
    stop = threading.Event()

    def presence():
        while not stop.wait(0.2):
            fake.ros_bridge.emit("room/presence", {"someone": True, "nobody_s": 0, "by": "face"}, keep=True)

    threading.Thread(target=presence, daemon=True).start()
    yield fake
    stop.set()
    on_loop(fake.__aexit__(None, None, None))
    loop.call_soon_threadsafe(loop.stop)


# The probe's default service is light/request (the real door's quietest). banana's fake no longer has it as a service
# (only as the command topic, which the allow-list's [[service]] row says is both), so the tests time think/fast.
SERVICE = ("--service", "think/fast", "--request", '{"prompt": "Say hello."}')


def run(probe, *argv):
    lines: list[str] = []
    code = probe.main(list(argv), out=lines.append)
    return code, "\n".join(lines)


def test_the_table_has_the_metrics_and_min_median_max(probe, paired):
    code, text = run(probe, "--runs", "2", "--window", "0.8", *SERVICE)
    assert code == 0, text
    lines = text.splitlines()
    assert lines[0].split()[:5] == ["metric", "n", "min", "median", "max"]
    # The fake door sometimes leaves a hello unanswered when one pairing opens two connections (a run then fails
    # after 5 s and says so on stderr: 2 in 40 here); the table's shape is what is tested, from the runs that gave one.
    assert lines[-1] in ("2 of 2 runs gave a number", "1 of 2 runs gave a number"), lines[-1]
    rows = {line.split()[0]: line.split() for line in lines[1:-1]}
    for name in ("connect", "first_msg", "gap_max", "service", "readback", "rate_hz"):
        assert name in rows, text
        n, low, median, high = int(rows[name][1]), *(float(x) for x in rows[name][2:5])
        assert 1 <= n <= 2 and 0 <= low <= median <= high, rows[name]
    assert "say" not in rows  # the lamp speaks only when asked


def test_json_table_and_speak(probe, paired):
    code, text = run(probe, "--runs", "1", "--window", "0.6", "--speak", "--json", *SERVICE)
    assert code == 0, text
    data = json.loads(text)
    assert data["runs"] == 1 and data["ok"] in (0, 1)
    if data["ok"] == 0:
        pytest.skip("the fake door left a hello unanswered (known, rare)")
    assert {entry["metric"] for entry in data["table"]} >= {"connect", "first_msg", "service", "readback", "say"}
    for entry in data["table"]:
        assert set(entry) == {"metric", "n", "min", "median", "max"}


def test_nothing_to_connect_to_is_exit_1(probe, tmp_path, monkeypatch):
    monkeypatch.setenv("LAMPOS_HOME", str(tmp_path / "nobody"))
    monkeypatch.delenv("LAMP", raising=False)
    code, text = run(probe, "--runs", "3", "--window", "0.2")
    assert code == 1 and "0 of 3" in text
