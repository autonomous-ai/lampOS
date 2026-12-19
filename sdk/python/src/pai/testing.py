"""The simulated robot, on this computer, for programs, tests and pai sim: no robot needed.

FakeBridge is the server side of Foxglove's WebSocket protocol v1 with JSON payloads, as
dev's DESIGN gives the robot's bridge, in-process on a local port. It is written from the
spec (https://github.com/foxglove/ws-protocol/blob/main/docs/spec.md), apart from the client's own
framing, so the two check each other: whatever a client does against the spec is kept in
``violations`` (and answered with an error status, as a server would). lamp_bridge() gives one
with some of a robot's topics (room/presence, body/joint_states, air/state ...) and services
(voice/say, body/mood, think/fast); FakeBody plays gestures and moves on it and says so on
body/gesture, with the robot's body/limits and clock; FakeRing says the ring's word on each light.
It takes a robot's time, as two Mac 3 teams found a real robot did (3 Dec): a gesture its clip's 3 to
6.5 s, a move its frames' time, a folded lamp 6.6 s more to stand first; a say about 0.06 s a
character and 1 s; think slow its progress over a few seconds. ``fast=True`` (on the bridge, which
its parts follow) is the quick one, for unit tests.

    from pai.testing import FakeBody, FakeRing, lamp_bridge

    bridge = lamp_bridge()
    FakeBody(bridge)
    FakeRing(bridge)
    pai.connect(f"127.0.0.1:{bridge.port}")   # or pai sim, and export ROBOT as it says

Moved from the library's tests (tests/fake_bridge.py and tests/conftest.py), which import it
from here, so what a program runs against is what the library is tested against.
"""

from __future__ import annotations

import base64
import hmac
import itertools
import json
import math
import mimetypes
import os
import queue
import re
import select
import shutil
import signal
import socket
import subprocess
import ipaddress
import sys
import tempfile
import struct
import threading
import time
import logging
import unicodedata
from collections.abc import Callable, Sequence
from pathlib import Path
from typing import TYPE_CHECKING, Any

if TYPE_CHECKING:
    from .sim_senses import Camera

from websockets.datastructures import Headers
from websockets.exceptions import ConnectionClosed
from websockets.http11 import Response
from websockets.sync.server import ServerConnection, serve

from . import _compat
from .client import COLOURS, GESTURES, MOVE_JOINTS, SIMULATED_BRIDGE, Lamp

SUBPROTOCOL = "foxglove.websocket.v1"
# A trusted client of a simulated robot (FakeBridge's ``trust``) says so in this header of its opening: the
# simulator's own runner and its page. A program never has the token (sim_relay.SECRET_NAMES).
TRUST_HEADER = "X-PAI-Sim-Trust"
# What only the simulated robot says, which no client but a trusted one may publish while the bridge has a
# ``trust``: the light as it is and as drawn (a program asks for a light with light/command), what was said (a
# program speaks with voice/say), and the simulator's own topics.
SIM_SAYS = frozenset(("light/state", "light/drawn", "light/mark_drawn", "voice/said"))
_ORIGIN = re.compile(r"(https?|wss?)://(\[[^\]/?#@ ]+\]|[^:/?#@ \[\]]+)(?::([0-9]{1,5}))?", re.IGNORECASE)


def page_allowed(origin: str | None, local: tuple[Any, ...]) -> bool:
    """Whether a WebSocket whose ``Origin`` is ``origin`` (None: no such header, as from every
    library and pai) may open, for a connection that reached this computer at ``local``: lamp-bridge's
    rule (sdk/bridge/src/origin.rs). A browser's page is taken from this computer (localhost, any
    port) or from this bridge's own address or name at its port; any other site is not."""
    if origin is None:
        return True
    parsed = _ORIGIN.fullmatch(origin.strip())
    if parsed is None:
        return False
    scheme, host, port = parsed.groups()
    host = host.strip("[]").rstrip(".").lower()
    address, own = _address(host), _address(str(local[0]))
    if host == "localhost" or (address is not None and address.is_loopback):
        return True
    if int(port or (443 if scheme.lower() in ("https", "wss") else 80)) != local[1]:
        return False
    if address is not None:
        return address == own
    name = socket.gethostname().rstrip(".").lower()
    return host in (name, name.split(".")[0] + ".local")


def _address(host: str) -> Any:
    """``host`` as an IP address, an IPv4 one written as IPv6 as the IPv4; None when it is a name."""
    try:
        address = ipaddress.ip_address(host)
    except ValueError:
        return None
    return getattr(address, "ipv4_mapped", None) or address

NO_ANSWER = object()  # a service handler's return for a call it never answers


class _NotAWebSocket(logging.Filter):
    """A plain TCP probe (pai doctor's, pai mirror's, a browser's spare connection: opened, then
    closed with nothing said) is no WebSocket: websockets said its handshake failed, with a
    traceback, in the fake's terminal (the first Mac 3 team's run, 3 Dec). Not said: it is no
    fault. A request that was sent and is broken is still said."""

    def filter(self, record: logging.LogRecord) -> bool:
        if not record.getMessage().startswith("opening handshake failed") or not record.exc_info:
            return True
        error = record.exc_info[1]
        for _ in range(4):  # InvalidMessage("did not receive a valid HTTP request"), from the EOF
            if error is None:
                return True
            if isinstance(error, (EOFError, ConnectionError)):
                return False  # gone before a request: a probe
            error = error.__cause__ or error.__context__
        return True


_SERVER_LOG = logging.getLogger("pai.testing.bridge")
_SERVER_LOG.addFilter(_NotAWebSocket())


def _html(connection: ServerConnection, page: str) -> Response:
    """A page, sent with one Content-Type: respond() gives it text/plain, and setting the header
    adds a second (websockets' Headers keeps each value set), which pai sim's page was sent with
    (curl -si, 3 Dec)."""
    response = connection.respond(200, page)
    del response.headers["Content-Type"]
    response.headers["Content-Type"] = "text/html; charset=utf-8"
    return response


SEND_QUEUE = 2048  # messages one client may have waiting to be sent: its own, never the bridge's
SEND_QUEUE_BYTES = 64 * 1024 * 1024  # and their bytes together
SEND_BLOCKED_FOR = 2.0  # seconds one send may block before the client is dropped


class Client:
    """One connected client: its subscriptions and the channels it advertised.

    Everything the bridge says to it goes through a bounded queue and this client's own sender
    thread, so a client that stops reading holds up only itself: the bridge's lock is never held
    across a socket write (a stuck client wedged the whole simulator, 18 Dec). A client whose
    queue fills (SEND_QUEUE messages or SEND_QUEUE_BYTES bytes), or whose one send blocks for
    SEND_BLOCKED_FOR seconds, is dropped with one log line.
    """

    def __init__(self, ws: ServerConnection) -> None:
        self.ws = ws
        self.subscriptions: dict[int, int] = {}  # subscription id -> channel id
        self.ended: set[int] = set()  # subscription ids the server dropped with their channel
        self.channels: dict[int, dict[str, Any]] = {}  # client channel id -> its advertisement
        self.refused: set[int] = set()  # client channel ids the bridge would not take
        self.kinds: dict[int, str] = {}  # client channel id -> the kind it publishes as: latest or event
        self.trusted = True  # whether it opened with the bridge's trust (FakeBridge.trusted)
        self.refused_said: set[int] = set()  # its channels told once that their publishes are dropped
        self.dropped = False  # cut off by the bridge for not reading
        self._queue: queue.Queue[str | bytes | None] = queue.Queue(SEND_QUEUE)
        self._state = threading.Lock()  # pending, sending_since, dropped
        self._pending = 0  # queued, or being sent now
        self._queued_bytes = 0  # their bytes
        self._sending_since: float | None = None  # monotonic start of the send in progress
        self._sender = threading.Thread(target=self._send_loop, name="fake bridge sender", daemon=True)
        self._sender.start()

    def send(self, message: str | bytes) -> None:
        """Queue a message, in order; never blocks. A full queue drops the client."""
        with self._state:
            if self.dropped:
                return
            full = None
            if self._queued_bytes + len(message) > SEND_QUEUE_BYTES:
                full = f"{self._queued_bytes // 1024} KB waiting"
            else:
                try:
                    self._queue.put_nowait(message)
                except queue.Full:
                    full = f"{SEND_QUEUE} messages waiting"
                else:
                    self._pending += 1
                    self._queued_bytes += len(message)
        if full:
            self.drop(full)

    def _send_loop(self) -> None:
        while True:
            message = self._queue.get()
            if message is None or self.dropped:
                return
            with self._state:
                self._sending_since = time.monotonic()
            try:
                self.ws.send(message)
            except (ConnectionClosed, OSError):
                self.drop(None)  # gone, or cut off by the watchdog: nothing more to say
                return
            finally:
                with self._state:
                    self._sending_since = None
                    self._pending -= 1
                    self._queued_bytes -= len(message)

    def blocked_for(self) -> float:
        """How long the send in progress has blocked, in seconds; 0 when none is."""
        with self._state:
            return 0.0 if self._sending_since is None else time.monotonic() - self._sending_since

    def writable(self) -> bool:
        """Whether the socket would take more bytes now. A send that has run long but could go on is
        starved of CPU, or the peer is only slow: not a client that stopped reading."""
        try:
            return bool(select.select([], [self.ws.socket], [], 0)[1])
        except (OSError, ValueError):
            return False

    def drop(self, why: str | None) -> None:
        """Cut this client off: its socket shut (the connection's own thread then ends and the bridge
        forgets it), its sender ended. Once only; ``why`` is logged as the one line, none for a client
        that left by itself."""
        with self._state:
            if self.dropped:
                return
            self.dropped = True
        if why is not None:
            _SERVER_LOG.warning("dropped the client at %s: %s", self.ws.remote_address, why)
        try:
            self.ws.socket.shutdown(socket.SHUT_RDWR)  # unblocks a send in progress; takes no lock
        except OSError:
            pass
        try:
            self._queue.put_nowait(None)
        except queue.Full:  # the sender sees ``dropped`` after its send
            pass

    def stop(self) -> None:
        """The client is leaving: end its sender."""
        with self._state:
            self.dropped = True
        try:
            self._queue.put_nowait(None)
        except queue.Full:
            pass

    def flush(self, timeout: float = 1.0) -> bool:
        """Wait until what was queued has been sent, for a close that must not lose it. False if the
        client is gone or still has some waiting at the timeout."""
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            with self._state:
                if self.dropped:
                    return False
                if self._pending <= 0:
                    return True
            time.sleep(0.002)
        return False

    def json(self, message: dict[str, Any]) -> None:
        # An unmodified RC3 client gets one legacy view, including later rescans.
        if self.ws.request.headers.get("X-PAI-Names") != "robot":
            if message.get("op") == "advertise":
                message = dict(message, channels=[
                    dict(c, topic=_compat.legacy(c["topic"]), schemaName=_compat.schema(c["schemaName"], old=True))
                    for c in message["channels"]
                ])
            elif message.get("op") == "advertiseServices":
                message = dict(message, services=[dict(s, name=_compat.legacy(s["name"])) for s in message["services"]])
        self.send(json.dumps(message))


