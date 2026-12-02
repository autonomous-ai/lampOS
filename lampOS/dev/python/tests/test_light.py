"""lamp.light(): the ring's light asked for on light/request with a claim on the lamp's own clock
(read from expression/state), renewed while held, and given back by release() or its with block."""

from __future__ import annotations

import re
import time

import pytest
from conftest import FakeBody

import lamp


def asked(bridge) -> list[dict]:
    return [payload for topic, payload in bridge.published if topic == "light/request"]


def until(ready, timeout: float = 3.0) -> None:
    deadline = time.monotonic() + timeout
    while not ready():
        assert time.monotonic() < deadline, "waited in vain"
        time.sleep(0.01)


def test_a_light_is_asked_for_with_a_claim_on_the_lamps_clock(bridge, conn):
    FakeBody(bridge).known_to(conn)
    glow = conn.light("pink", 4, seconds=2)
    until(lambda: asked(bridge))
    (request,) = asked(bridge)
    assert request["light"] == {"on": True, "colour": "pink", "level": 4}
    claim = request["claim"]
    assert (claim["source"], claim["priority"], claim["clock_id"]) == ("skill:move", "skill", "boot-1203")
    # Held 2 s on the lamp's clock (its stamp, moved on by the moment it took to read it).
    assert 5_000_000_000 + 2_000_000 <= claim["until_us"] < 5_000_000_000 + 2_500_000
    assert glow.held
    glow.release()
    until(lambda: len(asked(bridge)) == 2)
    given_back = asked(bridge)[-1]["claim"]
    assert given_back["until_us"] < 5_000_000_000 + 500_000 and not glow.held  # until now: it no longer holds
    glow.release()  # again: nothing more
    time.sleep(0.1)
    assert len(asked(bridge)) == 2


def test_a_light_held_long_is_asked_again_and_given_back_at_its_blocks_end(bridge, conn, monkeypatch):
    # A claim holds 30 s at most: one held until released is asked again while held, each time
    # for a little while, so it lapses soon after a program ends.
    monkeypatch.setattr(lamp.client, "_LIGHT_HOLD", 0.3)
    monkeypatch.setattr(lamp.client, "_LIGHT_RENEW", 0.1)
    FakeBody(bridge).known_to(conn)
    with conn.light("warm", 3, source="skill:moth", priority="conversation") as glow:
        until(lambda: len(asked(bridge)) >= 3)
        assert glow.held
    until(lambda: asked(bridge)[-1]["claim"]["until_us"] < 5_000_000_000 + 200_000)  # given back
    count = len(asked(bridge))
    last = asked(bridge)[-1]["claim"]
    assert (last["source"], last["priority"]) == ("skill:moth", "conversation")
    time.sleep(0.3)
    assert len(asked(bridge)) == count  # released: asked for no more
    lamp.connect("127.0.0.1", bridge.port)
    lamp.light("white", 1, seconds=0.2).release()  # the module's, on its default lamp


def test_a_light_the_lamp_cant_show_is_refused_before_anything_is_sent(bridge, conn):
    FakeBody(bridge).known_to(conn)
    for colour, level, said in (
        ("magenta", 3, "a colour is one of yellow, red, green, blue, cyan, purple, orange, pink, white, warm"),
        ("Warm", 3, "a colour is one of"),
        ("warm", 0, "a level is 1 (the dimmest) to 5"),
        ("warm", 6, "a level is 1"),
        ("warm", True, "a level is 1"),
    ):
        with pytest.raises(ValueError, match=re.escape(said)):
            conn.light(colour, level)
    with pytest.raises(ValueError, match="a source names who asks"):
        conn.light("warm", 3, source="skill:\x85")
    with pytest.raises(ValueError, match="seconds is a number above 0"):
        conn.light("warm", 3, seconds=0)
    assert asked(bridge) == []
    assert len(lamp.COLOURS) == 10


def test_a_lamp_with_no_clock_says_so(bridge, conn):
    with pytest.raises(lamp.ServiceError, match="says no clock"):
        conn.light("warm", 3)  # this fake lamp has no expression/state
