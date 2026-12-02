"""Reported simulator/native mismatches, with real client wire controls."""

import time
from concurrent.futures import ThreadPoolExecutor

import lamp
import pytest
from lamp_kit_sim.world import Desk
from test_sim import running_sim


def move(name, priority="conversation"):
    return {"move": {"name": name, "step_ms": 750,
                     "frames": [[0] * 5, [0, 0, 50, 0, 0], [0] * 5]}, "priority": priority}


def test_equal_priority_refuses_new_move_and_first_finishes():
    desk = Desk()
    try:
        desk.mood(move("first"))
        active = desk.motion
        desk.advance(0.1)
        desk.mood(move("second"))
        assert desk.motion is active
        assert desk.events[-1] == {"name": "second", "state": "dropped", "why": "busy, conversation"}
        for _ in range(16):
            desk.advance(0.1)
        assert desk.events == [
            {"name": "first", "state": "began"},
            {"name": "second", "state": "dropped", "why": "busy, conversation"},
            {"name": "first", "state": "over"},
        ]
    finally:
        desk.close()


def test_higher_priority_can_interrupt_lower_priority():
    desk = Desk()
    try:
        desk.mood(move("first", "skill"))
        desk.mood(move("second", "person"))
        assert desk.motion[0] == "second"
        assert desk.events[-2:] == [
            {"name": "first", "state": "dropped", "why": "ended: by person"},
            {"name": "second", "state": "began"},
        ]
    finally:
        desk.close()


def test_two_waiting_clients_refuse_second_without_cancelling_first(tmp_path):
    with (
        running_sim(tmp_path) as (address, _),
        lamp.connect(address) as first,
        lamp.connect(address) as second,
        first.listen("body/gesture", timeout=3) as events,
        ThreadPoolExecutor(1) as pool,
    ):
        first.think_fast("subscription fence")
        frames = [[0] * 5, [0, 0, 5, 0, 0], [0] * 5]
        played = pool.submit(first.move, frames, step_ms=1000, name="first", wait=True, timeout=4)
        assert next(events) == {"name": "first", "state": "began"}
        start = time.monotonic()
        with pytest.raises(lamp.ServiceError, match="busy, conversation"):
            second.move(frames, step_ms=1000, name="second", wait=True, timeout=3)
        assert time.monotonic() - start < 1  # refusal target: no wait for the active move
        assert played.result(timeout=4) == {"name": "first", "state": "over"}