class FakeBridge:
    def __init__(
        self,
        *,
        capabilities: tuple[str, ...] = ("clientPublish", "services"),
        encodings: tuple[str, ...] = ("json",),
        subprotocol: str | None = SUBPROTOCOL,
        hello: bool = True,
        metadata: dict[str, Any] | None = None,
        pip_page: str | None = None,
        host: str = "127.0.0.1",
        port: int = 0,
        record: bool = True,
        unpublished_for: float = 10.0,
        rescan: float = 2.0,
        fast: bool = False,
        trust: str | None = None,
    ) -> None:
        self.capabilities = list(capabilities)
        self.encodings = list(encodings)
        self.hello = hello
        self.metadata = dict(metadata or {})  # serverInfo's
        self.pip_page = pip_page  # what a plain GET of /pip/ answers, as the bridge serves its wheels
        self.pages: Path | None = None  # a Mirror build's folder: served at /, as the bridge serves Mirror
        self.front_page: str | None = None  # else what a plain GET of / answers
        self.lock = threading.RLock()
        self._ids = itertools.count(1)
        self.channels: dict[int, dict[str, Any]] = {}
        self.kept: dict[str, Any] = {}  # topic -> its kept value, sent first on subscribe
        self.services: dict[int, dict[str, Any]] = {}
        self.camera: Camera | None = None
        self.clients: list[Client] = []
        # What the clients did, for a test to read: kept only while ``record`` (pai sim runs
        # without, as it may run for days: Builder #4's P2 on #9506, every payload kept for ever).
        self.record = record
        self.fast = fast  # quick, for unit tests; else a robot's time, which its parts follow
        self.ops: list[dict[str, Any]] = []  # every JSON message the clients sent, in order
        self.published: list[tuple[str, Any]] = []  # (topic, payload) the clients published
        self.on_emit: list[Any] = []
        self.on_publish: list[Any] = []  # each called with (topic, payload) as a client publishes, as a part of the robot hears it
        self.on_close: list[Callable[[], None]] = []  # each called as the bridge closes, before its clients go
        self.on_leave: list[Callable[[Any], None]] = []  # each called with a client once its connection has ended
        self.calling = threading.local()  # .client: whose service call this thread is answering
        self.calls: list[tuple[str, Any]] = []  # (service, request) the clients called
        self.violations: list[str] = []
        # The topics clients made, as the bridge keeps them (a605cf6700): one nobody publishes on
        # goes ``unpublished_for`` later, at a ``rescan``; one declared latest stays, with its value.
        self.unpublished_for, self.rescan = unpublished_for, rescan
        self._made: dict[str, str] = {}  # topic a client made -> its kind, latest or event
        self._unpublished: dict[str, float] = {}  # one of those no client publishes on -> since when
        self._closed = threading.Event()
        self.refused_topics: dict[str, str] = {"robot/did": "private activity stays on the robot"}  # topic -> why the bus won't take a publisher there
        # Who may speak for the room: with ``trust``, a client that does not open with it in TRUST_HEADER is a
        # program's, and may not publish what the simulated robot says (SIM_SAYS), nor, while a moment a trusted
        # client started plays, what the room says (``judged_topics``) or work the simulator's own services.
        # Without ``trust`` every client may, as before.
        self.trust = trust or None
        self.judging: Callable[[], bool] = lambda: False  # whether a moment that a trusted client started plays now
        self.judged_topics: Callable[[], Any] = frozenset  # what the room says in it (sim_scenes.Player)
        self._server = serve(
            self._handle,
            host,  # 127.0.0.1, or ::1 for a bridge reached over IPv6
            port,  # 0: a free one
            subprotocols=[subprotocol] if subprotocol else None,  # type: ignore[list-item]
            compression=None,
            max_size=16 * 1024 * 1024,  # as lamp-bridge takes (sdk/bridge/src/lib.rs, MOST_MESSAGE)
            process_request=self._http,
            logger=_SERVER_LOG,
            **({"family": socket.AF_INET6} if ":" in host else {}),
        )
        self.port: int = self._server.socket.getsockname()[1]
        self._thread = threading.Thread(target=self._server.serve_forever, daemon=True)
        self._thread.start()
        threading.Thread(target=self._rescanning, name="fake bridge rescan", daemon=True).start()
        threading.Thread(target=self._watching, name="fake bridge watchdog", daemon=True).start()

    # The robot's side: what a test makes happen.

    def add_topic(self, topic: str, schema_name: str = "json", *, kept: Any = None, kind: str | None = None) -> int:
        """A topic appears on the bus (the bridge's rescan found it): advertised to every client,
        with its bus kind as the bridge says it ("lamp_kind": "latest", "event" or "unknown"), or
        without one, as a bridge before it."""
        with self.lock:
            topic = _compat.current(topic)
            channel = {
                "id": next(self._ids),
                "topic": topic,
                "encoding": "json",
                "schemaName": _compat.schema(schema_name),
                "schemaEncoding": "jsonschema",
                "schema": "{}",
            }
            if kind is not None:
                channel["lamp_kind"] = kind
            self.channels[channel["id"]] = channel
            if kept is not None:
                self.kept[topic] = kept
            for client in self.clients:
                client.json({"op": "advertise", "channels": [channel]})
            return channel["id"]

    def remove_topic(self, topic: str) -> None:
        """A topic goes from the bus: unadvertised, and every subscription to it dropped."""
        with self.lock:
            topic = _compat.current(topic)
            ids = [i for i, channel in self.channels.items() if channel["topic"] == topic]
            for i in ids:
                del self.channels[i]
            for client in self.clients:
                client.json({"op": "unadvertise", "channelIds": ids})
                for sub, channel in list(client.subscriptions.items()):
                    if channel in ids:
                        del client.subscriptions[sub]
                        client.ended.add(sub)

    def emit(self, topic: str, payload: Any, *, keep: bool = False) -> None:
        """A message on the bus: to every client subscribed to the topic."""
        data = json.dumps(payload).encode()
        with self.lock:
            topic = _compat.current(topic)
            if keep:
                self.kept[topic] = payload
            for observe in self.on_emit:
                observe(topic, payload)
            ids = {i for i, channel in self.channels.items() if channel["topic"] == topic}
            for client in self.clients:
                if topic == "camera/jpeg" and self.camera and not self.camera.visible(client):
                    continue
                for sub, channel in client.subscriptions.items():
                    if channel in ids:
                        client.send(struct.pack("<BIQ", 0x01, sub, time.time_ns()) + data)

    def add_service(self, name: str, handler: Callable[[Any], Any], service_type: str = "json") -> int:
        with self.lock:
            name = _compat.current(name)
            service = {"id": next(self._ids), "name": name, "type": service_type, "handler": handler}
            self.services[service["id"]] = service
            for client in self.clients:
                client.json({"op": "advertiseServices", "services": [_advertised(service)]})
            return service["id"]

    def remove_service(self, name: str) -> None:
        with self.lock:
            name = _compat.current(name)
            ids = [i for i, service in self.services.items() if service["name"] == name]
            for i in ids:
                del self.services[i]
            for client in self.clients:
                client.json({"op": "unadvertiseServices", "serviceIds": ids})

    def send_all(self, message: dict[str, Any] | bytes) -> None:
        """Any message to every client: a status, a time, an op from a newer server."""
        with self.lock:
            for client in self.clients:
                client.send(message if isinstance(message, bytes) else json.dumps(message))

    def drop_clients(self) -> None:
        """The bridge goes away: every connection closes."""
        with self.lock:
            clients = list(self.clients)
        for client in clients:
            drained = client.flush(0.5)  # what was said before the bridge went still arrives
            if not drained and client.blocked_for() > 0 and not client.writable():
                client.drop(None)  # one that does not read gets no closing handshake to wait on
            else:
                client.ws.close()  # as always: a clean close, not a reset

    def subscribed(self) -> list[str]:
        """The topics clients are subscribed to now, sorted, once per subscription."""
        with self.lock:
            return sorted(
                self.channels[channel]["topic"]
                for client in self.clients
                for channel in client.subscriptions.values()
                if channel in self.channels
            )

    def count(self, op: str) -> int:
        with self.lock:
            return sum(1 for message in self.ops if message.get("op") == op)

    def wait_for(self, ready: Callable[[], Any], timeout: float = 3.0) -> None:
        deadline = time.monotonic() + timeout
        while not ready():
            if time.monotonic() > deadline:
                raise AssertionError("the fake bridge waited in vain")
            time.sleep(0.005)

    def close(self) -> None:
        self._closed.set()
        for closing in list(self.on_close):  # its parts' own ends: programs run, first
            closing()
        self.drop_clients()
        self._server.shutdown()
        self._thread.join(3)

    def rescan_once(self) -> None:
        """As the bridge's rescan (sdk/bridge/src/lib.rs at a605cf6700): a topic a client
        made that no client has published on for ``unpublished_for`` goes, unless it is latest, a
        program's state, whose channel and value stay. A later publisher makes it again."""
        now = time.monotonic()
        with self.lock:
            gone = [
                topic
                for topic, since in self._unpublished.items()
                if now - since >= self.unpublished_for and self._made.get(topic) != "latest"
            ]
            for topic in gone:
                del self._unpublished[topic]
                self._made.pop(topic, None)
                self.kept.pop(topic, None)
                self.remove_topic(topic)

    def _rescanning(self) -> None:
        while not self._closed.wait(self.rescan):
            self.rescan_once()

    def _watching(self) -> None:
        """Drop a client whose one send has blocked for SEND_BLOCKED_FOR: it stopped reading."""
        while not self._closed.wait(0.25):
            with self.lock:
                clients = list(self.clients)
            for client in clients:
                blocked = client.blocked_for()
                if blocked >= SEND_BLOCKED_FOR and not client.writable():
                    client.drop(f"a send blocked for {blocked:.1f} s")

    def _unpublishing(self, topics: set[str]) -> None:
        """Clients stopped publishing on ``topics`` (unadvertised, or gone): those they made that
        no client publishes on now are counted from now. Under the lock."""
        for topic in topics:
            if topic in self._made and not any(
                each["topic"] == topic for client in self.clients for each in client.channels.values()
            ):
                self._unpublished.setdefault(topic, time.monotonic())

    # The server's side of the protocol.

    def _http(self, connection: ServerConnection, request: Any) -> Any:
        """A plain GET on the same port, as the bridge serves pages: /pip/ when it has one."""
        if request.headers.get("Upgrade", "").lower() == "websocket":
            origin = next(iter(request.headers.get_all("Origin")), None)
            if page_allowed(origin, connection.socket.getsockname()):
                return None
            return connection.respond(403, "a browser page of another site\n")
        if request.path == "/pip/" and self.pip_page is not None:
            return _html(connection, self.pip_page)
        path = request.path.split("?", 1)[0]
        if self.pages is not None:
            file = (self.pages / (path.lstrip("/") or "index.html")).resolve()
            if file.is_file() and file.is_relative_to(self.pages.resolve()):
                kind = mimetypes.guess_type(file.name)[0] or "application/octet-stream"
                return Response(200, "OK", Headers({"Content-Type": kind, "Cache-Control": "no-store"}), file.read_bytes())
        elif path == "/" and self.front_page is not None:
            return _html(connection, self.front_page)
        return connection.respond(404, "not here\n")

    def trusted(self, ws: ServerConnection) -> bool:
        """Whether a client opened with the bridge's ``trust`` (TRUST_HEADER): every client is, without one."""
        if self.trust is None:
            return True
        given = ws.request.headers.get(TRUST_HEADER) or "" if ws.request is not None else ""
        return hmac.compare_digest(given.encode(), self.trust.encode())

    def refused_publish(self, client: Client, topic: str) -> str | None:
        """Why this client may not publish on ``topic`` now, or None. A trusted one always may."""
        if client.trusted:
            return None
        if topic in SIM_SAYS or topic.startswith("sim/"):
            return "only the simulated robot says this: a program reads it (the light: light/command; speech: voice/say)"
        if self.judging() and topic in self.judged_topics():
            return "the room says this while a moment is tested: a program reads it and doesn't send it"
        return None

    def refused_call(self, client: Client, name: str, request: Any) -> str | None:
        """Why this client may not call the service ``name`` now, or None: the simulator's own (sim/...), past a
        question (an empty request), while a moment a trusted client started is tested."""
        if client.trusted or not name.startswith("sim/") or request in (None, {}) or not self.judging():
            return None
        return f"{name}: a moment is being tested; try again when it ends"

    def _handle(self, ws: ServerConnection) -> None:
        client = Client(ws)
        client.trusted = self.trusted(ws)
        with self.lock:  # nothing else reaches this client before its hello
            self.clients.append(client)
            if self.hello:
                client.json(
                    {
                        "op": "serverInfo",
                        "name": SIMULATED_BRIDGE,
                        "capabilities": self.capabilities,
                        "supportedEncodings": self.encodings,
                        "metadata": self.metadata,
                        "sessionId": "1",
                    }
                )
                client.json({"op": "advertise", "channels": list(self.channels.values())})
                if "services" in self.capabilities:
                    client.json(
                        {"op": "advertiseServices", "services": [_advertised(s) for s in self.services.values()]}
                    )
        try:
            for message in ws:
                if isinstance(message, str):
                    self._on_text(client, message)
                else:
                    self._on_binary(client, message)
        except ConnectionClosed:
            pass
        finally:
            client.stop()
            with self.lock:
                self.clients.remove(client)
                if self.camera:
                    self.camera.release(client)
                self._unpublishing({each["topic"] for each in client.channels.values()})
            for left in list(self.on_leave):
                left(client)

    def _violation(self, client: Client, text: str, said: str | None = None) -> None:
        """Keep a client's break of the spec, and tell the client in an error status: in the
        bridge's own words where it has some (``said``, from sdk/bridge/src client.rs), else
        ``text``. ``said`` empty sends no status, as the bridge sends none."""
        with self.lock:
            if self.record:
                self.violations.append(text)
        if said != "":
            client.json({"op": "status", "level": 2, "message": text if said is None else said})

    def _on_text(self, client: Client, text: str) -> None:
        try:
            message = json.loads(text)
            op = message["op"]
        except (ValueError, TypeError, KeyError):
            self._violation(client, f"not a JSON object with an op: {text[:80]!r}")
            return
        with self.lock:
            if self.record:
                self.ops.append(message)
            if op == "subscribe":
                self._subscribe(client, message)
            elif op == "unsubscribe":
                for sub in message.get("subscriptionIds", []):
                    if sub in client.subscriptions:
                        del client.subscriptions[sub]
                    elif sub not in client.ended:  # one the server dropped is a fair race
                        self._violation(client, f"unsubscribe of unknown subscription {sub}")
            elif op == "advertise":
                self._client_advertise(client, message)
            elif op == "unadvertise":
                for channel in message.get("channelIds", []):
                    advertised = client.channels.pop(channel, None)
                    client.kinds.pop(channel, None)
                    if advertised is None:
                        self._violation(client, f"unadvertise of unknown client channel {channel}")
                    else:
                        if self.camera and advertised["topic"] in ("camera/jpeg", "sim/camera"):
                            self.camera.release(client)
                        self._unpublishing({advertised["topic"]})
            else:
                self._violation(client, f"unexpected op {op!r}")

    def _subscribe(self, client: Client, message: dict[str, Any]) -> None:
        for each in message.get("subscriptions", []):
            sub, channel = each.get("id"), each.get("channelId")
            if not isinstance(sub, int) or not isinstance(channel, int):
                self._violation(client, f"a subscription without integer ids: {each}")
            elif sub in client.subscriptions:
                self._violation(client, f"subscription id {sub} used twice", f"subscription {sub} is in use already")
            elif sub in client.ended:
                self._violation(client, f"subscription id {sub} used twice")
            elif channel not in self.channels:
                self._violation(client, f"subscribe to unknown channel {channel}", f"there is no channel {channel}")
            elif channel in client.subscriptions.values():
                self._violation(client, f"a second subscription to channel {channel}")
            else:
                client.subscriptions[sub] = channel
                topic = self.channels[channel]["topic"]
                if topic in self.kept:  # the bridge sends the kept value first
                    data = json.dumps(self.kept[topic]).encode()
                    client.send(struct.pack("<BIQ", 0x01, sub, time.time_ns()) + data)

    def _client_advertise(self, client: Client, message: dict[str, Any]) -> None:
        if "clientPublish" not in self.capabilities:
            self._violation(client, "advertise without the clientPublish capability")
            return
        for channel in message.get("channels", []):
            if isinstance(channel.get("topic"), str):
                channel = dict(channel, topic=_compat.current(channel["topic"]))
            cid = channel.get("id")
            if not isinstance(cid, int) or cid in client.channels:
                self._violation(client, f"a client channel id missing or used twice: {channel}")
            elif not isinstance(channel.get("topic"), str) or not channel["topic"]:
                self._violation(client, f"a client channel without a topic: {channel}")
            elif channel.get("encoding") not in self.encodings:
                self._violation(client, f"a client channel in an encoding not offered: {channel}")
            elif not isinstance(channel.get("schemaName"), str):
                self._violation(client, f"a client channel without a schemaName: {channel}")
            elif channel["topic"] in self.refused_topics:
                # As lamp-bridge (sdk/bridge/src/client.rs, advertise): the bus would not take a
                # publisher there, so it says why in an error status and takes no channel.
                client.refused.add(cid)
                client.json({"op": "status", "level": 2, "message": f"{channel['topic']}: {self.refused_topics[channel['topic']]}"})
            elif (why := self._kind_refused(channel)) is not None:
                client.refused.add(cid)  # as lamp-bridge at 9df893894e (#9491): said, no channel
                client.json({"op": "status", "level": 2, "message": why})
            else:
                client.channels[cid] = channel
                client.kinds[cid] = self._kind_of(channel)
                self._unpublished.pop(channel["topic"], None)  # published on again

    def _declared(self, topic: str) -> str | None:
        """The kind the bus has ``topic`` as: its channel's lamp_kind, if there is one."""
        return next((each.get("lamp_kind") for each in self.channels.values() if each["topic"] == topic), None)

    def _kind_of(self, channel: dict[str, Any]) -> str:
        """The kind a client channel publishes as, as lamp-bridge resolves it (client.rs advertise,
        at 9df893894e): its own lamp_kind, else latest where the topic is declared latest (a
        program's plain publish on room/presence: Builder #4's P2 on #9506), else event."""
        asked = channel.get("lamp_kind")
        if asked in ("latest", "event"):
            return asked
        return "latest" if self._declared(channel["topic"]) == "latest" else "event"

    def _kind_refused(self, channel: dict[str, Any]) -> str | None:
        """Why lamp-bridge refuses a client channel's ``lamp_kind`` (#9491, first/kit-topics at
        9df893894e, client.rs advertise): a word but latest or event, or the other kind than the
        bus declares the topic. None when it takes it (no lamp_kind: the bus's own, else event)."""
        asked = channel.get("lamp_kind")
        if asked is None:
            return None
        if asked not in ("latest", "event"):
            return f"channel {channel['id']}: lamp_kind is latest or event, not {asked}"
        declared = self._declared(channel["topic"])
        if asked == "latest" and declared == "event":
            return f"{channel['topic']} is declared event: it keeps no value"
        if asked == "event" and declared == "latest":
            return f"{channel['topic']} is declared latest: it keeps its value"
        return None

    def _on_binary(self, client: Client, data: bytes) -> None:
        if not data:
            self._violation(client, "an empty binary message")
        elif data[0] == 0x01 and len(data) >= 5:  # client message data
            (channel,) = struct.unpack_from("<I", data, 1)
            advertised = client.channels.get(channel)
            if advertised is None and channel in client.refused:  # as the bridge warns
                client.json({"op": "status", "level": 1, "message": f"channel {channel} was not advertised"})
                return
            if advertised is None:
                self._violation(client, f"message data on unadvertised client channel {channel}")
                return
            try:
                payload = json.loads(data[5:])
            except ValueError:
                self._violation(client, "a published message that is not JSON")
                return
            topic = advertised["topic"]
            why = self.refused_publish(client, topic)
            if why is not None:  # said once a channel, dropped every time: before the room, the goals or a recorder
                if channel not in client.refused_said:
                    client.refused_said.add(channel)
                    client.json({"op": "status", "level": 2, "message": f"{topic}: {why}"})
                return
            kind = client.kinds.get(channel, "event")  # latest: a topic it keeps the newest of (#9491)
            with self.lock:
                if self.camera and self.camera.receive(client, topic, payload):
                    return
                if self.record:
                    self.published.append((topic, payload))
                # The bridge puts it on the bus; its next rescan finds a new topic (here at once).
                if not any(c["topic"] == topic for c in self.channels.values()):
                    self.add_topic(topic, advertised["schemaName"], kind=kind)
                    self._made[topic] = kind
            self.emit(topic, payload, keep=kind == "latest")
            for hear in list(self.on_publish):
                hear(topic, payload)
        elif data[0] == 0x02 and len(data) >= 13:  # service call request
            service_id, call_id, length = struct.unpack_from("<III", data, 1)
            encoding = data[13 : 13 + length].decode()
            service = self.services.get(service_id)
            failure = {"op": "serviceCallFailure", "serviceId": service_id, "callId": call_id}
            if service is None:  # the bridge fails the call, and says nothing else
                self._violation(client, f"a call to unknown service {service_id}", "")
                client.json(dict(failure, message="there is no such service"))
                return
            if encoding not in self.encodings:
                self._violation(client, f"a call in an encoding not offered: {encoding}")
                client.json(dict(failure, message="encoding not supported"))
                return
            try:
                request = json.loads(data[13 + length :])
            except ValueError:
                self._violation(client, "a service request that is not JSON")
                client.json(dict(failure, message="not JSON"))
                return
            why = self.refused_call(client, service["name"], request)
            if why is not None:
                client.json(dict(failure, message=why))
                return
            with self.lock:
                if self.record:
                    self.calls.append((service["name"], request))
            threading.Thread(
                target=self._answer, args=(client, service, call_id, encoding, request), daemon=True
            ).start()
        else:
            self._violation(client, f"a binary message the spec has no client opcode for: {data[:5]!r}")

    def _answer(self, client: Client, service: dict[str, Any], call_id: int, encoding: str, request: Any) -> None:
        self.calling.client = client
        try:
            response = service["handler"](request)
        except Exception as e:
            client.json({"op": "serviceCallFailure", "serviceId": service["id"], "callId": call_id, "message": str(e)})
            return
        if response is NO_ANSWER:
            return
        name = encoding.encode()
        header = struct.pack("<BIII", 0x03, service["id"], call_id, len(name))
        client.send(header + name + json.dumps(response).encode())


