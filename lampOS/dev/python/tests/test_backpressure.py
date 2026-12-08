"""Bounded sending (Reviewer-three's two P2s on #9423): a call's timeout bounds its wait to be sent as
well as its answer, and control frames are bounded too, with a stalled writer."""

from __future__ import annotations

import collections
import threading
import time

import pytest

import lamp
from lamp.client import _Outbox
from conftest import STALL


def stall(conn: lamp.Lamp) -> threading.Event:
    """The writer stalls on its next frame, as on a stalled network, until the event is set."""
    release = threading.Event()
    real_send = conn._ws.send

    def stalled(frame):
        release.wait(10)
        real_send(frame)

    conn._ws.send = stalled
    return release


def until(ready, timeout: float = 3.0) -> None:
    deadline = time.monotonic() + timeout
    while not ready():
        assert time.monotonic() < deadline, "waited in vain"
        time.sleep(0.002)


def test_a_call_timeout_bounds_its_wait_to_be_sent(bridge, monkeypatch):
    monkeypatch.setattr(lamp.client, "_OUTBOX", 1)  # one data frame may wait
    conn = lamp.connect("127.0.0.1", bridge.port)
    release = stall(conn)
    conn.publish("my/topic", {"n": 0})  # its advertise stalls the writer; the message fills the room
    until(lambda: conn._outbox._sending)
    started = time.monotonic()
    with pytest.raises(lamp.Timeout, match="voice/say could not be sent within 0.05 s"):
        conn.call("voice/say", {"text": "Hi"}, timeout=0.05)
    assert time.monotonic() - started < 0.3 + STALL
    assert conn._calls == {}  # the call that was never sent is gone
    release.set()
    bridge.wait_for(lambda: bridge.published == [("my/topic", {"n": 0})])
    assert conn.call("voice/say", {"text": "Hi"}, timeout=3) == {"outcome": "spoken"}
    assert bridge.calls == [("voice/say", {"text": "Hi"})]  # the timed-out call never went out
    conn.close()


def test_a_call_timeout_still_bounds_the_answer(bridge):
    conn = lamp.connect("127.0.0.1", bridge.port)
    release = stall(conn)
    started = time.monotonic()
    with pytest.raises(lamp.Timeout, match="voice/say did not answer within 0.05 s"):
        conn.call("voice/say", {"text": "Hi"}, timeout=0.05)  # sent at once; its answer can't come
    assert time.monotonic() - started < 0.3 + STALL
    assert conn._calls == {}
    release.set()
    conn.close()


def test_control_frames_are_bounded_too():
    # The reviewer's fixture: a queue sized for 2 took 10,000 subscribes.
    outbox = _Outbox(2, 2)
    taken = [outbox.put_control("subscribe", key, '{"op":"subscribe"}') for key in range(10_000)]
    assert taken.count(True) == 2 and len(outbox._frames) == 2
    # An unsubscribe takes back its subscribe while both wait: neither is sent.
    assert outbox.put_control("unsubscribe", 0, '{"op":"unsubscribe"}')
    assert [key for _, key, *_ in outbox._frames] == [1]
    # Data frames have their own bound, and wait for room only until their deadline.
    assert outbox.put_data(b"one", None) and outbox.put_data(b"two", None)
    assert outbox.put_data(b"three", time.monotonic() + 0.05) is None


def test_a_spent_deadline_is_never_admitted_even_with_room():
    # The Reviewer's P2 on #9427, variant 1: an already expired deadline into an empty queue.
    box = _Outbox(2, 2)
    assert box.put_data(b"expired", time.monotonic() - 1) is None
    assert box._frames == collections.deque() and box._data == 0


def test_a_deadline_spent_while_waiting_for_the_lock_is_not_admitted():
    # Variant 2: room opens, but the waiter gets the lock back only after its deadline.
    box = _Outbox(1, 2)
    assert box.put_data(b"first", None)
    got = []
    waiter = threading.Thread(target=lambda: got.append(box.put_data(b"late", time.monotonic() + 0.1)))
    waiter.start()
    time.sleep(0.03)  # the waiter waits for room
    with box._cond:  # room opens, and the lock is held past the waiter's deadline
        box._frames.popleft()
        box._data -= 1
        box._cond.notify_all()
        time.sleep(0.15)
    waiter.join(2)
    assert got == [None]
    assert box._data == 0 and len(box._frames) == 0


def test_a_call_whose_deadline_passes_while_it_is_made_is_never_sent(bridge, monkeypatch):
    # Variant 3: slow encoding spends the budget before the frame is queued.
    real_encode = lamp.client._encode

    def slow_encode(value, what):
        time.sleep(0.1)
        return real_encode(value, what)

    conn = lamp.connect("127.0.0.1", bridge.port)
    monkeypatch.setattr(lamp.client, "_encode", slow_encode)
    with pytest.raises(lamp.Timeout, match="voice/say could not be sent within 0.05 s"):
        conn.call("voice/say", {"text": "too late"}, timeout=0.05)
    monkeypatch.setattr(lamp.client, "_encode", real_encode)
    assert conn.call("voice/say", {"text": "in time"}) == {"outcome": "spoken"}
    assert bridge.calls == [("voice/say", {"text": "in time"})]  # the late one never went out
    conn.close()


def test_with_a_stalled_writer_a_listen_loop_does_not_grow_the_queue(bridge):
    conn = lamp.connect("127.0.0.1", bridge.port)
    release = stall(conn)
    first = conn.listen("voice/heard")
    # Wait until the writer has its subscribe: an unsubscribe takes back one still queued, and
    # then neither is ever sent (a macOS runner started the writer that late).
    until(lambda: conn._outbox._sending)
    first.close()
    for _ in range(10_000):
        with conn.listen("voice/heard"):
            pass
    assert conn._outbox._controls <= 1  # the first unsubscribe, after its subscribe went out
    release.set()
    bridge.wait_for(lambda: bridge.count("unsubscribe") == 1)
    assert bridge.count("subscribe") == 1 and bridge.subscribed() == []
    conn.close()


def test_a_full_control_queue_ends_the_connection_and_says_why(bridge, monkeypatch):
    monkeypatch.setattr(lamp.client, "_CONTROLS", 2)
    conn = lamp.connect("127.0.0.1", bridge.port)
    release = stall(conn)
    conn.listen("voice/heard")  # its subscribe stalls the writer
    until(lambda: conn._outbox._sending)
    conn.listen("room/presence")
    conn.listen("body/joint_states")  # the control queue is full now
    with pytest.raises(lamp.NotConnected, match="fell behind: 2 subscription changes waited"):
        conn.listen("air/state")
    until(lambda: conn.closed)
    with pytest.raises(lamp.NotConnected, match="fell behind"):
        conn.call("voice/say", {"text": "Hi"})
    release.set()


def test_queue_size_1_keeps_the_newest_without_a_warning(caplog):
    """A guide drive, 3 Dec: the Stretch reminder, which asks for the newest only, warned of drops."""
    from lamp.client import _Inbox

    for size, warned in ((1, False), (2, True)):
        caplog.clear()
        inbox = _Inbox(("room/presence",), size)
        for n in range(3):
            inbox.offer(n)
        assert inbox.dropped == 3 - size
        assert any("faster than it is read" in r.getMessage() for r in caplog.records) is warned
