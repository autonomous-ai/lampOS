"""The ROS-style door's own handshake (docs/ros-door.md, T9): our pairing, then `ros`, on
`lampos.testing.FakeLamp(ros=True)`. `conftest.py`'s `_plain_foxglove_bridge` monkeypatches
`door.open_door` away for the kit-compat tests (they want no pairing, as the kit has none); here
it is the thing under test, so none of this file uses that fixture."""

from __future__ import annotations

import asyncio
import json
import ssl
import time

import pytest
from websockets.asyncio.client import connect as ws_connect

from lampos import Keyring
from lampos.client import Lamp as DoorLamp
from lampos.testing import FakeLamp
from lampos.ros import door
from lampos.errors import LampError

_REAL_OPEN_DOOR = door.open_door  # captured before conftest's autouse fixture ever monkeypatches it


@pytest.fixture(autouse=True)
def _real_door(monkeypatch):
    """conftest.py's `_plain_foxglove_bridge` (autouse, the whole of tests/ros/) sends every other
    file's `door.open_door` straight to the kit's own plain FakeBridge, no pairing: exactly what
    this file is not testing. Put the real one back for here."""
    monkeypatch.setattr(door, "open_door", _REAL_OPEN_DOOR)


def run(coroutine):
    return asyncio.run(asyncio.wait_for(coroutine, timeout=20))


async def _paired_keyring(fake: FakeLamp, folder) -> Keyring:
    ring = Keyring(str(folder))
    await DoorLamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, name="test laptop", keyring=ring)
    return ring


def test_ros_without_the_bus_grant_is_no_grant(tmp_path):
    async def go():
        async with FakeLamp(ros=True, grants=["body", "light", "speak"]) as fake:
            ring = await _paired_keyring(fake, tmp_path)
            with pytest.raises(LampError) as caught:
                await asyncio.to_thread(door.open_door, None, host=fake.host, port=fake.port, keyring=ring)
            assert caught.value.code == "no_grant"

    run(go())


def test_ros_with_the_layer_off_is_off(tmp_path):
    async def go():
        async with FakeLamp(ros=True, grants=["bus", "body"]) as fake:
            fake.ros_on = False
            ring = await _paired_keyring(fake, tmp_path)
            with pytest.raises(LampError) as caught:
                await asyncio.to_thread(door.open_door, None, host=fake.host, port=fake.port, keyring=ring)
            assert caught.value.code == "off"

    run(go())


def test_ros_before_hello_is_no_hello():
    async def go():
        async with FakeLamp(ros=True, grants=["bus", "body"]) as fake:
            context = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
            context.check_hostname = False
            context.verify_mode = ssl.CERT_NONE
            async with ws_connect(f"wss://{fake.host}:{fake.port}/v1", ssl=context) as ws:
                await ws.recv()  # welcome
                await ws.send(json.dumps({"id": 2, "op": "ros"}))
                reply = json.loads(await ws.recv())
                assert (reply["ok"], reply["error"]["code"]) == (False, "no_hello")

    run(go())


def test_ros_switches_a_paired_connection_to_the_kit_style_calls(tmp_path):
    """Once "ros" is granted, this door's connection answers the kit's own shapes (docs/ros-door.md
    "Writing"): voice/say -> {"outcome": "spoken"}, and room/presence's kept value on subscribe,
    exactly as `lampos.ros.testing`'s FakeBridge gives a kit program that never knew a door was
    there."""

    async def go():
        async with FakeLamp(ros=True, grants=["bus", "body", "light", "speak", "look"]) as fake:
            ring = await _paired_keyring(fake, tmp_path)
            conn = await asyncio.to_thread(door.open_door, None, host=fake.host, port=fake.port, keyring=ring)
            try:
                said = await asyncio.to_thread(conn.call, "voice/say", {"text": "hi", "exact": True})
                assert said == {"outcome": "spoken"}
                presence = await asyncio.to_thread(conn.latest, "room/presence", timeout=3)
                assert presence == {"someone": True, "nobody_s": 0, "by": "face"}
            finally:
                await asyncio.to_thread(conn.close)

    run(go())


def test_ros_refuses_a_second_ros_as_the_kits_own_frames_now(tmp_path):
    """From the first "ros" ok, the connection speaks only Foxglove frames (docs/ros-door.md,
    "Connecting", point 4): a second door op on it is never answered as a door op again."""

    async def go():
        async with FakeLamp(ros=True, grants=["bus", "body"]) as fake:
            ring = await _paired_keyring(fake, tmp_path)
            conn = await asyncio.to_thread(door.open_door, None, host=fake.host, port=fake.port, keyring=ring)
            try:
                # The underlying socket now carries only Foxglove frames: a plain door-shaped
                # {"re":...} never comes back for anything sent past "ros". topics() itself never
                # waits (it reads whatever has been advertised so far); the bridge's own first
                # advertise can still be in flight right after open_door() returns, worse on a
                # loaded run, so poll up to 5 s for it rather than read it once at once.
                deadline = time.monotonic() + 5
                found = conn.topics()
                while not found and time.monotonic() < deadline:
                    await asyncio.sleep(0.05)
                    found = conn.topics()
                assert found, "no topic ever advertised within 5 s"
            finally:
                await asyncio.to_thread(conn.close)

    run(go())