def _advertised(service: dict[str, Any]) -> dict[str, Any]:
    def schema(part: str) -> dict[str, Any]:
        name = f"{service['type']}_{part}"
        return {"encoding": "json", "schemaName": name, "schemaEncoding": "jsonschema", "schema": "{}"}

    return {
        "id": service["id"],
        "name": service["name"],
        "type": service["type"],
        "request": schema("Request"),
        "response": schema("Response"),
    }


# The robot's parts on a FakeBridge, as the robot says them.

PRESENCE = {"someone": True, "nobody_s": 0, "by": "face"}
JOINTS = {  # as pai-body names them on the bus, in its servos' order
    "name": ["base_yaw", "shoulder", "elbow", "head_roll", "head_pitch"],
    "position": [0.1, -0.2, 0.3, 0.0, 0.05],
    "velocity": [],
    "effort": [],
    "commanded": [],
}
# A standing lamp's body/limits and joints, as a real robot said them (2 Dec, 22:40): the base turns
# 480 counts each way from home, the head's pitch 150 up and 15 down, its roll 1; the arm's degrees
# count from its stand. joint_states' positions are radians from each encoder's middle (2048).
LIMITS = {
    "joints": [
        {"name": "base_yaw", "min": 1564, "max": 2524, "home": 2044},
        {"name": "shoulder", "min": 1628, "max": 3061, "folded": 2048, "stand": 2641},
        {"name": "elbow", "min": 1628, "max": 2999, "folded": 2048, "stand": 2579},
        {"name": "head_roll", "min": 2046, "max": 2048, "home": 2047},
        {"name": "head_pitch", "min": 1864, "max": 2029, "home": 2014},
    ],
    "speed": 300.0, "acceleration": 1800.0, "force": 600, "heat_stop": 69, "stands": True,
}
# How far a product lamp's body takes a move sent whole, counts each side of standing, in
# body/limits' order of joints (base yaw, shoulder, elbow, head roll, head pitch): crates/body's
# moves::FARTHEST ([200, 200, 250, 350, 350] in a move's order: pitch, roll, yaw, shoulder, elbow)
# with the base's yaw at its --reach 250 (Reach::today). A frame past it is refused as the body
# refuses it (check_reach), in its words: MOVE_REFUSED, then why (pai-body's Heard::Refused).
PRODUCT_REACH = (250, 350, 350, 200, 200)
MOVE_REFUSED = "a move this body cannot play"
# The same lamp's body/limits from a body that says each joint's move reach (#9484, first/kit-
# drop-why at 61f547d774: bus_out.rs body_limits, msgs JointReach): what a move sent is held to,
# counts each side of standing, `low` toward fewer (the head's pitch: up). The product's today's
# reach, PRODUCT_REACH: wider than min and max for the head's pitch (200 against 150 up), narrower
# for the base (250 against the gaze's 480).
LIMITS_WITH_REACH = {
    **LIMITS,
    "joints": [
        {**joint, "reach": {"low": reach, "high": reach}}
        for joint, reach in zip(LIMITS["joints"], PRODUCT_REACH)
    ],
}
# With the app's reach (the reach map read and holding): 90% of each joint's own
# range from the pose, each side its own (moves.rs Reach::of_hardware; the body's own test's
# numbers), and app_reach true.
LIMITS_APP_REACH = {
    **LIMITS,
    "joints": [
        {**joint, "reach": {"low": low, "high": high}}
        for joint, (low, high) in zip(LIMITS["joints"], ((150, 150), (918, 378), (870, 378), (15, 15), (400, 1000)))
    ],
    "app_reach": True,
}
# The stand the robot behind tools/guide-parity's recordings ends in (8 Dec): within 1.4 degrees of
# each of its 28 programs' end poses.
STANDING = {
    "name": ["base_yaw", "shoulder", "elbow", "head_roll", "head_pitch"],
    "position": [-0.055, 0.891, 0.773, 0.02, -0.402],
    "velocity": [], "effort": [], "commanded": [],
}


def lamp_bridge(**options: Any) -> FakeBridge:
    """A fake bridge with some of a robot's topics (two keeping a value) and services."""
    bridge = FakeBridge(**options)
    bridge.add_topic("room/presence", "pai_msgs/RoomPresence", kept=PRESENCE, kind="latest")
    bridge.add_topic("body/joint_states", "pai_msgs/JointState", kind="latest")
    bridge.add_topic("air/state", "pai_msgs/AirState", kept={"co2_ppm": 612}, kind="latest")
    bridge.add_topic("voice/heard", "pai_msgs/Speech", kind="event")
    bridge.add_topic("tasks/status", "pai_msgs/TaskStatus", kept={"store_id": STORE, "run": 1, "tasks": []}, kind="latest")
    if "services" in bridge.capabilities:
        bridge.add_service("voice/say", lambda request: _say(bridge, request))
        bridge.add_service("body/mood", lambda request: {"sent": True})
        bridge.add_service("think/fast", _think_fast)
    return bridge


