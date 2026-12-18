"""FakeBridge and a client that stops reading (18 Dec, the PM: FakeBridge.emit sent to each client
while holding the bridge's lock, with a blocking websocket send, so one stuck client wedged the whole
simulator at 0% CPU and new clients were not greeted). Each client now has its own bounded queue and
sender thread; a client that stops reading is dropped, alone."""

from __future__ import annotations

import json
import logging
import socket
import struct
import threading
import time

import pytest
from websockets.sync.client import connect

import pai.testing
from pai.testing import SUBPROTOCOL, FakeBridge

BIG = "x" * (512 * 1024)  # a few of these fill the sockets of a client that never reads


@pytest.fixture
def bridge(monkeypatch):
    monkeypatch.setattr(pai.testing, "SEND_BLOCKED_FOR", 2.0)  # as it is, said here so a test can rely on it
    fake = FakeBridge(record=False, fast=True)
    fake.topic = fake.add_topic("stuck/x")
    fake.opened = []  # every client this test connects
    yield fake
    # A client left open, never read, logs an ERROR "keepalive ping failed" about 40 s later, into
    # whichever test is running then (18 Dec: test_move's caplog on CI). Close each one here.
    for ws in fake.opened:
        ws.close_socket()
    fake.close()


def connect_and_subscribe(bridge: FakeBridge, small_buffer: bool = False):
    sock = None
    if small_buffer:  # a small receive buffer: the bridge's sends to a client that never reads block at once
        sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        sock.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4096)
        sock.connect(("127.0.0.1", bridge.port))
    ws = connect(f"ws://127.0.0.1:{bridge.port}", sock=sock, subprotocols=[SUBPROTOCOL], max_queue=1, compression=None)
    bridge.opened.append(ws)
    ws.send(json.dumps({"op": "subscribe", "subscriptions": [{"id": 1, "channelId": bridge.topic}]}))
    return ws


class Healthy:
    """A client that reads everything, remembering when each event came."""

    def __init__(self, bridge: FakeBridge) -> None:
        self.ws = connect_and_subscribe(bridge)
        assert until(lambda: len(bridge.clients) == 1)
        self.client = bridge.clients[0]  # the bridge's side of this connection
        self.got: list[tuple[float, dict]] = []
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self) -> None:
        try:
            for frame in self.ws:
                if isinstance(frame, bytes) and frame[:1] == b"\x01":
                    self.got.append((time.monotonic(), json.loads(frame[struct.calcsize("<BIQ"):])))
        except Exception:
            pass

    def wait_for(self, count: int, timeout: float) -> bool:
        deadline = time.monotonic() + timeout
        while len(self.got) < count and time.monotonic() < deadline:
            time.sleep(0.005)
        return len(self.got) >= count


def until(ready, timeout: float = 5.0) -> bool:
    deadline = time.monotonic() + timeout
    while not ready() and time.monotonic() < deadline:
        time.sleep(0.01)
    return bool(ready())


def jam(bridge: FakeBridge, healthy: Healthy) -> None:
    """Connect a client that never reads and emit until its send blocks; the healthy one reads on."""
    stuck_ws = connect_and_subscribe(bridge, small_buffer=True)
    bridge.stuck_ws = stuck_ws  # kept: a client that is read from is no longer stuck
    assert until(lambda: len(bridge.clients) == 2)
    stuck = next(c for c in bridge.clients if c is not healthy.client)
    bridge.stuck = stuck
    bridge.stuck_address = stuck.ws.remote_address  # asked now: a closed socket has no peer to ask
    sent = 0
    deadline = time.monotonic() + 10
    while stuck.blocked_for() < 0.3 and time.monotonic() < deadline:  # blocked, not a send in passing
        bridge.emit("stuck/x", {"i": sent, "pad": BIG})
        sent += 1
        time.sleep(0.02)
    assert stuck.blocked_for() >= 0.3, "the stuck client's send never blocked: the test did not jam it"
    bridge.sent = sent


def test_a_client_that_never_reads_does_not_hold_up_a_healthy_one(bridge):
    healthy = Healthy(bridge)
    jam(bridge, healthy)
    before = len(healthy.got)
    started = time.monotonic()
    for i in range(20):
        bridge.emit("stuck/x", {"i": 1000 + i, "pad": ""})
    assert healthy.wait_for(before + 20, 1.0), f"the healthy client got {len(healthy.got) - before} of 20 events in 1 s"
    assert time.monotonic() - started < 1.0
    assert bridge.stuck in bridge.clients, "the test is about the time before the stuck client is dropped"


