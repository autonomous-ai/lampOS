"""The module is the lamp: lamp.connect() makes the default connection, which
lamp.listen(), lamp.call() and the module's other functions use."""

from __future__ import annotations

import pytest

import lamp
from lamp.testing import PRESENCE, FakeAgent, lamp_bridge


def test_the_module_functions_use_the_first_connection(bridge):
    first = lamp.connect("127.0.0.1", bridge.port)
    assert lamp.topics() == first.topics()
    assert lamp.services() == first.services()
    with lamp.listen("room/presence", timeout=3) as presence:
        assert next(presence) == PRESENCE
    assert lamp.latest("air/state") == {"co2_ppm": 612}
    lamp.publish("my/topic", {"x": 1})
    assert lamp.call("voice/say", {"text": "Hello"}) == {"outcome": "spoken"}
    assert lamp.think_fast("A warm one-line hello") == "This is a stand-in answer: no model runs on the simulated lamp."
    got = []
    with lamp.subscribe("voice/heard", got.append):
        bridge.wait_for(lambda: "voice/heard" in bridge.subscribed())
        bridge.emit("voice/heard", {"text": "hey lamp"})
        bridge.wait_for(lambda: got)
    bridge.wait_for(lambda: bridge.published == [("my/topic", {"x": 1})])
    lamp.close()
    assert first.closed


def test_a_second_lamp_is_its_own_connection_and_leaves_the_default(bridge):
    second_bridge = lamp_bridge(fast=True)
    try:
        first = lamp.connect("127.0.0.1", bridge.port)
        other = lamp.connect("127.0.0.1", second_bridge.port)
        assert other is not first
        assert other.call("voice/say", {"text": "Hi from the other"}) == {"outcome": "spoken"}
        assert lamp.call("voice/say", {"text": "Hi"}) == {"outcome": "spoken"}
        assert bridge.calls == [("voice/say", {"text": "Hi"})]
        assert second_bridge.calls == [("voice/say", {"text": "Hi from the other"})]
        lamp.close()  # the default closes; the next connect is the new default
        assert first.closed and not other.closed
        third = lamp.connect("127.0.0.1", bridge.port)
        assert lamp.topics() == third.topics()
        other.close()
    finally:
        second_bridge.close()
    assert second_bridge.violations == []


def test_think_slow_through_the_module(bridge):
    FakeAgent(bridge)
    lamp.connect("127.0.0.1", bridge.port)
    steps = []
    assert lamp.think_slow("Check tomorrow's weather", on_step=steps.append, timeout=5)
    assert [step["n"] for step in steps] == [1, 2]


def test_with_no_connection_the_module_says_how_to_make_one():
    for call in (lamp.topics, lamp.services, lambda: lamp.call("voice/say", {"text": "Hi"})):
        with pytest.raises(lamp.NotConnected, match=r'call lamp.connect\("lamp-xxxx.local"\) first'):
            call()
    lamp.close()  # nothing to close: no error


def test_connect_with_no_host_reads_LAMP(bridge, monkeypatch):
    monkeypatch.delenv("LAMP", raising=False)
    with pytest.raises(lamp.NotConnected, match="set LAMP=lamp-xxxx.local"):
        lamp.connect()
    monkeypatch.setenv("LAMP", f"ws://127.0.0.1:{bridge.port}")
    with lamp.connect() as connection:
        assert connection.url == f"ws://127.0.0.1:{bridge.port}"
        assert lamp.call("voice/say", {"text": "Hello"}) == {"outcome": "spoken"}



def test_each_function_of_the_module_says_what_it_does():
    # The Reviewer-lead's and Fifth's P3 on #9506 at be7f5445a1: lamp.gesture and lamp.flush,
    # newer than the loop that copies the methods' words, had none (their __doc__ None).
    for name in lamp.__all__:
        function = getattr(lamp, name)
        if callable(function) and not isinstance(function, type):
            assert function.__doc__, name
    for name in ("gesture", "flush", "features"):
        assert getattr(lamp, name).__doc__ == getattr(lamp.Lamp, name).__doc__