def mirror_pages() -> Path | None:
    """Mirror's built pages for pai sim: the wheel's pai/mirror, else a PhysicalAI checkout's
    sdk/apps/mirror/dist; None when neither is here."""
    here = Path(__file__).resolve().parent
    for pages in (here / "mirror", here.parents[2] / "apps" / "mirror" / "dist"):
        if (pages / "index.html").is_file():
            return pages
    return None


def presence_said(bridge: FakeBridge, every: float = 1.0) -> None:
    """room/presence said again every second, as the eyes say it (at least every 1 s): the kept
    value, a program's own publish included, so listen("room/presence", timeout=3), the guide's
    freshness check, holds on the simulated robot too."""

    def say() -> None:
        while not bridge._closed.wait(every):
            with bridge.lock:
                kept = bridge.kept.get("room/presence")
            if kept is not None:
                bridge.emit("room/presence", kept)

    threading.Thread(target=say, name="simulated presence", daemon=True).start()


# A say on a robot, answered once said: about 1 s and 0.06 s a character (Mac 3, 3 Dec: 13.7 s for
# a two-sentence plan, 4.6 s for a short line).
SAY_SECONDS, SAY_SECONDS_A_CHARACTER = 1.0, 0.06


# The voice's own checks of a say (crates/voice say.rs parse_from), in its words.
SAY_FIELDS = ("note", "text", "from", "sound", "clip", "recording", "cue")
SAY_ONE_OF = "exactly one of note, text, from, sound, clip, recording and cue"
SAY_WORDS = "note or text is 1 to 900 bytes, with no control characters"


def _say(bridge: FakeBridge, request: dict[str, Any], *, wait: bool = True) -> dict[str, Any]:
    """voice/say as the voice answers it. A request without exactly one of its fields, or with
    empty, long or control-character text, is refused in the voice's words. Otherwise it is said
    in a robot's time, or at once on a fast bridge."""
    given = [field for field in SAY_FIELDS if request.get(field) is not None]
    if len(given) != 1:
        return {"outcome": "refused", "why": SAY_ONE_OF}
    words = request[given[0]]
    if given[0] in ("note", "text") and not (
        isinstance(words, str) and words.strip() and len(words.encode()) <= 900
        and not any(unicodedata.category(char) == "Cc" for char in words)
    ):
        return {"outcome": "refused", "why": SAY_WORDS}
    if given[0] == "text":
        bridge.emit("voice/said", {"text": words, "finished": True})
    if wait and not bridge.fast and isinstance(words, str):
        time.sleep(SAY_SECONDS + SAY_SECONDS_A_CHARACTER * len(words))
    return {"outcome": "spoken"}


def _think_fast(request: dict[str, Any]) -> dict[str, Any]:
    """think/fast as pai-tasks' think socket answers it, the bridge passing the request on as it
    came: one without a prompt that says something, or with a field it hasn't, is refused before
    any model is asked ({"error": "invalid_request"}), as pai doctor's probe, {}, is."""
    prompt, system, persona = request.get("prompt"), request.get("system"), request.get("persona", True)
    if (
        not isinstance(prompt, str)
        or not prompt.strip()
        or not (system is None or isinstance(system, str))
        or not isinstance(persona, bool)
        or set(request) - {"prompt", "system", "persona"}
    ):
        return {"error": "invalid_request"}
    return {"text": "This is a stand-in answer: no model runs on the simulated robot."}


def expression(asleep: bool) -> dict[str, Any]:
    """expression/state as Expression says it (pai_msgs/ExpressionState)."""
    return {
        "stamp": {"clock_id": "boot-1203", "at_us": 5_000_000_000, "seq": 1}, "enabled": True,
        "behaviours": ["sleeping"] if asleep else ["breathing"],
        "missing": [], "warnings": [], "body": True, "light": True, "asleep": asleep,
    }


# How long the body's own gestures take, as crates/body's clips play them (src/clips/data.rs): a
# folded lamp stands first, 6.6 s more (Mac 3, 3 Dec: stretching 13.1 s, its 6.5 s and the stand).
GESTURE_SECONDS = {"nod": 3.1, "headshake": 5.1, "greeting": 5.0, "laugh": 4.4, "shy": 6.0, "stretching": 6.5}
STAND_UP_SECONDS = 6.6
# body/joint_states as the body says them, 12.5 a second (a robot: 13), each list in this joints'
# order; at rest, the efforts the reference's lamp sent. Each gesture moves the joints roughly as
# its clip does: the most it takes each from standing (counts, these joints' order), swung this
# many times over the gesture (a half: out and back). A move's frames go exactly, in its order of
# joints (head pitch, head roll, base yaw, shoulder, elbow).
JOINT_STATES_EVERY = 0.08
JOINT_NAMES = ["base_yaw", "shoulder", "elbow", "head_roll", "head_pitch"]
RESTING_EFFORT = [0.028, 0.0, 0.0, 0.028, 0.036]
GESTURE_MOTION = {
    "nod": ((0, 70, 100, 0, 100), 2.0),
    "headshake": ((80, 0, 0, 130, 0), 3.0),
    "greeting": ((0, 220, 150, 0, -120), 0.5),
    "laugh": ((0, -110, 30, 0, -130), 3.0),
    "shy": ((40, 115, 80, 0, 100), 0.5),
    "stretching": ((0, 300, 340, 0, -110), 0.5),
}
_RADIANS_A_COUNT = 2 * math.pi / 4096
# Where a mood holds the standing joints off (radians, joint_states' order), as crates/body's poses
# go: listening head up and tilted, thinking a look away and up, reading head down. A mood goes
# stale 1.5 s after it was last said (MOOD_STALE); a face is let go 6 s after it was last seen, and
# followed only while listening or speaking (gaze.rs).
_MOOD_POSE = {"listening": (0.0, 0.0, 0.0, 0.14, -0.12), "thinking": (0.15, 0.0, 0.0, 0.0, -0.15),
              "reading": (0.0, 0.0, 0.0, 0.0, 0.2)}
_MOOD_SECONDS, _FACE_SECONDS = 1.5, 6.0
_MOVE_TO_STATE = (4, 3, 0, 1, 2)  # a move frame's joints, by their place in joint_states


def _mark(request: Any) -> str:
    """A refused move's mark, as pai-body tells it with the drop (crates/body moves.rs mark):
    FNV-1a over the datagram, here the request as the bridge passes it on (compact JSON), as hex."""
    mark = 0xCBF29CE484222325
    for byte in json.dumps(request, separators=(",", ":"), sort_keys=True, ensure_ascii=False).encode():
        mark = ((mark ^ byte) * 0x100000001B3) % (1 << 64)
    return f"{mark:016x}"


# A robot answers body/mood and body/gaze {"sent": true} whatever they hold, and its body then drops
# what it cannot read. The simulated robot refuses that instead, so a mistake shows (devx round 3).
_IGNORED = "a robot would take this and do nothing: "
_MOODS = ("resting", "listening", "thinking", "speaking", "reading")
_MOOD_FORMS = {  # each form's fields, as pai-body reads its datagram (bin/pai-body.rs, moves.rs)
    "gesture": ("gesture", "source", "priority", "replace", "lively"),
    "move": ("move", "source", "priority", "replace", "lively"),
    "mood": ("mood", "level", "toward"),
    "quiet": ("quiet",),
}


def _mood_wrong(request: Any, gestures: Sequence[str] = GESTURES) -> str | None:
    """Why pai-body would not read this body/mood request; None when it would."""
    form = next((form for form in _MOOD_FORMS if isinstance(request, dict) and form in request), None)
    if form is None:
        return "body/mood takes a gesture, a mood with its level, or a move"
    extra = sorted(set(request) - set(_MOOD_FORMS[form]))
    if extra:
        return f"a {form} has no {', '.join(extra)}"
    if form == "gesture" and not isinstance(request["gesture"], str):
        return "gesture is a name, such as nod"
    if form == "quiet" and not isinstance(request["quiet"], bool):
        return "quiet is true or false"
    if form == "mood":
        level, toward = request.get("level"), request.get("toward")
        if request["mood"] not in _MOODS:
            return (f"mood is one of {', '.join(_MOODS)}; for a movement, did you mean "
                    f'"gesture"? It is one of {", ".join(gestures)}')
        if type(level) is not int or not 0 <= level <= 255:
            return "a mood needs level, 0 to 255"
        if toward is not None and type(toward) not in (int, float):
            return "toward is a number"
    if request.get("source") is not None and not isinstance(request["source"], str):
        return "source is a string"
    if request.get("priority") not in (None, "idle", "skill", "conversation", "safety", "person"):
        return "priority is one of idle, skill, conversation, safety, person"
    for flag in ("replace", "lively"):
        if flag in request and not isinstance(request[flag], bool):
            return f"{flag} is true or false"
    return None


