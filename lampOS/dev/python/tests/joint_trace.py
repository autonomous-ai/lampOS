"""Bounded timing evidence for joint fixtures; no payloads or inferred delivery."""

import threading
import time
from collections import deque


class JointTrace:
    def __init__(self, bridge, monkeypatch):
        self._lock = threading.Lock()
        self._sends = deque(maxlen=256)
        self._callbacks = deque(maxlen=256)
        original = bridge.emit

        def emit(topic, payload, **kwargs):
            if topic != "body/joint_states":
                return original(topic, payload, **kwargs)
            started = time.monotonic()
            succeeded = False
            try:
                result = original(topic, payload, **kwargs)
                succeeded = True
                return result
            finally:
                ended = time.monotonic()
                with self._lock:
                    self._sends.append((started, ended, succeeded))

        monkeypatch.setattr(bridge, "emit", emit)

    def receiver(self, append):
        def receive(payload):
            now = time.monotonic()
            with self._lock:
                self._callbacks.append(now)
            append(payload)
        return receive

    def window(self, started, ended):
        with self._lock:
            sends = [row for row in self._sends if started <= row[0] <= ended]
            callbacks = [at for at in self._callbacks if started <= at <= ended]

        def largest_gap(stamps):
            return max((b - a for a, b in zip(stamps, stamps[1:])), default=0.0)

        # An emit may have begun before a window or still be in flight at its end.
        # Callbacks also include the subscription's kept value; counts do not
        # constitute a one-to-one delivery proof.
        completed = [row for row in sends if row[1] <= ended and row[2]]
        return {
            "retention_limit_per_stream": 256,
            "counts_are_retained_only": True,
            "window_s": ended - started,
            "completed_sends": len(completed),
            "failed_sends": sum(not row[2] and row[1] <= ended for row in sends),
            "max_send_s": max((end - start for start, end, _ in sends if end <= ended), default=0.0),
            "max_send_start_gap_s": largest_gap([start for start, _, _ in completed]),
            "callbacks_including_kept": len(callbacks),
            "max_callback_gap_s": largest_gap(callbacks),
            "first_callback_after_window_start_s": callbacks[0] - started if callbacks else None,
        }
