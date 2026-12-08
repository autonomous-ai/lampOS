"""The fake's sensor cadence uses elapsed time, including time spent sending messages."""

from collections import deque
from types import SimpleNamespace

import pytest

import fake_lamp


def tick_with_clock(monkeypatch, *, quiet=False, stall=0.0):
    """Run the real tick synchronously: no bridge constructor, sockets, threads or real waits.

    Every emit costs 25 ms. The first emit can also stall; the clock stops after eight
    seconds, with an iteration bound so a scheduling regression cannot hang pytest.
    """
    clock = SimpleNamespace(now=0.0)
    ticks, emitted, waits = [], [], []

    def wait(seconds):
        assert seconds >= 0
        waits.append(seconds)
        assert len(waits) <= 200, "tick spun without advancing time"
        clock.now += seconds
        return clock.now >= 8.0

    def emit(topic, payload, **kwargs):
        clock.now += 0.025 + (stall if not emitted else 0.0)
        emitted.append((clock.now, topic))

    monkeypatch.setattr(fake_lamp, "time", SimpleNamespace(monotonic=lambda: clock.now))
    lamp = object.__new__(fake_lamp.FakeLamp)
    lamp._stop = SimpleNamespace(wait=wait)
    lamp._keep_all = lambda: ticks.append(clock.now)
    lamp.emit = emit
    lamp.kept = {topic: {} for topic in (
        "expression/state", "light/state", "air/state", "room/presence", "room/activity",
    )}
    lamp.senses_quiet = quiet
    lamp.tenths = deque()
    lamp.music, lamp.music_scores = True, []
    lamp.floor_db, lamp.loud_db, lamp.beat_s = -55.0, 24.0, 0.5
    lamp._tick()
    return ticks, [(at, topic) for at, topic in emitted if at <= 8.0], waits


def test_tick_keeps_sensor_cadence_despite_emit_work(monkeypatch):
    ticks, emitted, _ = tick_with_clock(monkeypatch)
    # In eight seconds the nominal 10 Hz / 2 Hz streams lose only their last
    # delivery to emit work, rather than slowing down by that work every tick.
    assert sum(topic == "ears/level" for _, topic in emitted) == 79
    assert sum(topic == "ears/classes" for _, topic in emitted) == 15
    assert ticks[9] == pytest.approx(1.0)
    assert ticks[69] == pytest.approx(7.0)


def test_tick_discards_overdue_deadlines_after_a_stall(monkeypatch):
    ticks, _, waits = tick_with_clock(monkeypatch, stall=2.0)
    # The first send ends at 2.125 s: resume immediately, then allow a full
    # period instead of bursting through the twenty elapsed deadlines.
    assert ticks[1:3] == pytest.approx([2.125, 2.225])
    assert waits[1] == 0
    assert waits[2] == pytest.approx(0.05)  # two emits used half of the next period


def test_quiet_senses_still_advance_tick_deadlines(monkeypatch):
    ticks, emitted, waits = tick_with_clock(monkeypatch, quiet=True)
    assert not any(topic.startswith("ears/") for _, topic in emitted)
    assert {topic for _, topic in emitted} == {"expression/state", "light/state", "air/state"}
    assert ticks[69] == pytest.approx(7.0)
    assert all(seconds > 0 for seconds in waits)