class FakeBody:
    """The body behind the bridge's body/mood (PhysicalAI crates/body; DESIGN: "returns {"sent":true}
    (the result shows on body/gesture)"): a gesture ({"gesture": "nod"}) or a move ({"move":
    {"name", ...}}) is answered {"sent": true}, and the body's word on it follows on body/gesture,
    an event: began, then over; or dropped, as a robot asleep drops it seconds later, with "why"
    only under the body's arbitration, and, from #9484's body on, "reason", last, whatever its
    switches (pai_msgs/BodyGesture). The body's own gestures come there too. Its limits, its
    joints and whether the robot sleeps are kept values, as a robot keeps them: body/limits,
    body/joint_states, expression/state and expression/sleep_claim (night-sleep on). Each takes a
    lamp's time (GESTURE_SECONDS, a move's frames, a folded lamp's stand first) unless the bridge,
    or ``fast``, is fast. Its body/limits, as a product lamp's today, name no gestures and no reach
    unless ``limits`` does (LIMITS_WITH_REACH, LIMITS_APP_REACH). A move with a frame past a
    joint's reach (body/limits' where it says one, else the product's, PRODUCT_REACH) is dropped as
    it is read, as a robot's body drops it: no began, and why in the body's words (a dry run, 3 Dec:
    pai sim played a yaw of 341 counts that a robot refuses past 250). So is a gesture it hasn't:
    body/limits' names, else the product's six (GESTURES)."""

    def __init__(
        self,
        bridge: FakeBridge,
        *,
        fast: bool | None = None,
        folded: bool = False,
        drop: bool = False,
        why: str | None = None,
        reason: str | None = None,
        asleep: bool = False,
        silent: bool = False,
        after: float = 0.05,
        stale: bool = False,
        flood: int = 0,
        limits: dict[str, Any] = LIMITS,
    ) -> None:
        self.bridge = bridge
        self.fast = bridge.fast if fast is None else fast
        self.folded = folded  # stands up first, at its first gesture or move
        # What the body is playing: (began, stand's seconds, a gesture's name or a move, seconds)
        self._motion: tuple[float, float, Any, float] | None = None
        self._was: list[float] | None = None  # the joints at the last state said
        self._mood_now: tuple[str, float] = ("resting", 0.0)  # the mood, and until when
        self._face: tuple[float, float, float] = (0.0, 0.0, 0.0)  # yaw and pitch toward it, until when
        self._eased = [0.0] * 5
        bridge.body = self  # body/gaze (sim_services) looks through it
        self.drop, self.why, self.reason, self.silent, self.after = drop, why, reason, silent, after
        self.fields: dict[str, Any] | None = None  # a drop's message past name and state, exactly, when set
        self.stale = stale  # an earlier send of the same name is told of first: its over
        # Builder #3's #9429 case: this many events at once before the answer, the first this
        # one's drop (held by a hand), then others', then a began and an over of the same name.
        self.flood = flood
        self.told = threading.Event()  # it has said its word on the last request
        self.asked: list[Any] = []
        bridge.add_topic("body/gesture", "pai_msgs/BodyGesture", kind="event")
        bridge.add_topic("body/limits", "pai_msgs/BodyLimits", kept=limits, kind="latest")
        bridge.kept["body/joint_states"] = STANDING
        bridge.add_topic("expression/state", "pai_msgs/ExpressionState", kept=expression(asleep), kind="latest")
        bridge.add_topic("expression/sleep_claim", "pai_msgs/ExpressionSleepClaim", kept={"skill": "night-sleep", "on": True}, kind="latest")
        bridge.remove_service("body/mood")
        self.mood_id = bridge.add_service("body/mood", self._mood)
        if not self.fast:  # the robot's clock goes on, said every 200 ms, as Expression says it
            threading.Thread(target=self._clock, name="simulated robot clock", daemon=True).start()
            bridge.kept["body/joint_states"] = self._joint_state(time.monotonic())  # whole, from the first
            threading.Thread(target=self._joints, name="simulated joints", daemon=True).start()

    def _posture(self, now: float) -> tuple[list[float], bool]:
        """Where each joint is now (radians, joint_states' order), and whether the body moves."""
        standing = list(STANDING["position"])
        folded = [standing[0], 0.0, 0.0, standing[3], standing[4]]  # shoulder and elbow at their middles
        motion = self._motion
        if motion is None:
            if self.folded:
                return folded, False
            return self._attending(standing, now)
        began, stand, what, seconds = motion
        t = now - began
        if t < stand:  # standing up first: the arm unfolds
            share = t / stand
            return [f + (s - f) * share for f, s in zip(folded, standing)], True
        t -= stand
        offsets = [0.0] * 5
        if isinstance(what, dict):  # a move: its frames, in counts from standing, step_ms apart
            frames, step = what["frames"], what["step_ms"] / 1000
            at = min(t / step, len(frames) - 1) if step > 0 else 0
            before, share = int(at), at - int(at)
            after = min(before + 1, len(frames) - 1)
            for joint in range(5):
                counts = frames[before][joint] + (frames[after][joint] - frames[before][joint]) * share
                offsets[_MOVE_TO_STATE[joint]] = counts * _RADIANS_A_COUNT
        elif what in GESTURE_MOTION and seconds > 0:
            most, swings = GESTURE_MOTION[what]
            wave = math.sin(2 * math.pi * swings * min(t, seconds) / seconds)
            offsets = [counts * _RADIANS_A_COUNT * wave for counts in most]
        return [s + o for s, o in zip(standing, offsets)], True

    def mood_now(self, now: float) -> str:
        mood, until = self._mood_now
        return mood if now < until else "resting"

    def looks(self, face: dict[str, Any] | None) -> bool:
        """A face seen (body/gaze), or none: whether the robot turns to it, as it does only while it
        listens or speaks."""
        now = time.monotonic()
        if face is None or self.mood_now(now) not in ("listening", "speaking") or self.folded:
            if face is None:
                self._face = (0.0, 0.0, 0.0)
            return False
        yaw, pitch = (max(-1.0, min(1.0, float(face[axis]))) for axis in ("x", "y"))
        self._face = (0.25 * yaw, 0.15 * pitch, now + _FACE_SECONDS)
        return True

    def _attending(self, standing: list[float], now: float) -> tuple[list[float], bool]:
        """Standing, off by its mood and the face it follows, eased there a step at a time."""
        wanted = list(_MOOD_POSE.get(self.mood_now(now), (0.0,) * 5))
        yaw, pitch, until = self._face
        if now < until:
            wanted[0] += yaw
            wanted[4] += pitch
        moving = any(abs(want - have) > 0.002 for want, have in zip(wanted, self._eased))
        self._eased = [have + (want - have) * 0.35 if moving else want for want, have in zip(wanted, self._eased)]
        return [s + o for s, o in zip(standing, self._eased)], moving

    def _joint_state(self, now: float) -> dict[str, Any]:
        """body/joint_states now: names, positions, velocities, efforts and what each joint was
        last asked, following what the body plays."""
        position, moving = self._posture(now)
        if getattr(self, "held", False):
            position[0] += 0.07
        was, self._was = self._was, position
        velocity = [0.0] * 5 if was is None else [(p - w) / JOINT_STATES_EVERY for p, w in zip(position, was)]
        effort = [0.12] * 5 if moving else list(RESTING_EFFORT)
        return {"name": list(JOINT_NAMES), "position": position, "velocity": velocity, "effort": effort,
                "commanded": list(position)}

    def _joints(self) -> None:
        """body/joint_states, 12.5 a second, as the body says them."""
        due = time.monotonic() + JOINT_STATES_EVERY
        # By the clock, not wait after wait: where timers wake late (macOS), the rate holds.
        while not self.bridge._closed.wait(max(0.0, due - time.monotonic())):
            self.bridge.emit("body/joint_states", self._joint_state(time.monotonic()), keep=True)
            due = max(due + JOINT_STATES_EVERY, time.monotonic())

    def _clock(self) -> None:
        began = time.monotonic()
        while not self.bridge._closed.wait(0.2):
            with self.bridge.lock:
                state = self.bridge.kept.get("expression/state")
                if not isinstance(state, dict):
                    continue
                stamp = dict(state["stamp"], at_us=5_000_000_000 + int((time.monotonic() - began) * 1e6), seq=state["stamp"]["seq"] + 1)
                said = dict(state, stamp=stamp)
            self.bridge.emit("expression/state", said, keep=True)

    def known_to(self, conn: Lamp) -> FakeBody:
        """Wait until a connection made before the body came sees it: its body/mood and topics."""
        deadline = time.monotonic() + 3
        while not (
            conn._service_of.get("body/mood") == self.mood_id
            and all(topic in conn._channel_of for topic in ("body/gesture", "body/limits", "expression/sleep_claim"))
        ):
            assert time.monotonic() < deadline, "the connection never saw the body"
            time.sleep(0.005)
        return self

    def sleeps(self, asleep: bool) -> None:
        with self.bridge.lock:
            stamp = self.bridge.kept["expression/state"]["stamp"]
            self.bridge.kept["expression/state"] = dict(expression(asleep), stamp=stamp)

    def _mood(self, request: dict[str, Any]) -> dict[str, Any]:
        if self.bridge.record:
            self.asked.append(request)
        known = (self.bridge.kept.get("body/limits") or {}).get("gestures") or GESTURES
        wrong = _mood_wrong(request, known)
        if wrong:
            raise ValueError(f"{_IGNORED}{wrong}")
        if "mood" in request:
            self._mood_now = (request["mood"], time.monotonic() + _MOOD_SECONDS)
        move = request.get("move")
        name = request.get("gesture") or (move.get("name") if isinstance(move, dict) else None)
        # The body's gestures: body/limits' names (#9484), else the product's six. A Mac 3 run (3 Dec):
        # pai sim played "moonwalk". A name the body hasn't is dropped as it is read, with the
        # body's reason (first/kit-drop-why at 9582b16a8f).
        if request.get("gesture") is not None and name not in known:
            said = {"name": name, "state": "dropped", "reason": "not a gesture this body has"}
            threading.Thread(target=self.bridge.emit, args=("body/gesture", said), daemon=True).start()
            return {"sent": True}
        refused = self._refused(move) if isinstance(move, dict) and isinstance(name, str) else None
        if refused is not None:
            # Refused as it is read (pai-body's Heard::Refused, #8999): told on body/gesture as a
            # drop, why in the body's words, with its datagram's mark; body/mood took it all the same.
            said = {"name": name, "state": "dropped", "why": f"dropped: {MOVE_REFUSED}: {refused}", "mark": _mark(request)}
            threading.Thread(target=self.bridge.emit, args=("body/gesture", said), daemon=True).start()
            return {"sent": True}
        if name and self.flood:
            self.bridge.emit("body/gesture", {"name": name, "state": "dropped", "why": "dropped: held by a hand"})
            for _ in range(self.flood - 3):
                self.bridge.emit("body/gesture", {"name": "idle", "state": "began"})
            self.bridge.emit("body/gesture", {"name": name, "state": "began"})
            self.bridge.emit("body/gesture", {"name": name, "state": "over"})
        elif name and not self.silent:
            threading.Thread(target=self._play, args=(name, request), daemon=True).start()
        return {"sent": True}

    def _reach(self) -> list[tuple[int, int]]:
        """How far a move may take each joint, (toward fewer counts, toward more) from standing, in a
        move's order of joints: body/limits' reach where it says one, else the product's."""
        limits = self.bridge.kept.get("body/limits")
        said = {
            joint.get("name"): joint.get("reach")
            for joint in (limits.get("joints") or [] if isinstance(limits, dict) else [])
            if isinstance(joint, dict)
        }
        product = dict(zip(JOINT_NAMES, PRODUCT_REACH))
        reach = []
        for joint in MOVE_JOINTS:
            each = said.get(joint)
            if isinstance(each, dict) and isinstance(each.get("low"), int) and isinstance(each.get("high"), int):
                reach.append((each["low"], each["high"]))
            else:
                reach.append((product[joint], product[joint]))
        return reach

    def _refused(self, move: dict[str, Any]) -> str | None:
        """Why the body refuses a move sent whole for its reach, as crates/body's check_reach says
        it: the first frame (counted from the first, 0) that takes a joint (by its place in a
        move's frames) farther than its reach on that side. None when it takes it, or the frames
        aren't a move's (the body's other checks are move_request()'s, before anything is sent)."""
        frames, reach = move.get("frames"), self._reach()
        if not isinstance(frames, list):
            return None
        for at, frame in enumerate(frames[1:], start=1):
            if not (isinstance(frame, list) and len(frame) == 5):
                return None
            for joint, offset in enumerate(frame):
                if not isinstance(offset, int) or isinstance(offset, bool):
                    return None
                side = reach[joint][0] if offset < 0 else reach[joint][1]
                if abs(offset) > side:
                    whose = ", this robot's yaw reach (--reach)" if joint == 2 else ", this robot's reach"
                    return f"move {json.dumps(move.get('name'))}: frame {at} takes joint {joint} {offset} counts, farther than {side}{whose}"
        return None

    def _takes(self, name: str, request: dict[str, Any]) -> float:
        """How long the body plays it, a folded lamp's stand first: none when fast. What it plays
        is noted, for body/joint_states to follow."""
        if self.fast:
            return 0.0
        move = request.get("move")
        if isinstance(move, dict) and isinstance(move.get("frames"), list) and isinstance(move.get("step_ms"), int):
            seconds = max(0, len(move["frames"]) - 1) * move["step_ms"] / 1000
            what: Any = move
        else:
            seconds = GESTURE_SECONDS.get(name, 3.0)
            what = name
        stand = STAND_UP_SECONDS if self.folded else 0.0
        self._motion = (time.monotonic(), stand, what, seconds)
        self.folded = False
        return stand + seconds

    def _play(self, name: str, request: dict[str, Any]) -> None:
        if self.stale:
            self.bridge.emit("body/gesture", {"name": name, "state": "over"})
        time.sleep(self.after)
        self.bridge.emit("body/gesture", {"name": "idle", "state": "began"})  # the body's own
        self._begin(name, request)

    def begin_example(self, name: str) -> None:
        """Start on the scene tick. Motion still finishes on the body's own clock."""
        self._begin(name, {"gesture": name}, background=True)

    def _begin(self, name: str, request: dict[str, Any], background: bool = False) -> None:
        if getattr(self, "held", False):
            self.bridge.emit("body/gesture", {"name": name, "state": "dropped", "why": "dropped: held by a hand"})
            return
        if self.drop:  # why, then reason last, as the body orders its fields
            said = {**({"why": self.why} if self.why else {}), **({"reason": self.reason} if self.reason else {})}
            said = said if self.fields is None else self.fields
            self.bridge.emit("body/gesture", {"name": name, "state": "dropped", **said})
            self.told.set()
            return
        self.bridge.emit("body/gesture", {"name": name, "state": "began"})
        duration = self.after + self._takes(name, request)
        if background:
            threading.Thread(target=self._finish, args=(name, duration), daemon=True).start()
        else:
            self._finish(name, duration)

    def _finish(self, name: str, duration: float) -> None:
        time.sleep(duration)
        self._motion = None  # standing again
        self.bridge.emit("body/gesture", {"name": name, "state": "over"})
        self.told.set()


# The person's own light, the ring's base setting (light/state): the one a robot begins with
# before anyone has asked for a light (crates/voice ring_light.rs `first`);
# what the ring shows said every RING_TICK s (1.2 a second on a robot), light/reached again every
# RING_REPEAT of them (about 4 s).
BASE_LIGHT = {"on": True, "colour": "warm", "level": 1}
RING_TICK, RING_REPEAT = 0.8, 5
# The executive's functions the simulated robot serves, its light's seven, as actions/tools says
# them on a robot with a light (crates/actions lib.rs): their names, and what the voice's model is
# told of each.
LIGHT_TOOLS = [
    {"name": "light_on", "description": "Switch your own light on, when someone asks for light and names no colour."},
    {"name": "light_off", "description": "Switch your own light off."},
    {
        "name": "light_colour",
        "description": (
            "Your light can change colour: set your own light to one of its colours by name: white, warm (a warm "
            "white), orange, yellow, red, pink, purple (violet), blue, cyan or green. White and warm are colours here, "
            'not brightness: "make your light white" is white, and a bare "make it warm" or "warm light" is warm. For '
            'a step from where it is, "warmer", "cooler", or a little, a bit, a touch or slightly warm(er) or cool(er), '
            "use light_warmer or light_cooler."
        ),
        "parameters": {"type": "object", "properties": {"colour": {"type": "string", "enum": list(COLOURS)}}, "required": ["colour"]},
    },
    {
        "name": "light_brighter",
        "description": (
            "Make your own light a step brighter, keeping its colour, when someone asks for more light or to turn the "
            "light up. Not for white or whiter: white is a colour (light_colour, or light_cooler for a step). Not for "
            '"turn yourself up": that is your voice (volume_up).'
        ),
    },
    {
        "name": "light_dimmer",
        "description": (
            "Make your own light a step dimmer, keeping its colour, when someone says it is too bright or harsh, or asks "
            'for it softer, a touch softer, gentler or lower, or to turn the light down. "Softer" with nothing said of '
            'your voice or sound is your light. Not for "turn yourself down": that is your voice (volume_down).'
        ),
    },
    {
        "name": "light_warmer",
        "description": (
            "Make your own light a step warmer in tone (white, then warm, then orange), keeping its brightness, when "
            "someone asks for it warmer, cosier or more golden, or a little, a bit, a touch or slightly warm or warmer "
            '("make the light a little warm" is a step). Only a bare "make it warm" or "warm light", or another colour '
            "by name, is light_colour."
        ),
    },
    {
        "name": "light_cooler",
        "description": (
            "Make your own light a step cooler in tone (orange, then warm, then white), keeping its brightness, when "
            "someone asks for it cooler, whiter, a cooler white, crisper or more like daylight, or a little, a bit, a "
            'touch or slightly cool or cooler ("make the light a little cool" is a step). Only a bare "make it white" '
            'or "white light", or another colour by name, is light_colour.'
        ),
    },
]
LIGHT_COLOUR_TOOL = LIGHT_TOOLS[2]
# What the light's functions answer, as the executive says it (crates/actions light.rs): off is
# never dark, the ring keeping a faint glow, and the answer says so; levels 1 to 5; the light's
# warmth, coolest first.
LIGHT_OFF_SAID = "My light is off. The faint glow that is left shows I am still listening."
BRIGHTEST = 5
WARMTH = ("white", "warm", "orange")
Lit = tuple[dict[str, Any] | None, str]  # the light asked for (None: already so), and the answer


