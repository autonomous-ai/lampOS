"""The status lamp against the fake lamp: what each word asks of the lamp."""

from __future__ import annotations

import asyncio
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))

from lampos import Keyring, Lamp
from lampos.testing import FakeLamp

import status_lamp


def run(coroutine):
    return asyncio.run(asyncio.wait_for(coroutine, 30))


async def connected(fake: FakeLamp, folder: Path) -> Lamp:
    keyring = Keyring(folder)
    await Lamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, keyring=keyring)
    return await Lamp.connect(keyring=keyring)


async def settle():
    await asyncio.sleep(status_lamp.POLL_S * 3)


def test_each_word_shows_its_light(tmp_path):
    async def go():
        status = tmp_path / "status"
        async with FakeLamp(grants=("body", "light", "look")) as fake:
            async with await connected(fake, tmp_path / "home") as lamp:
                stop = asyncio.Event()
                watching = asyncio.create_task(status_lamp.watch(lamp, status, stop=stop))
                await settle()
                assert fake.asked("light") == []  # no file: idle, nothing asked

                status_lamp.write_state(status, "thinking")
                await settle()
                ask = fake.asked("light")[-1]
                assert (ask["colour"], ask["pattern"]) == ("blue", "breathe")
                assert fake.asked("look") == []

                status_lamp.write_state(status, "needs-you")
                await settle()
                assert len(fake.asked("look")) >= 1  # one glance toward the person
                ask = fake.asked("light")[-1]
                assert ask["colour"] == "yellow" and not ask.get("pattern")
                glances = len(fake.asked("look"))
                await asyncio.sleep(1)
                assert len(fake.asked("look")) == glances  # not repeated while the light holds

                status_lamp.write_state(status, "done")
                await settle()
                ask = fake.asked("light")[-1]
                assert ask["colour"] == "green" and ask["for_ms"] == status_lamp.DONE_SHOWS_S * 1000

                stop.set()
                await watching

    run(go())


def test_idle_stops_asking(tmp_path):
    async def go():
        status = tmp_path / "status"
        async with FakeLamp(grants=("body", "light", "look")) as fake:
            async with await connected(fake, tmp_path / "home") as lamp:
                lamp.limits["hold_max_ms"] = 1000
                stop = asyncio.Event()
                watching = asyncio.create_task(status_lamp.watch(lamp, status, stop=stop))
                status_lamp.write_state(status, "thinking")
                await asyncio.sleep(1.5)
                assert len(fake.asked("light")) >= 2  # renewed before it ran out
                status_lamp.write_state(status, "idle")
                await settle()
                asks = len(fake.asked("light"))
                await asyncio.sleep(1.5)
                assert len(fake.asked("light")) == asks
                assert fake.asked("stop")  # the light was given back, not left to run out
                stop.set()
                await watching

    run(go())


def test_a_refused_look_or_light_is_said_not_raised(tmp_path):
    async def go():
        status = tmp_path / "status"
        said = []
        async with FakeLamp(grants=("body", "light", "look"), refuses={"look": "test", "light": "test"}) as fake:
            async with await connected(fake, tmp_path / "home") as lamp:
                stop = asyncio.Event()
                watching = asyncio.create_task(status_lamp.watch(lamp, status, say=said.append, stop=stop))
                status_lamp.write_state(status, "needs-you")
                await settle()
                assert any("said no" in line for line in said), said
                status_lamp.write_state(status, "banana")
                await settle()
                assert any("banana" in line for line in said)
                stop.set()
                await watching

    run(go())


def test_no_face_in_view_falls_back_to_straight_ahead(tmp_path):
    async def go():
        status = tmp_path / "status"
        async with FakeLamp(grants=("body", "light", "look")) as fake:
            async with await connected(fake, tmp_path / "home") as lamp:
                real_look = lamp.look
                seen = []

                async def look(at=None, **kwargs):
                    seen.append(at)
                    if at == "face":
                        return {"how": "dropped", "why": "no face in view"}
                    return await real_look(at, **kwargs)

                lamp.look = look
                stop = asyncio.Event()
                watching = asyncio.create_task(status_lamp.watch(lamp, status, stop=stop))
                status_lamp.write_state(status, "needs-you")
                await settle()
                assert seen == ["face", "ahead"], seen
                stop.set()
                await watching

    run(go())
