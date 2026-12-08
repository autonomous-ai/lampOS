"""lm sim writes what the lamp does, and refuses a body/mood or body/gaze the body would drop."""

from __future__ import annotations

import io
import time

import pytest

import lamp
from lamp import sim_services, sim_shows, testing


@pytest.fixture
def sim():
    bridge = testing.lamp_bridge(port=0, fast=True)
    testing.FakeBody(bridge)
    testing.FakeRing(bridge)
    sim_services.SimServices(bridge)
    try:
        with lamp.Lamp(f"ws://127.0.0.1:{bridge.port}") as conn:
            yield bridge, conn
    finally:
        bridge.close()


def lines(out: io.StringIO, count: int) -> list[str]:
    until = time.monotonic() + 5
    while out.getvalue().count("\n") < count and time.monotonic() < until:
        time.sleep(0.01)
    return out.getvalue().splitlines()


def test_what_the_lamp_does_is_written(sim):
    bridge, conn = sim
    out = io.StringIO()
    sim_shows.show(bridge, out)
    conn.call("voice/say", {"text": "Hi\u001b[2J there"})
    lines(out, 1)
    conn.call("body/mood", {"gesture": "nod"})
    lines(out, 2)
    conn.call("body/mood", {"gesture": "moonwalk"})
    lines(out, 3)
    conn.call("actions/call", {"name": "light_colour", "args": {"colour": "red"}})
    lines(out, 4)
    conn.call("actions/call", {"name": "light_off", "args": {}})
    assert lines(out, 5) == [
        "sim: says: Hi [2J there",
        "sim: nods (3.1 s)",
        'sim: does not play "moonwalk": not a gesture this body has',
        "sim: light red, level 2",
        "sim: light off",
    ]


def test_a_move_says_how_far_it_goes(sim):
    bridge, conn = sim
    out = io.StringIO()
    sim_shows.show(bridge, out)
    conn.move([[0, 0, 0, 0, 0], [8, 0, -18, 0, 0], [0, 0, 18, 0, -5], [0, 0, 0, 0, 0]], step_ms=500, name="sway")
    assert lines(out, 1) == ['sim: plays the move "sway" (1.5 s): looks up 8°, turns right 18° and turns left 18°, elbow -5°']


@pytest.mark.parametrize("service, request_", [
    ("body/mood", {}),
    ("body/mood", {"mood": "happy", "level": 3}),
    ("body/mood", {"mood": "listening"}),
    ("body/mood", {"mood": "listening", "level": 256}),
    ("body/mood", {"gesture": "nod", "speed": 2}),
    ("body/mood", {"gesture": "nod", "queue": True}),
    ("body/mood", {"gesture": "nod", "priority": "urgent"}),
    ("body/gaze", {"yaw_deg": 20}),
    ("body/gaze", {"face": {"x": 0.0, "y": 0.0}}),
    ("body/gaze", {"face": {"x": "left", "y": 0, "size": 0.2, "turned": 0}}),
])
def test_what_a_lamp_would_ignore_is_refused(sim, service, request_):
    with pytest.raises(lamp.ServiceError, match="a lamp would take this and do nothing"):
        sim[1].call(service, request_)


@pytest.mark.parametrize("service, request_", [
    ("body/mood", {"gesture": "nod", "source": "skill:x", "priority": "skill", "replace": False, "lively": True}),
    ("body/mood", {"mood": "reading", "level": 0, "toward": -0.5}),
    ("body/mood", {"quiet": True}),
    ("body/gaze", {"face": {"x": 0, "y": -0.2, "size": 0.2, "turned": 0.0}}),
    ("body/gaze", {"face": None}),
    ("body/gaze", {}),
])
def test_what_a_lamp_reads_is_taken(sim, service, request_):
    assert sim[1].call(service, request_) == {"sent": True}