def _spoken(colour: Any) -> Any:
    """A colour as every answer says it: warm is a warm white."""
    return "warm white" if colour == "warm" else colour


def _light_on(now: dict[str, Any], covered: bool) -> Lit:
    if now.get("on") and not covered:
        return None, "My light is already on."
    return {**now, "on": True}, f"My light is on, {_spoken(now.get('colour'))}."


def _light_off(now: dict[str, Any], covered: bool) -> Lit:
    if not now.get("on") and not covered:
        return None, "My light is already off."
    return {**now, "on": False}, LIGHT_OFF_SAID


def _light_colour(now: dict[str, Any], colour: str, covered: bool) -> Lit:
    if now.get("on") and now.get("colour") == colour and not covered:
        return None, f"My light is already {_spoken(colour)}."
    return {"on": True, "colour": colour, "level": now.get("level", 2)}, f"My light is {_spoken(colour)} now."


def _light_brighter(now: dict[str, Any], covered: bool) -> Lit:
    level = now.get("level", 2)
    if not now.get("on"):  # asked for more light, the first thing is to have any
        return {**now, "on": True}, f"My light is on, at level {level} of {BRIGHTEST}."
    if level >= BRIGHTEST:
        return (now, "My light is at its brightest.") if covered else (None, "My light is already at its brightest.")
    return {**now, "level": level + 1}, f"My light is a step brighter, at level {level + 1} of {BRIGHTEST}."


def _light_dimmer(now: dict[str, Any], covered: bool) -> Lit:
    level = now.get("level", 2)
    if not now.get("on"):
        return (now, LIGHT_OFF_SAID) if covered else (None, "My light is already off.")
    if level <= 1:  # the lowest level is not off: darkness is asked for by name
        return (now, "My light is at its dimmest.") if covered else (
            None, "My light is already at its dimmest. I can switch it off if you like.")
    return {**now, "level": level - 1}, f"My light is a step dimmer, at level {level - 1} of {BRIGHTEST}."


def _light_warmth(now: dict[str, Any], covered: bool, warmer: bool) -> Lit:
    """A step along white, warm and orange, at its level; a colour off that scale becomes warm
    (warmer) or white (cooler), said as a colour asked for."""
    colour, (way, end) = now.get("colour"), (("warmer", "warm") if warmer else ("cooler", "cool"))
    if colour in WARMTH:
        at = WARMTH.index(colour) + (1 if warmer else -1)
        step = WARMTH[at] if 0 <= at < len(WARMTH) else None
    else:
        step = "warm" if warmer else "white"
    if step is None:
        if now.get("on") and not covered:
            return None, f"My light is already as {end} as it goes, {colour}."
        return {**now, "on": True}, f"My light is on, as {end} as it goes, {colour}."
    said = f"My light is a step {way}, from {_spoken(colour)} to {_spoken(step)}." if colour in WARMTH else f"My light is {_spoken(step)} now."
    return {"on": True, "colour": step, "level": now.get("level", 2)}, said


_LIGHT_STEPS: dict[str, Callable[[dict[str, Any], bool], Lit]] = {
    "light_on": _light_on,
    "light_off": _light_off,
    "light_brighter": _light_brighter,
    "light_dimmer": _light_dimmer,
    "light_warmer": lambda now, covered: _light_warmth(now, covered, True),
    "light_cooler": lambda now, covered: _light_warmth(now, covered, False),
}


class FakeRing:
    """The ring (pai-voice's ring worker) and its word on each light asked for on light/request:
    it holds one request a claim's source, a give-back (until now) letting it go and a renewal
    keeping its place, and shows the newest of the highest priority held, else the person's own
    light (light/state); light/drawn says what it shows. Its word on a request that holds, never
    on a give-back: light/reached {source, light} once it shows it on resting frames for 350 ms
    (pai_msgs LightReached, #1146), said again about every 4 s while it does, or
    light/outranked {source, by} when it holds it under another (LightOutranked, #940).
    ``says``: "reached" (the ring's own word, as it holds them), "outranked" (always, by ``by``)
    or None, as while the robot talks. Fast (the bridge's, or ``fast``): its word in 50 ms, and
    not again."""

    PRIORITIES = ("idle", "skill", "conversation", "safety", "person")

    def __init__(
        self, bridge: FakeBridge, says: str | None = "reached", by: str = "skill:dance", *, fast: bool | None = None
    ) -> None:
        self.bridge, self.says, self.by = bridge, says, by
        self.fast = bridge.fast if fast is None else fast
        self._lock = threading.Lock()
        self._held: dict[str, tuple[int, int, dict[str, Any], int]] = {}  # source: priority, place, light, until
        self._places = itertools.count(1)
        bridge.add_topic("light/reached", "pai_msgs/LightReached", kind="event")
        bridge.add_topic("light/outranked", "pai_msgs/LightOutranked", kind="event")
        bridge.add_topic("light/state", "pai_msgs/Light", kept=dict(BASE_LIGHT), kind="latest")
        bridge.add_topic("light/drawn", "pai_msgs/Light", kept=dict(BASE_LIGHT), kind="latest")
        bridge.on_publish.append(self._heard)
        bridge.add_service("actions/call", self._action)
        bridge.add_service("actions/tools", lambda request: {"tools": [dict(tool) for tool in LIGHT_TOOLS]})
        if not self.fast:
            threading.Thread(target=self._showing, name="simulated ring", daemon=True).start()

    def _action(self, request: Any) -> dict[str, Any]:
        """actions/call as the robot's executive answers it (crates/actions lib.rs and light.rs):
        the light's seven functions (light_on, light_off, light_colour, light_brighter,
        light_dimmer, light_warmer, light_cooler) on the person's own light (light/state), each
        answered in the executive's words, "already" so when nothing changes (never while a
        program's light covers it); anything else, a step given arguments among it, it can't do
        (a dry run, 3 Dec: the guide's light_off got "I can't do that." here)."""
        name = request.get("name") if isinstance(request, dict) else None
        args = request.get("args") if isinstance(request, dict) else None
        colour = None
        if name == "light_colour":
            colour = args.get("colour") if isinstance(args, dict) and len(args) == 1 else None
            if not isinstance(colour, str) or colour not in COLOURS:  # one word, and one of the ten
                return {"ok": False, "error": "That is not a colour my light can show."}
        elif name not in _LIGHT_STEPS or (isinstance(args, dict) and args):  # the steps take nothing
            return {"ok": False, "error": "I can't do that."}
        with self._lock:
            now, covered = dict(self.bridge.kept["light/state"]), self._shown(self._now()) is not None
            wanted, said = _light_colour(now, colour, covered) if colour is not None else _LIGHT_STEPS[name](now, covered)
        if wanted is not None:
            self.bridge.emit("light/state", wanted, keep=True)
            if not covered:  # a program's light covers it until given back
                self.bridge.emit("light/drawn", wanted, keep=True)
        return {"ok": True, "result": {"result": said}}

    def _now(self) -> int:
        state = self.bridge.kept.get("expression/state")
        return state["stamp"]["at_us"] if isinstance(state, dict) else 0

    def _shown(self, now: int) -> tuple[str, dict[str, Any]] | None:
        """What it shows of what is held, dropping what has lapsed: under the lock."""
        self._held = {source: held for source, held in self._held.items() if held[3] > now}
        if not self._held:
            return None
        source, (_, _, light, _) = max(self._held.items(), key=lambda each: (each[1][0], each[1][1]))
        return source, light

    def _set_own(self, light: Any) -> None:
        """light/command, the person's own light set (the app's Light row, pai pub): light/state
        says it, and the ring draws it unless a program's light covers it."""
        if not (isinstance(light, dict) and isinstance(light.get("on"), bool) and light.get("colour") in COLOURS
                and type(light.get("level")) is int and 1 <= light["level"] <= 5):
            return  # not a Light: the robot's ring takes none of it
        wanted = {"on": light["on"], "colour": light["colour"], "level": light["level"]}
        with self._lock:
            covered = self._shown(self._now()) is not None
        self.bridge.emit("light/state", wanted, keep=True)
        if not covered:
            self.bridge.emit("light/drawn", wanted, keep=True)

    def _heard(self, topic: str, request: Any) -> None:
        if topic == "light/command":
            return self._set_own(request)
        if topic != "light/request" or not isinstance(request, dict):
            return
        claim, light = request.get("claim") or {}, request.get("light")
        source, until, now = claim.get("source"), claim.get("until_us", 0), self._now()
        with self._lock:
            if until <= now + 100_000:  # given back (asked until now): nothing said
                self._held.pop(source, None)
                holds = False
            else:
                priority = self.PRIORITIES.index(claim["priority"]) if claim.get("priority") in self.PRIORITIES else 0
                place = self._held[source][1] if source in self._held else next(self._places)  # a renewal keeps it
                self._held[source] = (priority, place, light, until)
                holds = True
            shown = self._shown(now)
        self.bridge.emit("light/drawn", shown[1] if shown else self.bridge.kept["light/state"], keep=True)
        if not holds or not self.says:
            return
        if self.says == "outranked":
            said = ("light/outranked", {"source": source, "by": self.by})
        elif shown is not None and shown[0] == source:
            said = ("light/reached", {"source": source, "light": light})
        else:
            said = ("light/outranked", {"source": source, "by": shown[0] if shown else self.by})
        threading.Timer(0.05 if self.fast else 0.35, self.bridge.emit, said).start()

    def _showing(self) -> None:
        """What it shows, said about every 0.8 s as the robot does (1.2 a second), and light/reached
        again about every 4 s while a light of a program shows."""
        tick = 0
        while not self.bridge._closed.wait(RING_TICK):
            tick += 1
            with self._lock:
                shown = self._shown(self._now())
            self.bridge.emit("light/drawn", shown[1] if shown else self.bridge.kept["light/state"], keep=True)
            if shown is not None and tick % RING_REPEAT == 0 and self.says == "reached":
                self.bridge.emit("light/reached", {"source": shown[0], "light": shown[1]})


# think/slow's answers, as the robot's agent gives them on the bridge.

STORE = "0123456789abcdef0123456789abcdef"
ANSWER = (  # as long as a robot's plan, so what a program does with it (say it, wait) takes as long
    "Here is a stand-in plan, as no agent runs here. Tomorrow looks sunny, 24 C. This evening, first take a short walk "
    "while it is still light. Then cook something simple and eat it away from your desk. Last, read for twenty minutes "
    "with the lamp dimmed warm, and go to bed early."
)
EVENTS = "think/slow/events"
# What the robot's agent says as it works, the bridge's progress lines (sdk/bridge slow.rs),
# about one a second.
PROGRESS = ("Reading the request", "Looking it up", "Writing the answer")
AGENT_PACE = 1.0


