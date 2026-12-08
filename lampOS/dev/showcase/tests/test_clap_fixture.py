"""The fake ears' two observations describe one sound, even when delivery is late."""

from collections import deque
from types import SimpleNamespace

import pytest

import fake_lamp


@pytest.fixture
def ears(monkeypatch):
    clock = SimpleNamespace(now=0.0)
    monkeypatch.setattr(fake_lamp, "time", SimpleNamespace(monotonic=lambda: clock.now))
    lamp = object.__new__(fake_lamp.FakeLamp)
    lamp.tenths = deque()
    lamp._sudden_claps = deque()
    lamp.floor_db = -55.0
    sent = []
    lamp.emit = lambda topic, payload, **kw: sent.append((clock.now, topic, payload))
    return lamp, clock, sent


def sudden(sent):
    return [(at, body) for at, topic, body in sent if topic == "ears/sudden"]


def test_a_request_waits_for_its_level_window_without_starting_a_timer(ears, monkeypatch):
    lamp, clock, sent = ears
    monkeypatch.setattr(fake_lamp.threading, "Timer", lambda *a, **kw: pytest.fail("independent timer"))
    lamp.loud_clap()
    clock.now = 7.0  # a queued sound has not happened yet
    lamp._emit_level(-55.0, False, loud_clap=False)
    assert sudden(sent) == []
    window = lamp.tenths.popleft()
    assert isinstance(window, fake_lamp._LoudClap)
    assert tuple(window) == (28.0, False)
    lamp._emit_level(-27.0, False, loud_clap=True)
    assert sudden(sent) == []
    clock.now = 7.5
    lamp._emit_level(-55.0, False, loud_clap=False)
    assert sudden(sent) == [(7.5, {"short": True, "loud_ms": 60, "ago_ms": 500,
                                 "peak_db": -20.0, "floor_db": -55.0})]


def test_sudden_is_not_early_and_exact_boundary_counts_once(ears):
    lamp, clock, sent = ears
    lamp._emit_level(-27.0, False, loud_clap=True)
    clock.now = 0.299
    lamp._emit_level(-55.0, False, loud_clap=False)
    assert sudden(sent) == []
    clock.now = 0.3
    lamp._emit_level(-55.0, False, loud_clap=False)
    assert [body["ago_ms"] for _, body in sudden(sent)] == [300]
    clock.now = 1.0
    lamp._emit_level(-55.0, False, loud_clap=False)
    assert len(sudden(sent)) == 1


def test_two_loud_windows_keep_distinct_origins_when_the_tick_is_late(ears):
    lamp, clock, sent = ears
    lamp._emit_level(-27.0, False, loud_clap=True)
    clock.now = 0.1
    lamp._emit_level(-27.0, False, loud_clap=True)
    clock.now = 0.8
    lamp._emit_level(-55.0, False, loud_clap=False)
    assert [body["ago_ms"] for _, body in sudden(sent)] == [800, 700]


def test_age_includes_time_spent_sending_the_level(ears):
    lamp, clock, sent = ears
    def emit(topic, payload, **kw):
        sent.append((clock.now, topic, payload))
        if topic == "ears/level":
            clock.now += 0.65
    lamp.emit = emit
    lamp._emit_level(-27.0, False, loud_clap=True)
    assert [body["ago_ms"] for _, body in sudden(sent)] == [650]


def test_ordinary_level_windows_do_not_invent_sudden_sounds(ears):
    lamp, clock, sent = ears
    for index in range(20):
        clock.now = index / 10
        lamp._emit_level(-27.0, False, loud_clap=False)
    assert len(sent) == 20
    assert sudden(sent) == []


def test_direct_sudden_claps_keep_the_original_default(ears):
    lamp, clock, sent = ears
    lamp.clap(-18.0)
    assert sudden(sent) == [(0.0, {"short": True, "loud_ms": 60, "ago_ms": 300,
                                 "peak_db": -18.0, "floor_db": -55.0})]
