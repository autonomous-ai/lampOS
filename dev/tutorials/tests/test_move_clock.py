"""The refusal clock must neither freeze transport threads nor hide a stuck fake."""
import threading
from types import SimpleNamespace

import pytest

import move_clock
from move_clock import PausedMoveTime


def test_only_the_calling_thread_is_paused(monkeypatch):
    now = [10.0]
    monkeypatch.setattr(move_clock, "time", SimpleNamespace(monotonic=lambda: now[0]))
    clock = PausedMoveTime()
    now[0] = 10.4
    assert clock.monotonic() == 10.0
    observed = []
    worker = threading.Thread(target=lambda: observed.append(clock.monotonic()))
    worker.start()
    worker.join(1)
    assert not worker.is_alive()
    assert observed == [10.4]


def test_absent_refusal_cannot_wait_forever(monkeypatch):
    now = [10.0]
    monkeypatch.setattr(move_clock, "time", SimpleNamespace(monotonic=lambda: now[0]))
    clock = PausedMoveTime()
    now[0] = 15.0
    with pytest.raises(AssertionError, match="real-time guard"):
        clock.monotonic()