class FakeAgent:
    """think/slow as the bridge gives it (Builder #4's #9433, sdk/bridge/src/slow.rs at
    0cd5ab1110; the shape accepted on #9419): the request is {"task"}, or {"task", "say": true or
    false} (#9418's contract, 3 Dec: whether the robot says the finished answer; each kept in
    ``says``), the answer
    {"task_id": "42", "store": <32-hex>} once pai-tasks confirmed it, and then the task's events
    on the bridge-made think/slow/events, which keeps none: each
    {"task_id", "store", "state", "completion": "unverified"}, a working one with the step (the
    lamp's own tasks/step message, without words), a finished one with its "answer" and
    "untrusted": true; failed and stopped may say an "error", needs_input none, and unknown ends
    the watch only with an "error"."""

    def __init__(
        self,
        bridge: FakeBridge,
        *,
        end: str = "finished",
        error: str | None = None,
        answer: str = ANSWER,
        ends: bool = True,
        delay: float = 0.0,
        other_store_first: bool = False,
        uncertain: bool = False,
        fast: bool | None = None,
        ask: Callable[[str], str] | None = None,
    ) -> None:
        self.bridge = bridge
        # A model to ask in place of ``answer`` (pai sim on a relay key): the task's text in, the
        # answer out, a RuntimeError the task's failure.
        self.ask = ask
        self._asked = itertools.count(42)
        # Fast: at once, its steps tasks/step's (call, reply). Else as the robot's agent: queued,
        # starting, a progress line about every second (kind progress, about), then its end.
        self.fast = bridge.fast if fast is None else fast
        self.end = end  # the final state: finished, failed, stopped, needs_input or unknown
        self.error = error
        self.answer = answer
        self.ends = ends  # False: the task never ends here
        self.delay = delay  # how long the agent works before its end
        self.other_store_first = other_store_first  # a store made again has its own task 42 too
        self.uncertain = uncertain  # pai-tasks' confirmation outcome is unknown
        self.requests: list[Any] = []
        self.says: list[bool] = []  # each task's say: whether the robot is to say its answer
        bridge.add_topic(EVENTS, "json", kind="event")  # advertised at the bridge's start
        bridge.add_service("think/slow", self._start)

    def _start(self, request: Any) -> dict[str, Any]:
        if self.bridge.record:
            self.requests.append(request)
        if not isinstance(request, dict) or "task" not in request or not set(request) <= {"task", "say"}:
            raise RuntimeError("expected {task: string, say?: bool}")
        if not isinstance(request.get("say", False), bool):
            raise RuntimeError("say is true or false")
        self.says.append(request.get("say", False))
        if self.ask is not None:
            task_id = str(next(self._asked))
            threading.Thread(target=self._work_asked, args=(task_id, str(request["task"]), request.get("say", False)),
                             daemon=True).start()
            return {"task_id": task_id, "store": STORE}
        if EVENTS not in self.bridge.subscribed() and self.bridge.record:
            self.bridge.violations.append(f"think/slow called before subscribing to {EVENTS}")
        threading.Thread(target=self._work, daemon=True).start()
        if self.uncertain:
            raise RuntimeError(f"confirmation outcome unknown for {STORE}:42; listen for its events before resubmitting")
        return {"task_id": "42", "store": STORE}

    def _as_the_agent(self, emit: Callable[[dict[str, Any]], None]) -> None:
        """The task as a robot's agent goes, over a few seconds: queued, starting, a progress line
        about every second as the bridge says them (kind progress, its changes counted from 0, the
        agent's own words in about), then its end."""
        emit(self._event("queued"))
        if self.other_store_first:  # the same number in another store: never this task's
            emit(self._event("finished", store="f" * 32, answer="Another store's task 42: not this answer.", untrusted=True))
        time.sleep(AGENT_PACE / 2)
        emit(self._event("starting"))
        for n, about in enumerate(PROGRESS):
            time.sleep(AGENT_PACE)
            step = {"task": 42, "store_id": STORE, "kind": "progress", "n": n, "run": 1, "tool": "",
                    "at_unix_ms": int(time.time() * 1000), "about": about, "untrusted": True}
            emit(self._event("working", untrusted=True, step=step))
        if not self.ends:
            return
        time.sleep(AGENT_PACE / 2 + self.delay)
        if self.end == "finished":
            emit(self._event("finished", answer=self.answer, untrusted=True))
        elif self.error:
            emit(self._event(self.end, error=self.error))
        else:
            emit(self._event(self.end))

    def _work_asked(self, task_id: str, task: str, say: bool) -> None:
        def emit(state: str, **more: Any) -> None:
            self.bridge.emit(EVENTS, self._event(state, task_id=task_id, **more))

        time.sleep(0.01)  # the bridge says queued once it has answered
        emit("queued")
        emit("starting")
        assert self.ask is not None
        try:
            answer = self.ask(task)
        except RuntimeError as error:
            emit("failed", error=str(error))
            return
        emit("finished", answer=answer, untrusted=True)
        if say:  # the words on Mirror and in pai sim's lines
            self.bridge.emit("voice/said", {"text": answer, "finished": True})

    def _event(self, state: str, *, store: str = STORE, task_id: str = "42", **more: Any) -> dict[str, Any]:
        return {"task_id": task_id, "store": store, "state": state, "completion": "unverified", **more}

    def _step(self, n: int, kind: str, tool: str = "", **more: Any) -> dict[str, Any]:
        # A tasks/step message as the bus carries it (#9231): its args and result without words.
        return {
            "task": 42,
            "engine": "openclaw",
            "n": n,
            "at_unix_ms": int(time.time() * 1000),
            "kind": kind,
            "tool": tool,
            "args": "",
            "result": "",
            "store_id": STORE,
            **more,
        }

    def _work(self) -> None:
        def emit(event: dict[str, Any]) -> None:
            self.bridge.emit(EVENTS, event)

        time.sleep(0.01)  # the bridge says queued once it has answered
        if self.uncertain:
            emit(self._event("unknown", error="agent handoff outcome is uncertain; do not blindly resubmit"))
            return
        if not self.fast:
            self._as_the_agent(emit)
            return
        emit(self._event("queued"))
        emit(self._event("queued", task_id="41"))  # another task's
        if self.other_store_first:  # the same number in another store: never this task's
            other = "f" * 32
            emit(self._event("finished", store=other, answer="Another store's task 42: not this answer.", untrusted=True))
        emit(self._event("unknown"))  # prepared, not yet handed over: no error, so not an end
        emit(self._event("starting"))
        emit(self._event("working", step=self._step(1, "call", "web_search", ok=True)))
        emit(self._event("working", step=self._step(2, "reply")))
        if not self.ends:
            return
        time.sleep(self.delay)
        if self.end == "finished":
            emit(self._event("finished", answer=self.answer, untrusted=True))
        elif self.error:
            emit(self._event(self.end, error=self.error))
        else:
            emit(self._event(self.end))


# Programs deployed onto the simulated robot, run as lamp-bridge runs them (sdk/bridge/src/apps.rs).

# An app's name, as the bridge takes it; the most its files may be, decoded; its kept lines; how a
# failed one waits to start again (1 s, doubling to 30 s, back to 1 s after a run of 30 s); how long
# its group has after SIGTERM before SIGKILL, and after SIGKILL until none of it is left; how long
# its last lines have to come in once it has ended.
APP_NAME = re.compile(r"[a-z0-9-]{1,32}")
APP_MOST_BYTES = 5 * 1024 * 1024
APP_KEPT_LINES = 200
APP_LINE_BYTES = 16 * 1024
APP_FIRST_WAIT, APP_MOST_WAIT, APP_RAN_WELL, APP_END_WITHIN, APP_GONE_WITHIN = 1.0, 30.0, 30.0, 2.0, 1.0
APP_DRAIN_WITHIN = 0.5
# How an app is run: its entry as __main__, its folder and the robot library first on its path,
# as the bridge's own BOOT does. python -I -S: neither PYTHON* nor the folder, nor this computer's
# site-packages (pip, numpy: a robot's Python, 3.11, has none of them, only the library the bridge
# unpacks beside its apps); site's exit(), quit() and help(), which a robot's Python has, put back.
_APP_BOOT = (
    "import runpy, site, sys\nsite.setquit(); site.setcopyright(); site.sethelper()\n"
    "app, lib, entry = sys.argv[1:4]\nsys.argv = [entry]\n"
    "sys.path[:0] = [app, lib]\nrunpy.run_path(entry, run_name='__main__')\n"
)


