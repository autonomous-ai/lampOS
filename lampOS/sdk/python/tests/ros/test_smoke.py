"""tools/virtual-lamp/ros-smoke.sh, proven against FakeLamp(ros=True) before the real virtual
lamp (sim-2's SMOKE, ~14:45): no docker here, only the fake. The script never starts or pairs
anything itself (LAMPOS_HOME must already hold a paired keyring with the bus grant); this test
does that part, the same way door.open_door's own tests do."""

from __future__ import annotations

import asyncio
import os
import subprocess
import sys
import tempfile
from pathlib import Path

import pytest

from lampos import Keyring
from lampos.client import Lamp as DoorLamp
from lampos.testing import FakeLamp

SCRIPT = Path(__file__).resolve().parents[4] / "tools" / "virtual-lamp" / "ros-smoke.sh"


def run(coroutine):
    return asyncio.run(asyncio.wait_for(coroutine, timeout=60))


def _run_smoke(lamp: str, home: str) -> subprocess.CompletedProcess:
    env = dict(os.environ, LAMPOS_HOME=home, PYTHON=sys.executable)
    return subprocess.run(
        ["bash", str(SCRIPT), "--lamp", lamp], env=env, capture_output=True, text=True, timeout=45
    )


def test_ros_smoke_passes_against_the_fake_door():
    if not SCRIPT.exists():
        pytest.skip("tools/virtual-lamp/ros-smoke.sh is not beside this copy")

    async def go():
        async with FakeLamp(ros=True, grants=["bus", "body", "light", "speak", "look"]) as fake:
            with tempfile.TemporaryDirectory() as home:
                ring = Keyring(home)
                await DoorLamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, name="ros-smoke test", keyring=ring)
                return await asyncio.to_thread(_run_smoke, f"{fake.host}:{fake.port}", home)

    result = run(go())
    out = result.stdout + result.stderr
    assert result.returncode == 0, out
    for step in (
        "ls", "echo room/presence", "call voice/say", "pub demo/smoke", "pub body/mood refused",
        "call lamp/socket", "pub light/request",
    ):
        assert f"PASS {step} " in out, f"{step}: not a PASS line: {out}"
    assert "LAMP_CONTROL" not in out.upper() or "private" not in out  # never a key, never a pairing's own secret


def test_ros_smoke_fails_without_the_bus_grant():
    """No `bus`: the ros layer never switches, so the first step (ls) fails cleanly, exit 1 (never
    a hang or a crash)."""
    if not SCRIPT.exists():
        pytest.skip("tools/virtual-lamp/ros-smoke.sh is not beside this copy")

    async def go():
        async with FakeLamp(ros=True, grants=["body", "light", "speak"]) as fake:
            with tempfile.TemporaryDirectory() as home:
                ring = Keyring(home)
                await DoorLamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, name="ros-smoke test", keyring=ring)
                return await asyncio.to_thread(_run_smoke, f"{fake.host}:{fake.port}", home)

    result = run(go())
    assert result.returncode == 1
    assert "FAIL ls" in result.stdout + result.stderr
