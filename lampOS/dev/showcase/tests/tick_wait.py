"""A bounded wait for the synthetic sensor source, not a product timer."""

import math
import select
import sys
import time
from contextlib import closing


def wait_for_tick(seconds: float) -> None:
    """Wait once; reject timer errors instead of emitting a fabricated tick."""
    if not math.isfinite(seconds) or not 0 < seconds <= 0.101:
        raise ValueError("expected a positive sensor wait of at most 101 ms")
    if sys.platform != "darwin":
        time.sleep(seconds)
        return

    # Darwin sys/event.h: Python does not export these EVFILT_TIMER flags.
    # NOTE_CRITICAL asks for minimal coalescing; it is not a scheduling guarantee.
    note_nseconds, note_critical = 0x00000004, 0x00000020
    timer = select.kevent(1, filter=select.KQ_FILTER_TIMER,
                          flags=select.KQ_EV_ADD | select.KQ_EV_ONESHOT,
                          fflags=note_nseconds | note_critical,
                          data=math.ceil(seconds * 1_000_000_000))
    # One private descriptor and one one-shot event, released on every outcome.
    # The timeout bounds a broken timer path; it never counts as a timer firing.
    with closing(select.kqueue()) as queue:
        events = queue.control([timer], 1, seconds + 1.0)
    if len(events) != 1:
        raise TimeoutError("sensor timer returned without an event")
    event = events[0]
    if event.flags & select.KQ_EV_ERROR:
        raise OSError(event.data, "sensor timer registration failed")
    # Darwin can report multiple elapsed periods even for a delivered one-shot.
    # The caller emits one current tick and discards missed deadlines.
    if event.ident != 1 or event.filter != select.KQ_FILTER_TIMER or event.data < 1:
        raise RuntimeError("unexpected sensor timer event")
