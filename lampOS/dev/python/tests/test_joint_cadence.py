"""Clocked coverage of the shipped publisher and diagnostic-only trace controls."""

from types import SimpleNamespace

import pytest

import lamp.testing
import joint_trace
from joint_trace import JointTrace


def run_joints(monkeypatch, *, emit_cost=0.0, wake_delay=0.0, stopped=False):
    clock = SimpleNamespace(now=0.0)
    waits, sent = [], []

    def wait(seconds):
        assert seconds >= 0
        waits.append(seconds)
        assert len(waits) <= 50, "publisher did not reach its stop condition"
        if stopped:
            return True
        clock.now += seconds + (wake_delay if seconds else 0.0)
        return clock.now >= 1.0

    def emit(topic, payload, **kwargs):
        assert topic == "body/joint_states" and kwargs == {"keep": True}
        sent.append(clock.now)
        clock.now += emit_cost

    monkeypatch.setattr(lamp.testing, "time", SimpleNamespace(monotonic=lambda: clock.now))
    body = object.__new__(lamp.testing.FakeBody)
    body.bridge = SimpleNamespace(_closed=SimpleNamespace(wait=wait), emit=emit)
    body._joint_state = lambda now: {}
    body._joints()
    return sent, waits


def test_publisher_accounts_for_send_work_in_its_existing_deadlines(monkeypatch):
    # Regresses the old wait-after-work loop: 40 ms sends reduced it to eight
    # sends per second. The actual shipped loop keeps twelve, without retries.
    sent, waits = run_joints(monkeypatch, emit_cost=0.04)
    assert len(sent) == 12
    assert sent == pytest.approx([0.08 * n for n in range(1, 13)])
    assert waits[1] == pytest.approx(0.04)


def test_publisher_close_prevents_any_sample(monkeypatch):
    sent, waits = run_joints(monkeypatch, stopped=True)
    assert sent == [] and waits == [pytest.approx(0.08)]


def test_absolute_deadlines_do_not_claim_to_repair_large_native_wake_delays(monkeypatch):
    sent, _ = run_joints(monkeypatch, wake_delay=0.15)
    # Existing deadlines account for work, but cannot guarantee nine callbacks
    # in one real second when every timed wait resumes 150 ms late.
    assert len(sent) == 8


def test_diagnostics_separate_delayed_callbacks_from_completed_sends(monkeypatch):
    clock = SimpleNamespace(now=0.0)
    bridge = SimpleNamespace(emit=lambda *args, **kwargs: None)
    monkeypatch.setattr(joint_trace, "time", SimpleNamespace(monotonic=lambda: clock.now))
    trace = JointTrace(bridge, monkeypatch)
    received = []
    receive = trace.receiver(received.append)
    secret = {"synthetic_payload": "must not enter timing evidence"}
    for at in (0.1, 0.2, 0.3):
        clock.now = at
        bridge.emit("body/joint_states", secret, keep=True)
    clock.now = 0.7
    receive(secret)
    report = trace.window(0, 1)
    assert report["completed_sends"] == 3
    assert report["callbacks_including_kept"] == 1
    assert report["first_callback_after_window_start_s"] == 0.7
    assert report["max_send_start_gap_s"] == pytest.approx(0.1)
    assert received == [secret]
    assert "synthetic_payload" not in repr((trace._sends, trace._callbacks, report))


def test_trace_counts_failed_emits_without_swallowing_them(monkeypatch):
    failure = OSError("injected send failure")

    def emit(*args, **kwargs):
        raise failure

    bridge = SimpleNamespace(emit=emit)
    monkeypatch.setattr(joint_trace, "time", SimpleNamespace(monotonic=lambda: 0.5))
    trace = JointTrace(bridge, monkeypatch)
    with pytest.raises(OSError) as raised:
        bridge.emit("body/joint_states", {})
    assert raised.value is failure
    report = trace.window(0, 1)
    assert report["failed_sends"] == 1 and report["completed_sends"] == 0


def test_trace_is_bounded_and_excludes_other_topics_and_old_samples(monkeypatch):
    clock = SimpleNamespace(now=0.0)
    forwarded = []
    bridge = SimpleNamespace(emit=lambda *args, **kwargs: forwarded.append(args[0]))
    monkeypatch.setattr(joint_trace, "time", SimpleNamespace(monotonic=lambda: clock.now))
    trace = JointTrace(bridge, monkeypatch)
    receive = trace.receiver(lambda payload: None)
    for n in range(300):
        clock.now = n / 10
        bridge.emit("body/joint_states", {})
        receive({})
        bridge.emit("body/gesture", {})
    assert len(trace._sends) == len(trace._callbacks) == 256
    assert len(forwarded) == 600
    report = trace.window(29, 30)
    assert report["completed_sends"] == report["callbacks_including_kept"] == 10


def test_trace_does_not_credit_a_send_returning_after_window_end(monkeypatch):
    clock = SimpleNamespace(now=0.5)

    def emit(*args, **kwargs):
        clock.now = 1.5

    bridge = SimpleNamespace(emit=emit)
    monkeypatch.setattr(joint_trace, "time", SimpleNamespace(monotonic=lambda: clock.now))
    trace = JointTrace(bridge, monkeypatch)
    bridge.emit("body/joint_states", {})
    assert trace.window(0, 1)["completed_sends"] == 0
    assert trace.window(0, 2)["max_send_s"] == 1.0
