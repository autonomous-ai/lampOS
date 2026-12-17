"""The fake's sensor cadence uses elapsed time, including time spent sending messages."""

from collections import deque
from types import SimpleNamespace

import pytest

import fake_lamp


def tick_with_clock(monkeypatch, *, quiet=False, stall=0.0, emit_cost=0.025, level_cost=None, clap_reports=None):
    """Run the real tick synchronously: no bridge constructor, sockets, threads or real waits.

    By default every emit costs 25 ms; level sends can have their own cost.
    The first emit can also stall; the clock stops after eight
    seconds, with an iteration bound so a scheduling regression cannot hang pytest.
    """
    clock = SimpleNamespace(now=0.0)
    ticks, emitted, waits = [], [], []

    def wait(seconds):
        assert seconds >= 0
        waits.append(seconds)
        assert len(waits) <= 200, "tick spun without advancing time"
        clock.now += seconds

    def emit(topic, payload, **kwargs):
        if topic == "ears/sudden" and clap_reports is not None:
            clap_reports.append((clock.now, payload["ago_ms"]))
        cost = level_cost if topic == "ears/level" and level_cost is not None else emit_cost
        clock.now += cost + (stall if not emitted else 0.0)
        emitted.append((clock.now, topic))

    monkeypatch.setattr(fake_lamp, "time", SimpleNamespace(monotonic=lambda: clock.now, sleep=wait))
    monkeypatch.setattr(fake_lamp, "wait_for_tick", wait)
    lamp = object.__new__(fake_lamp.FakeLamp)
    lamp._tick_timings = deque(maxlen=512)
    lamp._stop = SimpleNamespace(is_set=lambda: clock.now >= 8.0)
    lamp._keep_all = lambda: ticks.append(clock.now)
    lamp.emit = emit
    lamp.kept = {topic: {} for topic in (
        "expression/state", "light/state", "air/state", "room/presence", "room/activity",
    )}
    lamp.senses_quiet = quiet
    lamp.tenths = deque()
    if clap_reports is not None:
        lamp.loud_clap()
    lamp.music, lamp.music_scores = True, []
    lamp.floor_db, lamp.loud_db, lamp.beat_s = -55.0, 24.0, 0.5
    lamp._tick()
    return ticks, [(at, topic) for at, topic in emitted if at <= 8.0], waits


@pytest.mark.parametrize("stall,age_ms", [(0.0, 300), (0.42, 620)])
def test_loud_clap_reports_its_actual_age_once(monkeypatch, stall, age_ms):
    reports = []
    ticks, _, _ = tick_with_clock(monkeypatch, emit_cost=0, stall=stall, clap_reports=reports)
    # A slow first level send can delay the following ticks. The onset stays at tick one.
    assert reports == [(ticks[3], age_ms)]
    assert ticks[3] - ticks[0] == pytest.approx(age_ms / 1000)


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
    assert all(wait > 0 for wait in waits)  # an overdue deadline does not sleep
    assert waits[1] == pytest.approx(0.025)  # expression, level and overdue classes used 75 ms


def test_quiet_senses_still_advance_tick_deadlines(monkeypatch):
    ticks, emitted, waits = tick_with_clock(monkeypatch, quiet=True)
    assert not any(topic.startswith("ears/") for _, topic in emitted)
    assert {topic for _, topic in emitted} == {"expression/state", "light/state", "air/state"}
    assert ticks[69] == pytest.approx(7.0)
    assert all(seconds > 0 for seconds in waits)


def test_classes_keep_time_when_level_send_overruns_tick(monkeypatch):
    # A slow level send must not turn the 2 Hz classifications into every fifth
    # delayed tick. The dance still needs 14 classes and 60 levels within 8 s.
    _, emitted, _ = tick_with_clock(monkeypatch, emit_cost=0.0, level_cost=0.125)
    assert sum(topic == "ears/level" for _, topic in emitted) >= 60
    assert sum(topic == "ears/classes" for _, topic in emitted) >= 14


def test_sender_trace_is_bounded_and_has_no_payloads(monkeypatch):
    lamp = object.__new__(fake_lamp.FakeLamp)
    lamp._emissions = deque(maxlen=512)
    lamp._tick_timings = deque(maxlen=512)
    clock = SimpleNamespace(now=0.0)
    monkeypatch.setattr(fake_lamp, "time", SimpleNamespace(monotonic=lambda: clock.now))
    monkeypatch.setattr(fake_lamp.FakeBridge, "emit", lambda *args, **kwargs: None)
    for _ in range(600):
        clock.now += 0.1
        lamp.emit("ears/level", {"synthetic_secret": "must not enter trace"})
    assert len(lamp._emissions) == 512
    assert "synthetic_secret" not in repr(lamp._emissions)
    report = lamp.send_diagnostics()
    assert 79 <= report["ears/level"]["sent_last_8s"] <= 81
    assert report["ears/level"]["max_gap_s"] == 0.1
    assert report["ears/classes"]["sent_last_8s"] == 0


def test_wait_failure_retains_sender_diagnostics():
    from program_lamp import Program
    program = object.__new__(Program)
    program.lines = ["synthetic output"]
    program.lamp = SimpleNamespace(send_diagnostics=lambda: {"ears/classes": {"sent_last_8s": 12}})
    with pytest.raises(AssertionError, match=r"fake sends \(not child delivery\)") as error:
        program.wait_for(lambda: False, timeout=0, what="a dance")
    assert "12" in str(error.value) and "synthetic output" in str(error.value)


@pytest.mark.parametrize("stage", ["wait_overshoot", "keep_all", "state_sends"])
def test_scheduler_diagnostics_keep_only_recent_bounded_stage_costs(monkeypatch, stage):
    lamp = object.__new__(fake_lamp.FakeLamp)
    lamp._emissions = deque(maxlen=512)
    lamp._tick_timings = deque(maxlen=512)
    monkeypatch.setattr(fake_lamp, "time", SimpleNamespace(monotonic=lambda: 20.0))
    lamp._tick_timings.append((1.0, stage, 99.0))
    lamp._tick_timings.append((19.0, stage, 0.15))
    report = lamp.send_diagnostics()["scheduler"][stage]
    assert report == {"count": 1, "max_s": 0.15, "total_s": 0.15}


@pytest.mark.parametrize("already_stopped", [False, True])
def test_stopping_the_tick_never_emits_after_its_wait(monkeypatch, already_stopped):
    stopped = SimpleNamespace(value=already_stopped)
    waits = []

    def sleep(seconds):
        assert 0 < seconds <= 0.1
        waits.append(seconds)
        stopped.value = True

    monkeypatch.setattr(fake_lamp, "time", SimpleNamespace(monotonic=lambda: 0.0, sleep=sleep))
    monkeypatch.setattr(fake_lamp, "wait_for_tick", sleep)
    lamp = object.__new__(fake_lamp.FakeLamp)
    lamp._stop = SimpleNamespace(is_set=lambda: stopped.value)
    # No other fields are set: returning without snapshot or emit is required.
    lamp._tick()
    assert waits == ([] if already_stopped else [0.1])
