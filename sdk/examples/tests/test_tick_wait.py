"""Timer contract and owned-thread failure controls; no physical lamp or audio."""

import errno
import time
from types import SimpleNamespace

import pytest

import fake_lamp
import tick_wait


@pytest.mark.parametrize("seconds", [0, -0.1, 0.102, float("inf"), float("-inf"), float("nan")])
def test_invalid_wait_never_opens_a_timer(monkeypatch, seconds):
    monkeypatch.setattr(tick_wait, "select", None)
    with pytest.raises(ValueError):
        tick_wait.wait_for_tick(seconds)


def mock_darwin(monkeypatch, *, events=None, failure=None):
    calls, closed = [], []

    class Queue:
        def close(self):
            closed.append(True)

        def control(self, changes, count, timeout):
            calls.append((changes, count, timeout))
            if failure is not None:
                raise failure
            return events if events is not None else [SimpleNamespace(ident=1, filter=-7, flags=0, data=1)]

    monkeypatch.setattr(tick_wait, "sys", SimpleNamespace(platform="darwin"))
    monkeypatch.setattr(tick_wait, "select", SimpleNamespace(
        kevent=lambda ident, **kwargs: SimpleNamespace(ident=ident, **kwargs),
        kqueue=Queue, KQ_FILTER_TIMER=-7, KQ_EV_ADD=1, KQ_EV_ONESHOT=16, KQ_EV_ERROR=16384,
    ))
    return calls, closed


def test_darwin_arms_one_critical_one_shot_and_releases_descriptor(monkeypatch):
    calls, closed = mock_darwin(monkeypatch)
    tick_wait.wait_for_tick(0.0000000011)
    assert len(calls) == 1 and closed == [True]
    changes, count, timeout = calls[0]
    assert count == 1 and timeout == pytest.approx(1.0000000011)
    assert vars(changes[0]) == dict(ident=1, filter=-7, flags=17, fflags=0x24, data=2)


@pytest.mark.parametrize("event, error", [
    (None, TimeoutError),
    (dict(ident=1, filter=-7, flags=16384, data=errno.EINVAL), OSError),
    (dict(ident=2, filter=-7, flags=0, data=1), RuntimeError),
    (dict(ident=1, filter=-1, flags=0, data=1), RuntimeError),
    (dict(ident=1, filter=-7, flags=0, data=0), RuntimeError),
    (dict(ident=1, filter=-7, flags=0, data=-1), RuntimeError),
])
def test_timer_refusals_close_without_retry_or_fallback(monkeypatch, event, error):
    calls, closed = mock_darwin(monkeypatch, events=[] if event is None else [SimpleNamespace(**event)])
    with pytest.raises(error):
        tick_wait.wait_for_tick(0.1)
    assert len(calls) == 1 and closed == [True]


def test_native_error_is_preserved_and_queue_closed(monkeypatch):
    failure = OSError(errno.EBADF, "injected")
    calls, closed = mock_darwin(monkeypatch, failure=failure)
    with pytest.raises(OSError) as raised:
        tick_wait.wait_for_tick(0.1)
    assert raised.value is failure and len(calls) == 1 and closed == [True]


def test_overdue_one_shot_completes_once_without_replaying_expiration_count(monkeypatch):
    event = SimpleNamespace(ident=1, filter=-7, flags=0, data=20)
    calls, closed = mock_darwin(monkeypatch, events=[event])
    tick_wait.wait_for_tick(0.1)
    assert len(calls) == 1 and closed == [True]


def test_non_darwin_retains_one_sleep(monkeypatch):
    sleeps = []
    monkeypatch.setattr(tick_wait, "sys", SimpleNamespace(platform="linux"))
    monkeypatch.setattr(tick_wait, "select", None)
    monkeypatch.setattr(tick_wait, "time", SimpleNamespace(sleep=sleeps.append))
    tick_wait.wait_for_tick(0.1)
    assert sleeps == [0.1]


def test_native_wait_first_and_repeated_calls_do_not_return_early():
    for _ in range(3):
        started = time.monotonic()
        tick_wait.wait_for_tick(0.005)
        assert time.monotonic() - started >= 0.005


def test_tick_error_stops_source_and_fails_teardown_after_bridge_cleanup(monkeypatch):
    failure = OSError(errno.EINVAL, "injected timer refusal")
    stopped, cleaned, joined = [], [], []
    lamp = object.__new__(fake_lamp.FakeLamp)
    lamp._stop = SimpleNamespace(set=lambda: stopped.append(True))
    lamp._tick_error = None

    def failed_tick():
        raise failure

    lamp._tick = failed_tick
    lamp._ticker = SimpleNamespace(join=lambda **kwargs: joined.append(kwargs), is_alive=lambda: False)
    monkeypatch.setattr(fake_lamp.FakeBridge, "close", lambda self: cleaned.append(True))
    lamp._run_tick()
    assert stopped == [True] and lamp._tick_error is failure
    with pytest.raises(RuntimeError) as raised:
        lamp.close()
    assert raised.value.__cause__ is failure
    assert cleaned == [True] and joined == [{"timeout": 2.0}]


def test_unstopped_thread_is_not_silently_accepted(monkeypatch):
    cleaned = []
    lamp = object.__new__(fake_lamp.FakeLamp)
    lamp._stop = SimpleNamespace(set=lambda: None)
    lamp._ticker = SimpleNamespace(join=lambda **kwargs: None, is_alive=lambda: True)
    monkeypatch.setattr(fake_lamp.FakeBridge, "close", lambda self: cleaned.append(True))
    with pytest.raises(TimeoutError):
        lamp.close()
    assert cleaned == [True]
