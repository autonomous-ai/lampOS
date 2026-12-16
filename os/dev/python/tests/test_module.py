"""The module is the robot: pai.connect() makes the default connection, which
pai.listen(), pai.call() and the module's other functions use."""

from __future__ import annotations

import pytest

import pai
from pai.testing import PRESENCE, FakeAgent, lamp_bridge


def test_the_module_functions_use_the_first_connection(bridge):
    first = pai.connect("127.0.0.1", bridge.port)
    assert pai.topics() == first.topics()
    assert pai.services() == first.services()
    with pai.listen("room/presence", timeout=3) as presence:
        assert next(presence) == PRESENCE
    assert pai.latest("air/state") == {"co2_ppm": 612}
    pai.publish("my/topic", {"x": 1})
    assert pai.call("voice/say", {"text": "Hello"}) == {"outcome": "spoken"}
    assert pai.think_fast("A warm one-line hello") == "This is a stand-in answer: no model runs on the simulated robot."
    got = []
    with pai.subscribe("voice/heard", got.append):
        bridge.wait_for(lambda: "voice/heard" in bridge.subscribed())
        bridge.emit("voice/heard", {"text": "hey lamp"})
        bridge.wait_for(lambda: got)
    bridge.wait_for(lambda: bridge.published == [("my/topic", {"x": 1})])
    pai.close()
    assert first.closed


def test_a_second_lamp_is_its_own_connection_and_leaves_the_default(bridge):
    second_bridge = lamp_bridge(fast=True)
    try:
        first = pai.connect("127.0.0.1", bridge.port)
        other = pai.connect("127.0.0.1", second_bridge.port)
        assert other is not first
        assert other.call("voice/say", {"text": "Hi from the other"}) == {"outcome": "spoken"}
        assert pai.call("voice/say", {"text": "Hi"}) == {"outcome": "spoken"}
        assert bridge.calls == [("voice/say", {"text": "Hi"})]
        assert second_bridge.calls == [("voice/say", {"text": "Hi from the other"})]
        pai.close()  # the default closes; the next connect is the new default
        assert first.closed and not other.closed
        third = pai.connect("127.0.0.1", bridge.port)
        assert pai.topics() == third.topics()
        other.close()
    finally:
        second_bridge.close()
    assert second_bridge.violations == []


def test_think_slow_through_the_module(bridge):
    FakeAgent(bridge)
    pai.connect("127.0.0.1", bridge.port)
    steps = []
    assert pai.think_slow("Check tomorrow's weather", on_step=steps.append, timeout=5)
    assert [step["n"] for step in steps] == [1, 2]


def test_with_no_connection_the_module_says_how_to_make_one():
    for call in (pai.topics, pai.services, lambda: pai.call("voice/say", {"text": "Hi"})):
        with pytest.raises(pai.NotConnected, match=r'call pai.connect\("lamp-xxxx.local"\) first'):
            call()
    pai.close()  # nothing to close: no error


def test_connect_with_no_host_reads_LAMP(bridge, monkeypatch):
    monkeypatch.delenv("ROBOT", raising=False)
    with pytest.raises(pai.NotConnected, match="set ROBOT=lamp-xxxx.local"):
        pai.connect()
    monkeypatch.setenv("ROBOT", f"ws://127.0.0.1:{bridge.port}")
    with pai.connect() as connection:
        assert connection.url == f"ws://127.0.0.1:{bridge.port}"
        assert pai.call("voice/say", {"text": "Hello"}) == {"outcome": "spoken"}



def test_each_function_of_the_module_says_what_it_does():
    # The Reviewer-lead's and Fifth's P3 on #9506 at be7f5445a1: pai.gesture and pai.flush,
    # newer than the loop that copies the methods' words, had none (their __doc__ None).
    for name in pai.__all__:
        function = getattr(pai, name)
        if callable(function) and not isinstance(function, type):
            assert function.__doc__, name
    for name in ("gesture", "flush", "features"):
        assert getattr(pai, name).__doc__ == getattr(pai.Lamp, name).__doc__
