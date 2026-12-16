"""A bounded paused clock for a tutorial's refusal-path fixture, never the SDK."""
from __future__ import annotations

import threading
import time


class PausedMoveTime:
    """Pause only the calling thread's SDK clock; transport threads keep real time.

    The real-time guard reports a broken fixture instead of letting an absent
    refusal wait forever. It is not a product deadline or latency measurement.
    """

    def __init__(self, *, guard: float = 5.0) -> None:
        self.owner = threading.get_ident()
        self.started = time.monotonic()
        self.guard = guard

    def monotonic(self) -> float:
        now = time.monotonic()
        if threading.get_ident() != self.owner:
            return now
        assert now - self.started < self.guard, "tutorial refusal fixture exceeded its real-time guard"
        return self.started

    def __getattr__(self, name):
        return getattr(time, name)
