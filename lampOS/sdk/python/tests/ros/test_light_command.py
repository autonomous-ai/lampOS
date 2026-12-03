"""`light/request`, the one command topic (docs/ros-door.md "One command topic", not a bus
topic, never listed by `lamp ls`): a publish on it is turned into the fake's own light claim,
refused with a status frame (never just recorded) while the lamp is private, the connection
staying open either way."""

from __future__ import annotations

import asyncio
import tempfile
import time

import pytest

from lampos import Keyring
from lampos.client import Lamp as DoorLamp
from lampos.testing import FakeLamp
from lampos.ros import door

_REAL_OPEN_DOOR = door.open_door  # captured before conftest's autouse fixture ever monkeypatches it


@pytest.fixture(autouse=True)
def _real_door(monkeypatch):
    monkeypatch.setattr(door, "open_door", _REAL_OPEN_DOOR)


def run(coroutine):
    return asyncio.run(asyncio.wait_for(coroutine, timeout=20))


async def _paired_keyring(fake: FakeLamp, folder) -> Keyring:
    ring = Keyring(str(folder))
    await DoorLamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, name="test laptop", keyring=ring)
    return ring


def _claim(fake: FakeLamp) -> dict:
    # `until_us` is on the lamp's own clock (`fake.clock`, `time.monotonic`): a fixed huge number
    # can be smaller than it already (the RC2 auditor's catch), so this is always "now + 30 s".
    until_us = int((fake.clock() + 30) * 1_000_000)
    return {
        "claim": {"source": "skill:test", "priority": "skill", "clock_id": "boot-1", "until_us": until_us},
        "light": {"on": True, "colour": "orange", "level": 3},
    }


def test_light_request_is_not_a_listed_topic(tmp_path):
    async def go():
        async with FakeLamp(ros=True, grants=["bus", "body", "light"]) as fake:
            ring = await _paired_keyring(fake, tmp_path)
            conn = await asyncio.to_thread(door.open_door, None, host=fake.host, port=fake.port, keyring=ring)
            try:
                assert "light/request" not in {t["topic"] for t in conn.topics()}
            finally:
                await asyncio.to_thread(conn.close)

    run(go())


def test_light_request_claim_shows_on_light_drawn():
    async def go():
        async with FakeLamp(ros=True, grants=["bus", "body", "light"]) as fake:
            with tempfile.TemporaryDirectory() as folder:
                ring = await _paired_keyring(fake, folder)
                conn = await asyncio.to_thread(door.open_door, None, host=fake.host, port=fake.port, keyring=ring)
                try:
                    claim = _claim(fake)
                    await asyncio.to_thread(conn.publish, "light/request", claim)
                    await asyncio.to_thread(conn.flush, timeout=3)
                    for _ in range(50):
                        drawn = await asyncio.to_thread(conn.latest, "light/drawn", timeout=1)
                        if drawn == claim["light"]:
                            break
                        await asyncio.sleep(0.05)
                    assert drawn == claim["light"], drawn
                finally:
                    await asyncio.to_thread(conn.close)

    run(go())


def test_light_request_is_refused_while_private_and_the_connection_stays():
    async def go():
        async with FakeLamp(ros=True, grants=["bus", "body", "light"]) as fake:
            with tempfile.TemporaryDirectory() as folder:
                ring = await _paired_keyring(fake, folder)
                conn = await asyncio.to_thread(door.open_door, None, host=fake.host, port=fake.port, keyring=ring)
                try:
                    fake.state["lamp"]["private"] = True
                    sent_at = time.monotonic()
                    await asyncio.to_thread(conn.publish, "light/request", _claim(fake))
                    await asyncio.to_thread(conn.flush, timeout=3)
                    refused = []
                    deadline = time.monotonic() + 2
                    while time.monotonic() < deadline and not refused:
                        refused = [text for text in conn._said_since(sent_at) if "private" in text]
                        await asyncio.sleep(0.02)
                    assert refused, "no status frame refusing the claim while private"
                    # The connection stays: another op still works.
                    assert isinstance(conn.topics(), list)
                finally:
                    await asyncio.to_thread(conn.close)

    run(go())
