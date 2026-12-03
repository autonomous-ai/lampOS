"""`light/request`: BOTH a service (colour/level/for_ms/pattern, answers {"sent": ...}) and the
one command topic (docs/ros-door.md "One command topic", not a bus topic: a publish is the
claim) — eighth's doc-vs-code (15:11) found the real allow-list has both, which fake3 had
dropped to only the command topic. Listed under `lamp ls`'s services, never its topics. Both
paths refuse with the same logic (private/asleep/pattern) while the lamp is private, the
connection staying open either way."""

from __future__ import annotations

import asyncio
import tempfile
import time

import pytest

from lampos import Keyring
from lampos.client import Lamp as DoorLamp
from lampos.testing import FakeLamp
from lampos.ros import ServiceError, door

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


def test_light_request_is_not_a_listed_topic_but_is_a_listed_service(tmp_path):
    async def go():
        async with FakeLamp(ros=True, grants=["bus", "body", "light"]) as fake:
            ring = await _paired_keyring(fake, tmp_path)
            conn = await asyncio.to_thread(door.open_door, None, host=fake.host, port=fake.port, keyring=ring)
            try:
                assert "light/request" not in {t["topic"] for t in conn.topics()}
                assert "light/request" in conn.services()
            finally:
                await asyncio.to_thread(conn.close)

    run(go())


def test_light_request_service_answers_sent_true():
    async def go():
        async with FakeLamp(ros=True, grants=["bus", "body", "light"]) as fake:
            with tempfile.TemporaryDirectory() as folder:
                ring = await _paired_keyring(fake, folder)
                conn = await asyncio.to_thread(door.open_door, None, host=fake.host, port=fake.port, keyring=ring)
                try:
                    answer = await asyncio.to_thread(
                        conn.call, "light/request", {"light": {"on": True, "colour": "orange", "level": 3}, "for_ms": 5000}
                    )
                    assert answer == {"sent": True}
                    deadline = time.monotonic() + 5
                    drawn = None
                    while time.monotonic() < deadline:
                        drawn = await asyncio.to_thread(conn.latest, "light/drawn", timeout=1)
                        if drawn == {"on": True, "colour": "orange", "level": 3}:
                            break
                        await asyncio.sleep(0.05)
                    assert drawn == {"on": True, "colour": "orange", "level": 3}, drawn
                finally:
                    await asyncio.to_thread(conn.close)

    run(go())


def test_light_request_service_refuses_the_flat_form_as_the_door_does():
    """The door's parser (services.rs `light_op`) takes `light` {on, colour, level}, never a flat
    colour and level: the flat form fails the call with the door's own words (the Reviewer's HOLD on #9546: the fake once took it, so a fake-only run passed a call the lamp
    refuses). An off light and a light with no colour fail the same way; the connection stays."""

    async def go():
        async with FakeLamp(ros=True, grants=["bus", "body", "light"]) as fake:
            with tempfile.TemporaryDirectory() as folder:
                ring = await _paired_keyring(fake, folder)
                conn = await asyncio.to_thread(door.open_door, None, host=fake.host, port=fake.port, keyring=ring)
                try:
                    for request, words in (
                        ({"colour": "warm", "level": 1, "for_ms": 500}, "light is {on, colour, level}"),
                        ({"light": {"on": False, "colour": "warm"}}, "lapses by itself"),
                        ({"light": {"on": True, "level": 2}}, "light.colour is one of the ten colours"),
                    ):
                        with pytest.raises(ServiceError) as failed:
                            await asyncio.to_thread(conn.call, "light/request", request)
                        assert words in str(failed.value), (request, str(failed.value))
                    answer = await asyncio.to_thread(
                        conn.call, "light/request", {"light": {"on": True, "colour": "warm", "level": 1}, "for_ms": 500}
                    )
                    assert answer == {"sent": True}
                finally:
                    await asyncio.to_thread(conn.close)

    run(go())


def test_light_request_service_refused_while_private():
    """The same logic as the claim's publish (private/asleep/pattern): {"sent": false, ...},
    never {"ok": ...} — the door's own wording for this one service, per h1."""

    async def go():
        async with FakeLamp(ros=True, grants=["bus", "body", "light"]) as fake:
            with tempfile.TemporaryDirectory() as folder:
                ring = await _paired_keyring(fake, folder)
                conn = await asyncio.to_thread(door.open_door, None, host=fake.host, port=fake.port, keyring=ring)
                try:
                    fake.state["lamp"]["private"] = True
                    answer = await asyncio.to_thread(conn.call, "light/request", {"light": {"on": True, "colour": "orange", "level": 3}})
                    assert answer["sent"] is False
                    assert "private" in answer.get("why", "")
                    assert isinstance(conn.topics(), list)  # the connection stays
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
                    deadline = time.monotonic() + 5
                    drawn = None
                    while time.monotonic() < deadline:
                        drawn = await asyncio.to_thread(conn.latest, "light/drawn", timeout=1)
                        if drawn == claim["light"]:
                            break
                        await asyncio.sleep(0.05)
                    assert drawn == claim["light"], drawn
                finally:
                    await asyncio.to_thread(conn.close)

    run(go())


def test_an_off_light_gives_the_claim_back_as_the_door_does():
    """The door's claim_to_light gives a claim back when its light is off (as when its time is
    past): the ring shows the person's own light again, never a dark ring held for the claim's time."""

    async def go():
        async with FakeLamp(ros=True, grants=["bus", "body", "light"]) as fake:
            with tempfile.TemporaryDirectory() as folder:
                ring = await _paired_keyring(fake, folder)
                conn = await asyncio.to_thread(door.open_door, None, host=fake.host, port=fake.port, keyring=ring)

                async def drawn_becomes(want: dict) -> None:
                    deadline, drawn = time.monotonic() + 5, None
                    while time.monotonic() < deadline:
                        drawn = await asyncio.to_thread(conn.latest, "light/drawn", timeout=1)
                        if drawn == want:
                            return
                        await asyncio.sleep(0.05)
                    assert drawn == want, drawn

                try:
                    base = dict(fake.state.get("light") or {})
                    claim = _claim(fake)
                    claim["light"] = {"on": True, "colour": "red", "level": 5}
                    assert claim["light"] != base
                    await asyncio.to_thread(conn.publish, "light/request", claim)
                    await drawn_becomes(claim["light"])
                    off = dict(claim, light={"on": False, "colour": "red", "level": 5})
                    await asyncio.to_thread(conn.publish, "light/request", off)
                    await drawn_becomes(base)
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
