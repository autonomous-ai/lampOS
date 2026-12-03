"""ros-hello against the kit's fake lamp (lampos.ros.testing): its topics and services, the body playing a
gesture or a move, no pairing. Where the fake door (lampos.testing.FakeLamp(ros=True)) is available the same
tests can run through it; the app's own code does not change."""

import sys
import threading
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "src"))

import lampos.ros as lamp  # noqa: E402
from lampos.ros import client  # noqa: E402
from lampos.ros.testing import FakeBody, FakeRing, lamp_bridge  # noqa: E402

from ros_hello import app  # noqa: E402


class Fake:
    """A lamp: what the app asked of it, and a way to say what the room does."""

    def __init__(self, bridge) -> None:
        self.bridge = bridge
        self.said: list[dict] = []

    def present(self, someone: bool, nobody_s: int = 0, by: str = "face") -> None:
        self.bridge.emit("room/presence", {"someone": someone, "nobody_s": nobody_s, "by": by}, keep=True)

    def stood_up(self, sitting_s: int, side: str = "left") -> None:
        self.bridge.emit("room/stood_up", {"sitting_s": sitting_s, "side": side})


@pytest.fixture
def fake():
    bridge = lamp_bridge(fast=True)
    bridge.record = True
    body = FakeBody(bridge, fast=True)
    FakeRing(bridge)
    bridge.add_topic("room/stood_up", "lamp_msgs/StoodUp", kind="event")
    seen = Fake(bridge)
    seen.body = body
    bridge.remove_service("voice/say")
    bridge.add_service("voice/say", lambda request: seen.said.append(request) or {"outcome": "spoken"})
    yield seen
    bridge.close()


@pytest.fixture
def program(fake):
    """The app's run(), on a thread, connected as a computer would be (the bridge has no pairing)."""
    lamp._default = client.connect("127.0.0.1", fake.bridge.port)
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