class SimApps:
    """The bridge's apps/* services on the simulated robot, the programs run for real on this
    computer: apps/deploy {name, entry, files: {path: base64}, restart} keeps a program in a folder
    of its own (a-z, 0-9 and - for its name, plain relative paths, 5 MiB at most, its entry among
    its files; restart "on-failure", unless given, or "always") and starts it, a redeploy
    replacing the version that ran; apps/start, apps/stop and apps/list answer with each one's
    {name, state, pid, started, restarts, last_exit}; apps/logs with its last 200 lines;
    apps/remove with {name, removed}. Each runs as `python -I -S -u` in its folder, with only the
    lamp library (lamp and its websockets, as the bridge unpacks them) on its path, never this
    computer's packages (a dry run, 3 Dec: `import pip` worked here and fails on a robot), with
    ROBOT=127.0.0.1:<the simulated robot's port> and PAI_APP=<name>, in a process group of its own:
    its lines, and the bridge's about it (deployed, started, exited, restarting, finished), go
    out on apps/<name>/log as {stream, line, ts}. One that fails is started again after 1 s,
    doubling to 30 s; one that exits 0 is finished, unless deployed with restart "always".
    However it ends (a stop, a removal, a redeploy, the simulated robot's end, or its own exit),
    all of its group ends with it, as the bridge's end_group: SIGTERM, then SIGKILL 2 s later to
    what is left, and only once none of the group is left is it stopped or finished, or started
    again. Some of a group outliving SIGKILL keeps it stopping, and a stop, start, redeploy or
    removal fails, saying so, until that has ended."""

    def __init__(self, bridge: FakeBridge, library: Path | None = None, programs_by: str | None = None) -> None:
        self.bridge = bridge
        self.root = Path(tempfile.mkdtemp(prefix="lamp-sim-apps-"))
        # programs_by: a program host's socket (sim_programs), which runs them as its own user, not as this one
        self.programs_by = programs_by
        if programs_by:
            self.root.chmod(0o755)  # its user reads the programs' files, and writes none of them
        self.library = library  # the robot library, when not this one: a folder, as a stable lamp's (lamp, no pai)
        self._lock = threading.RLock()  # the apps and their state, held a moment at a time
        self._changing = threading.RLock()  # one deploy, start, stop or removal at a time, as the bridge's
        self._closing = False
        self._apps: dict[str, dict[str, Any]] = {}
        for verb in ("deploy", "start", "stop", "remove", "list", "logs"):
            bridge.add_service(f"apps/{verb}", getattr(self, f"_{verb}"))
        bridge.on_close.append(self.close)

    # The services.

    def _named(self, request: Any) -> str:
        name = request.get("name") if isinstance(request, dict) else None
        if not isinstance(name, str) or not APP_NAME.fullmatch(name):
            raise RuntimeError("name is 1 to 32 of a-z, 0-9 and -")
        return name

    def _app(self, request: Any) -> dict[str, Any]:
        name = self._named(request)
        with self._lock:
            if name not in self._apps:
                raise RuntimeError(f"no app {name} is deployed")
            return self._apps[name]

    def _deploy(self, request: Any) -> dict[str, Any]:
        name = self._named(request)
        entry = request.get("entry")
        if not isinstance(entry, str) or not _plain_path(entry):
            raise RuntimeError("entry is a relative path of the app's files")
        restart = request.get("restart", "on-failure")
        if restart not in ("always", "on-failure"):
            raise RuntimeError('restart is "always" or "on-failure"')
        given = request.get("files")
        if not isinstance(given, dict):
            raise RuntimeError("files is an object of relative path to base64")
        files, total = {}, 0
        for path, data in given.items():
            if not isinstance(path, str) or not _plain_path(path):
                raise RuntimeError(f"{path!r} is not a relative path of plain parts")
            if not isinstance(data, str):
                raise RuntimeError(f"{path} is not base64")
            files[path] = base64.b64decode(data)
            total += len(files[path])
            if total > APP_MOST_BYTES:
                raise RuntimeError(f"the files are over {APP_MOST_BYTES} bytes")
        if entry not in files:
            raise RuntimeError(f"the entry {entry} is not among the files")
        with self._changing:
            self._open()
            with self._lock:
                app = self._apps.get(name)
            if app is not None:
                try:
                    self._end(app, wanted=False)  # the version that ran, all of its group
                except RuntimeError as why:
                    raise RuntimeError(f"nothing was replaced: {name} is not stopped: {why}") from None
            with self._lock:
                folder = self.root / name
                shutil.rmtree(folder, ignore_errors=True)
                for path, data in files.items():
                    (folder / path).parent.mkdir(parents=True, exist_ok=True)
                    (folder / path).write_bytes(data)
                if self.programs_by:
                    from .sim_programs import readable

                    readable(folder)
                if app is None:  # the bridge makes the program's log channel, kept across redeploys
                    self.bridge.add_topic(f"apps/{name}/log", "json", kind="event")
                    app = {"name": name, "kept": [], "process": None}
                    self._apps[name] = app
                app.update(entry=entry, always=restart == "always", state="stopped", pid=None, started=None,
                           restarts=0, last_exit=None, wanted=True, wait=APP_FIRST_WAIT, run=app.get("run", 0),
                           stuck=None)
                self._say(app, "deployed", "bridge")
                self._start_now(app)
                return self._status(app)

    def _start(self, request: Any) -> dict[str, Any]:
        with self._changing:
            self._open()
            app = self._app(request)
            self._settled(app)
            with self._lock:
                app.update(wanted=True, wait=APP_FIRST_WAIT)
                left = app["process"] is not None and app["state"] == "stopping"
            if left:  # some of its last run's group outlived SIGKILL: tried once more, first
                try:
                    self._end(app, wanted=True)
                except RuntimeError as why:
                    raise RuntimeError(f"{app['name']} is not started: {why}; it starts once that has ended") from None
            with self._lock:
                if app["process"] is None:
                    self._start_now(app)
                return self._status(app)

    def _stop(self, request: Any) -> dict[str, Any]:
        with self._changing:
            app = self._app(request)
            try:
                self._end(app, wanted=False)
            except RuntimeError as why:
                raise RuntimeError(f"{app['name']} is not stopped: {why}") from None
            with self._lock:
                return self._status(app)

    def _remove(self, request: Any) -> dict[str, Any]:
        with self._changing:
            app = self._app(request)
            try:
                self._end(app, wanted=False)
            except RuntimeError as why:
                raise RuntimeError(f"nothing was removed: {app['name']} is not stopped: {why}") from None
            with self._lock:
                del self._apps[app["name"]]
            shutil.rmtree(self.root / app["name"], ignore_errors=True)
            self.bridge.remove_topic(f"apps/{app['name']}/log")
            return {"name": app["name"], "removed": True}

    def _list(self, request: Any) -> list[dict[str, Any]]:
        with self._lock:
            return [self._status(app) for app in self._apps.values()]

    def _logs(self, request: Any) -> dict[str, Any]:
        app = self._app(request)
        with self._lock:
            return {"lines": list(app["kept"])}

    # Running them.

    def _status(self, app: dict[str, Any]) -> dict[str, Any]:
        return {key: app[key] for key in ("name", "state", "pid", "started", "restarts", "last_exit")}

    def _open(self) -> None:
        """Under the change lock: a deploy or start is refused once the simulated robot is ending."""
        if self._closing:
            raise RuntimeError("the simulated robot is stopping")

    def _settled(self, app: dict[str, Any]) -> None:
        """Wait, at most as long as ending a group takes, while its watcher ends all of its group
        after its own exit: a start comes after that, as the bridge's does."""
        until = time.monotonic() + APP_END_WITHIN + APP_GONE_WITHIN + 2 * APP_DRAIN_WITHIN + 1
        while time.monotonic() < until:
            with self._lock:
                if app["state"] != "stopping" or app.get("stuck"):
                    return
            time.sleep(0.02)

    def _say(self, app: dict[str, Any], line: str, stream: str = "stdout") -> None:
        said = {"stream": stream, "line": line, "ts": time.time()}
        with self._lock:
            app["kept"].append(said)
            del app["kept"][:-APP_KEPT_LINES]
        self.bridge.emit(f"apps/{app['name']}/log", said)

    def _library(self) -> Path:
        """The robot library alone, in a folder beside the apps, as the bridge unpacks it there
        (<apps>/.python, which no app's name can be): lamp and the websockets it runs on, linked
        from where this robot runs; installed into site-packages, that folder held every package."""
        if self.library is not None:
            return self.library
        folder = self.root / ".python"
        if not folder.is_dir():
            import websockets

            folder.mkdir()
            folder.chmod(0o755)  # read by a program host's user too (programs_by)
            for package in (Path(__file__).resolve().parent, Path(websockets.__file__).resolve().parent):
                try:
                    (folder / package.name).symlink_to(package, target_is_directory=True)
                except OSError:  # no symbolic links here: a copy
                    shutil.copytree(package, folder / package.name, ignore=shutil.ignore_patterns("__pycache__"))
        return folder

    def _start_now(self, app: dict[str, Any]) -> None:
        """Run it, under the lock: its own process group, ROBOT the simulated robot's."""
        library = str(self._library())
        folder = self.root / app["name"]
        from .sim_relay import SECRET_NAMES  # a program is not given pai sim's relay key

        env = {key: value for key, value in os.environ.items()
               if not key.startswith("PYTHON") and key not in SECRET_NAMES}
        env.update(ROBOT=f"127.0.0.1:{self.bridge.port}", PAI_APP=app["name"], LAMP_APP=app["name"])
        argv = [sys.executable, "-I", "-S", "-u", "-c", _APP_BOOT, str(folder), library, app["entry"]]
        try:
            if self.programs_by:  # as the host's user, through it
                from .sim_programs import HostedProcess

                process = HostedProcess(self.programs_by, argv, str(folder), env)
            else:
                process = subprocess.Popen(argv, cwd=folder, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                           stderr=subprocess.PIPE, start_new_session=True)
        except OSError as error:
            self._say(app, f"could not start: {error}", "bridge")
            app.update(state="stopped", pid=None, last_exit={"error": str(error), "at": time.time()})
            return
        app.update(process=process, state="running", pid=process.pid, started=time.time(), run=app["run"] + 1)
        self._say(app, f"started, pid {process.pid}", "bridge")
        readers = [threading.Thread(target=self._read, args=(app, pipe, stream), daemon=True)
                   for pipe, stream in ((process.stdout, "stdout"), (process.stderr, "stderr"))]
        for reader in readers:
            reader.start()
        threading.Thread(target=self._watch, args=(app, process, app["run"], readers), daemon=True).start()

    def _read(self, app: dict[str, Any], pipe: Any, stream: str) -> None:
        # Bound the read itself: a program may write forever without a newline. Like the
        # bridge, split long lines into chunks instead of buffering and then discarding them.
        for raw in iter(lambda: pipe.readline(APP_LINE_BYTES), b""):
            self._say(app, raw.rstrip(b"\r\n").decode("utf-8", "replace"), stream)
        pipe.close()

    def _watch(self, app: dict[str, Any], process: subprocess.Popen, run: int, readers: list[threading.Thread]) -> None:
        """Its end, said as the bridge says it, and once none of its group is left, what follows:
        started again after a failure (or after any exit, with restart "always"); finished after
        exit 0."""
        began = time.monotonic()
        code = process.wait()
        _drain(readers)  # its last lines first, as the bridge drains them
        with self._lock:
            if app.get("process") is not process or app["run"] != run:
                return  # ended by a stop, a removal or a redeploy, which says so
            self._exited(app, run, code)
            app["state"] = "stopping"
        # However it ended, all of its group ends with it, before anything else of the app: a
        # child it left running is never left behind, nor beside the next run.
        gone = _end_group(process)
        _drain(readers)
        with self._lock:
            if app.get("process") is not process or app["run"] != run:
                return  # a stop, a removal or a redeploy took its end over, and says so
            if not gone:
                self._stuck(app, process)
                return
            app.update(process=None, pid=None, stuck=None)
            if self._closing or self.bridge._closed.is_set() or not app["wanted"]:
                app["state"] = "stopped"
                return
            if code == 0 and not app["always"]:
                app["state"] = "finished"
                self._say(app, "finished (exit 0): not started again until apps/start", "bridge")
                return
            wait = APP_FIRST_WAIT if time.monotonic() - began >= APP_RAN_WELL else app["wait"]
            app.update(state="restarting", wait=min(wait * 2, APP_MOST_WAIT))
            self._say(app, f"restarting in {wait:g} s", "bridge")
        if self.bridge._closed.wait(wait):
            return
        with self._lock:
            if (app.get("state") == "restarting" and app["wanted"] and app["run"] == run
                    and self._apps.get(app["name"]) is app and not self._closing):
                app["restarts"] += 1
                self._start_now(app)

    def _exited(self, app: dict[str, Any], run: int, code: int) -> None:
        """Under the lock: its process's end, said as the bridge says it, once a run."""
        if app.get("said") == run:
            return
        app["said"] = run
        signal_number = -code if code < 0 else None
        self._say(app, f"ended by signal {signal_number}" if signal_number else f"exited with code {code}", "bridge")
        app["last_exit"] = {"code": None if signal_number else code, "signal": signal_number, "at": time.time()}

    def _stuck(self, app: dict[str, Any], process: subprocess.Popen) -> str:
        """Under the lock: some of its group outlived SIGKILL, as a process stuck in the kernel
        would. It stays stopping, the group still its own, and the next stop, start, redeploy,
        removal or end tries again. Why, said."""
        why = f"pid {process.pid}'s process group is not all ended after SIGKILL"
        app.update(process=process, pid=process.pid, state="stopping", stuck=why)
        self._say(app, why, "bridge")
        return why

    def _end(self, app: dict[str, Any], *, wanted: bool) -> None:
        """Stop it, all of its group, as the bridge's end_group: SIGTERM, then SIGKILL 2 s later to
        what is left, and stopped only once none of the group is left. Some of it outliving
        SIGKILL keeps it stopping, and raises RuntimeError with why."""
        with self._lock:
            app["wanted"] = wanted
            process, app["process"] = app.get("process"), None  # its end is this one's from here
            if app.get("state") == "restarting":
                app["state"] = "stopped"
            if process is None:
                return
            run, app["state"] = app["run"], "stopping"
        gone = _end_group(process)
        try:
            code = process.wait(APP_GONE_WITHIN) if gone else process.poll()
        except subprocess.TimeoutExpired:
            code = None
        with self._lock:
            if code is not None:
                self._exited(app, run, code)
            if not gone:
                raise RuntimeError(self._stuck(app, process))
            app.update(state="stopped", pid=None, stuck=None)

    def close(self) -> None:
        """The simulated robot ends: every program with it, all of each one's group, at once, and
        their folders. No deploy or start is taken from then on."""
        with self._changing:
            with self._lock:
                self._closing = True
                apps = list(self._apps.values())
            enders = [threading.Thread(target=self._end_quietly, args=(app,), daemon=True) for app in apps]
            for ender in enders:
                ender.start()
            for ender in enders:
                ender.join()
            shutil.rmtree(self.root, ignore_errors=True)

    def _end_quietly(self, app: dict[str, Any]) -> None:
        try:
            self._end(app, wanted=False)
        except RuntimeError:
            pass  # some of its group outlived SIGKILL: its log says so


def _group_left(group: int) -> bool:
    """Whether some process of the group ``group`` is left that may be signalled, as the bridge's
    group_left (on Linux, one that has ended but is not yet reaped counts)."""
    try:
        os.killpg(group, 0)
    except OSError:  # none is left, or none this user may signal
        return False
    return True


def _end_group(process: subprocess.Popen) -> bool:
    """End the process group ``process`` leads, all of it, as the bridge's end_group does:
    SIGTERM, and SIGKILL to what is left after APP_END_WITHIN; then wait, at most
    APP_GONE_WITHIN, until none of it is left. Its leader is reaped meanwhile, or it would stay
    the group's last member. Whether none of it is left."""
    if hasattr(process, "end_group"):  # a program host's (sim_programs.HostedProcess): it ends the group, its user's
        return process.end_group(APP_END_WITHIN + APP_GONE_WITHIN + 1)
    group = process.pid  # started in a session of its own, its group's id is its pid
    if _gone_within(group, process, 0):
        return True
    for kill, within in ((signal.SIGTERM, APP_END_WITHIN), (signal.SIGKILL, APP_GONE_WITHIN)):
        try:
            os.killpg(group, kill)
        except OSError:
            pass
        if _gone_within(group, process, within):
            return True
    return False


def _gone_within(group: int, process: subprocess.Popen, within: float) -> bool:
    """Whether none of the group ``group`` is left within ``within`` seconds."""
    until = time.monotonic() + within
    while True:
        process.poll()  # reaps the leader, unless its watcher is reaping it already
        if not _group_left(group):
            return True
        if time.monotonic() >= until:
            return False
        time.sleep(0.02)


def _drain(readers: list[threading.Thread]) -> None:
    """A program's last lines, for at most APP_DRAIN_WITHIN in all."""
    until = time.monotonic() + APP_DRAIN_WITHIN
    for reader in readers:
        reader.join(max(0.0, until - time.monotonic()))


def _plain_path(path: str) -> bool:
    """A relative path of plain parts, as the bridge takes an app's files and entry."""
    parts = path.split("/")
    return bool(path) and not path.startswith("/") and all(part not in ("", ".", "..") for part in parts) and "\\" not in path


# Where the reference's made-up example would say something is wrong with the robot (pai doctor
# warned of a hand holding it and of a 1% stand), the simulated robot is at rest instead.
_AT_REST = {"body/hand": {"pushed": False, "since_us": 0}, "body/stand_asked": {"share": 100}}


def seed_catalog(bridge: FakeBridge) -> None:
    """Every topic of the reference the bridge has not got yet, so a program finds each of them
    by name with no robot: a latest topic keeps the reference's example (made up from its type
    unless the reference says a robot sent it), an event topic passes on what is published.
    Add the behaving parts first; theirs win."""
    from ._catalog import catalog

    with bridge.lock:
        have = {channel["topic"] for channel in bridge.channels.values()}
    for name, topic in catalog()["topics"].items():
        if name in have:
            continue
        kind = topic["kind"] if topic["kind"] in ("latest", "event") else "unknown"
        example = _AT_REST.get(name, topic["example"])
        bridge.add_topic(name, topic["type"], kind=kind, kept=example if kind == "latest" else None)
