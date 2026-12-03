"""ros-hello against a fake lamp, two ways, every test once through each:

- "bridge": the kit's plain fake (lampos.ros.testing: its topics and services, a body that plays a gesture or a
  move), no pairing;
- "door": the fake door (lampos.testing.FakeLamp(ros=True)): a pairing with the manifest's grants, the `ros` op,
  then the same kit bridge behind it. The app's own code is the same in both."""

import asyncio
import sys
import threading
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "src"))

import lampos.ros as lamp  # noqa: E402
from lampos import Keyring  # noqa: E402
from lampos.client import Lamp as DoorLamp  # noqa: E402
from lampos.ros import client, door  # noqa: E402
from lampos.ros.testing import FakeBody, FakeRing, lamp_bridge  # noqa: E402
from lampos.testing import FakeLamp  # noqa: E402

from ros_hello import app  # noqa: E402

GRANTS = ["bus", "look", "body", "light", "speak"]  # app.json's


class Fake:
    """A lamp: what the app asked of it, and a way to say what the room does."""

    def __init__(self, bridge) -> None:
        self.bridge = bridge
        self.said: list[dict] = []
        self.asked: list[dict] = []  # body/mood requests: gestures and moves
        bridge.add_topic("room/stood_up", "lamp_msgs/StoodUp", kind="event")
        bridge.remove_service("voice/say")
        bridge.add_service("voice/say", lambda request: self.said.append(request) or {"outcome": "spoken"})
        for service in bridge.services.values():  # note each body/mood request, then let the body play it
            if service["name"] == "body/mood":
                plays = service["handler"]
                service["handler"] = lambda request, plays=plays: self.asked.append(request) or plays(request)

    def present(self, someone: bool, nobody_s: int = 0, by: str = "face") -> None:
        self.bridge.emit("room/presence", {"someone": someone, "nobody_s": nobody_s, "by": by}, keep=True)

    def stood_up(self, sitting_s: int, side: str = "left") -> None:
        self.bridge.emit("room/stood_up", {"sitting_s": sitting_s, "side": side})


@pytest.fixture(params=["bridge", "door"])
def lamp_on(request, tmp_path, monkeypatch):
    """(fake, connect): the fake lamp, and a function that connects the module's default connection to it."""
    if request.param == "bridge":
        bridge = lamp_bridge(fast=True)
        FakeBody(bridge, fast=True)
        FakeRing(bridge)
        yield Fake(bridge), lambda: client.connect("127.0.0.1", bridge.port)
        bridge.close()
        assert bridge.violations == []
        return
    loop = asyncio.new_event_loop()
    threading.Thread(target=loop.run_forever, daemon=True).start()

    def on_loop(coroutine):
        return asyncio.run_coroutine_threadsafe(coroutine, loop).result(20)

    fake_lamp = FakeLamp(ros=True, grants=GRANTS)
    on_loop(fake_lamp.__aenter__())
    keyring = Keyring(str(tmp_path))
    on_loop(DoorLamp.pair(fake_lamp.code, fake_lamp.host, pin=fake_lamp.pin, port=fake_lamp.port, name="test", keyring=keyring))
    bridge = fake_lamp.ros_bridge
    FakeRing(bridge)
    yield Fake(bridge), lambda: door.open_door(None, host=fake_lamp.host, port=fake_lamp.port, keyring=keyring)
    on_loop(fake_lamp.__aexit__(None, None, None))
    loop.call_soon_threadsafe(loop.stop)


@pytest.fixture
def fake(lamp_on):
    return lamp_on[0]


@pytest.fixture
def program(lamp_on):
    """The app's run(), on a thread, on the module's default connection."""
    fake, connect = lamp_on
    lamp._default = connect()
    stop = threading.Event()
    thread = threading.Thread(target=app.run, args=(stop,), kwargs={"goodbye_every_s": 3600}, daemon=True)
    thread.start()
    fake.bridge.wait_for(lambda: {"room/presence", "room/stood_up"} <= set(fake.bridge.subscribed()))
    yield thread
    stop.set()
    thread.join(5)
    lamp.close()
    lamp._default = None
    assert fake.bridge.violations == []