def test_a_new_client_is_greeted_while_the_stuck_one_is_still_connected(bridge):
    healthy = Healthy(bridge)
    jam(bridge, healthy)
    newcomer = connect(f"ws://127.0.0.1:{bridge.port}", subprotocols=[SUBPROTOCOL], compression=None)
    bridge.opened.append(newcomer)
    try:
        newcomer.socket.settimeout(1.0)
        hello = json.loads(newcomer.recv(timeout=1.0))
        assert hello["op"] == "serverInfo"
        assert bridge.stuck in bridge.clients
    finally:
        newcomer.close()


def test_the_stuck_client_is_dropped_not_leaked(bridge, caplog):
    healthy = Healthy(bridge)
    with caplog.at_level(logging.WARNING, logger="pai.testing.bridge"):
        jam(bridge, healthy)
        stuck = bridge.stuck
        assert until(lambda: stuck not in bridge.clients, timeout=6.0), "the stuck client was never dropped"
        assert until(lambda: not stuck._sender.is_alive(), timeout=3.0), "its sender thread is still running"
        assert until(lambda: stuck.ws.socket.fileno() == -1, timeout=3.0), "its socket is still open"
    dropped = [r for r in caplog.records if "dropped the client" in r.getMessage()]
    assert len(dropped) == 1 and str(bridge.stuck_address[1]) in dropped[0].getMessage(), [r.getMessage() for r in caplog.records]
    assert healthy.wait_for(1, 1.0) and healthy.client in bridge.clients, "the healthy client went with it"
    assert bridge.sent > 0
    assert [t for t in threading.enumerate() if t.name == "fake bridge sender" and t.is_alive()].__len__() == 1


def test_each_clients_events_arrive_in_the_order_they_were_emitted(bridge):
    healthy = Healthy(bridge)
    jam(bridge, healthy)
    before = len(healthy.got)
    for i in range(300):
        bridge.emit("stuck/x", {"i": 100000 + i, "pad": ""})
    assert healthy.wait_for(before + 300, 3.0)
    order = [p["i"] for _, p in healthy.got]
    assert order == sorted(order), "events arrived out of order"
    assert order[-300:] == list(range(100000, 100300))


def test_a_client_with_too_many_waiting_is_dropped_too(bridge, monkeypatch, caplog):
    monkeypatch.setattr(pai.testing, "SEND_BLOCKED_FOR", 60.0)  # so only the queue can drop it
    healthy = Healthy(bridge)  # its queue is the usual size
    monkeypatch.setattr(pai.testing, "SEND_QUEUE", 8)  # read by each new client: the stuck one's
    stuck_ws = connect_and_subscribe(bridge, small_buffer=True)
    assert until(lambda: len(bridge.clients) == 2)
    stuck = next(c for c in bridge.clients if c is not healthy.client)
    with caplog.at_level(logging.WARNING, logger="pai.testing.bridge"):
        for i in range(200):
            bridge.emit("stuck/x", {"i": i, "pad": BIG})
            if stuck.dropped:
                break
            time.sleep(0.005)
        assert stuck.dropped, "a queue of 8 never filled"
        assert until(lambda: stuck not in bridge.clients, timeout=5.0)
    assert [r.getMessage() for r in caplog.records if "dropped the client" in r.getMessage()].__len__() == 1
    assert any("messages waiting" in r.getMessage() for r in caplog.records)
    assert healthy.client in bridge.clients and healthy.wait_for(1, 2.0)
    stuck_ws.close_socket()


def test_a_sender_starved_of_cpu_is_not_a_stuck_client(bridge, monkeypatch):
    """A send that has run past the limit but whose socket would take more is slow or starved, not stuck:
    it is dropped only once the socket stops taking bytes too (so a loaded runner drops no healthy client)."""
    monkeypatch.setattr(pai.testing, "SEND_BLOCKED_FOR", 0.5)
    healthy = Healthy(bridge)
    monkeypatch.setattr(pai.testing.Client, "writable", lambda self: True)  # as if it could go on
    stuck_ws = connect_and_subscribe(bridge, small_buffer=True)
    assert until(lambda: len(bridge.clients) == 2)
    stuck = next(c for c in bridge.clients if c is not healthy.client)
    while stuck.blocked_for() < 1.2:  # blocked, twice the limit
        bridge.emit("stuck/x", {"pad": BIG})
        time.sleep(0.05)
    time.sleep(0.6)  # the watchdog has looked
    assert not stuck.dropped and stuck in bridge.clients
    monkeypatch.setattr(pai.testing.Client, "writable", lambda self: False)  # now it takes nothing
    assert until(lambda: stuck.dropped, timeout=3.0), "a socket that takes nothing was never dropped"
