"""pai's app mode: the same ``import pai`` code run as a Store app, over the lamp's app socket.

DRAFT (sdk/docs/one-library.md, #11396): the design is for the owner's word. Nothing on a lamp
serves ``topic.subscribe`` or ``topic.publish`` yet; ``pai.testing.FakeControl`` is the contract.

An app the lamp runs has ``PAI_APP_SOCKET`` in its environment (the launcher sets it). There,
``pai.connect()`` opens that socket instead of the bridge and speaks pai-control's protocol: the
door's WebSocket ``/v1`` on a unix socket, the lamp's ``welcome``, a ``hello`` with no token (the
lamp knows the app by its cgroup, never by what it says), then ``{"id", "op"}`` requests,
``{"re", "ok"}`` replies and ``{"ev"}`` events.

- Topics: ``listen`` and ``publish`` as in a program, for the topics the app's ``app.json``
  declares (``"topics": {"read": [...], "publish": [...]}``, a name ending in ``/*`` covering a
  group), by ``topic.subscribe`` and ``topic.publish``. The lamp refuses anything else ``no_grant``.
- ``say``, ``light`` and ``gesture`` are the ops of those names, with the grants they need today.
- Anything with no op behind it (services, think fast and slow, deploy) raises AppModeError.
"""

from __future__ import annotations

import itertools
import json
import os
import queue
import threading
import time
from collections.abc import Iterator
from typing import Any

from .errors import LampError, NotConnected, ServiceError, Timeout

APP_SOCKET_ENV = "PAI_APP_SOCKET"
# The lamp's protocol version on the door (lampos.schema.VERSION).
VERSION = 1
_REPLY_WITHIN = 10.0


class AppModeError(LampError):
    """What an app can't do: no op behind it on the app socket, or no grant for it."""


class NoGrant(ServiceError):
    """The lamp refused: the app's manifest grants no such thing (``no_grant``)."""


def in_app() -> bool:
    """Whether this process runs as an app: ``PAI_APP_SOCKET`` is set."""
    return bool(os.environ.get(APP_SOCKET_ENV))


def _refusal(error: dict[str, Any]) -> LampError:
    code, why = error.get("code", "error"), error.get("why", "refused")
    return (NoGrant if code == "no_grant" else ServiceError)(f"{code}: {why}")


class AppListener:
    """The messages on one granted topic, oldest first, as ``pai.listen`` gives them."""

    def __init__(self, lamp: AppLamp, topic: str, seconds: float | None, timeout: float | None, queue_size: int):
        self._lamp, self.topic, self._timeout = lamp, topic, timeout
        self._until = None if seconds is None else time.monotonic() + seconds
        self._queue: queue.Queue[Any] = queue.Queue(maxsize=queue_size)
        self.dropped = 0
        self.closed = False

    def _put(self, msg: Any) -> None:
        if self._queue.full():
            try:
                self._queue.get_nowait()
                self.dropped += 1
            except queue.Empty:
                pass
        self._queue.put_nowait(msg)

    def __iter__(self) -> Iterator[Any]:
        return self

    def __next__(self) -> Any:
        if self.closed:
            raise StopIteration
        wait = self._timeout
        if self._until is not None:
            left = self._until - time.monotonic()
            if left <= 0:
                self.close()
                raise StopIteration
            wait = left if wait is None else min(wait, left)
        try:
            return self._queue.get(timeout=wait)
        except queue.Empty:
            if self._until is not None and time.monotonic() >= self._until:
                self.close()
                raise StopIteration from None
            raise Timeout(f"no message on {self.topic} within {self._timeout} s") from None

    def close(self) -> None:
        if not self.closed:
            self.closed = True
            self._lamp._unlisten(self)

    def __enter__(self) -> AppListener:
        return self

    def __exit__(self, *_: Any) -> None:
        self.close()


class AppLamp:
    """One app's connection to the lamp, by its app socket. ``grants`` and ``topics`` are the
    installed manifest's, as the lamp's hello reply says them."""

    def __init__(self, path: str | None = None, *, timeout: float = 5.0):
        from websockets.sync.client import unix_connect

        self.path = path or os.environ.get(APP_SOCKET_ENV) or "/run/pai-apps/apps.sock"
        try:
            self._ws = unix_connect(self.path, uri=f"ws://localhost/v{VERSION}", open_timeout=timeout, max_size=1 << 20)
        except OSError as error:
            raise NotConnected(f"no app socket at {self.path}: {error}") from error
        self._ids = itertools.count(1)
        self._waiting: dict[int, queue.Queue[dict[str, Any]]] = {}
        self._listeners: dict[str, list[AppListener]] = {}
        self._lock = threading.Lock()
        self.closed = False
        welcome = json.loads(self._ws.recv(timeout))
        if welcome.get("ev") != "welcome":
            self._ws.close()
            raise NotConnected("the lamp's first frame on the app socket was not a welcome")
        self._ws.send(json.dumps({"id": 0, "op": "hello", "client": "c_0", "sig": "A" * 86 + "=="}))
        hello = json.loads(self._ws.recv(timeout))
        if not hello.get("ok"):
            self._ws.close()
            raise _refusal(hello.get("error", {}))
        self.app = hello.get("app")
        self.grants = frozenset(hello.get("grants", ()))
        topics = hello.get("topics") or {}
        self.topics_granted = {"read": list(topics.get("read", ())), "publish": list(topics.get("publish", ()))}
        self._reader = threading.Thread(target=self._read, name="pai-app-socket", daemon=True)
        self._reader.start()

    # The connection

    def _read(self) -> None:
        try:
            for frame in self._ws:
                message = json.loads(frame)
                if "re" in message:
                    waiting = self._waiting.get(message["re"])
                    if waiting is not None:
                        waiting.put(message)
                elif message.get("ev") == "topic.message":
                    with self._lock:
                        listeners = list(self._listeners.get(message.get("topic"), ()))
                    for listener in listeners:
                        listener._put(message.get("msg"))
        except Exception:  # the lamp closed it: every waiter learns at its own timeout
            pass
        finally:
            self.closed = True

    def request(self, op: str, timeout: float | None = _REPLY_WITHIN, **fields: Any) -> dict[str, Any]:
        """One op and its reply; a refusal raises (NoGrant for ``no_grant``)."""
        if self.closed:
            raise NotConnected("the app socket is closed")
        id_ = next(self._ids)
        answer: queue.Queue[dict[str, Any]] = queue.Queue(maxsize=1)
        self._waiting[id_] = answer
        try:
            self._ws.send(json.dumps({"id": id_, "op": op, **fields}))
            try:
                reply = answer.get(timeout=timeout)
            except queue.Empty:
                raise Timeout(f"no answer to {op} within {timeout} s") from None
        finally:
            self._waiting.pop(id_, None)
        if not reply.get("ok"):
            raise _refusal(reply.get("error", {}))
        return reply

    def close(self) -> None:
        if not self.closed:
            self.closed = True
            self._ws.close()

    def __enter__(self) -> AppLamp:
        return self

    def __exit__(self, *_: Any) -> None:
        self.close()

    # Topics, by grant

    def listen(
        self, topic: str, *, seconds: float | None = None, timeout: float | None = None, queue_size: int = 100
    ) -> AppListener:
        """As ``Lamp.listen``, for a topic the app's manifest grants to read."""
        listener = AppListener(self, topic, seconds, timeout, queue_size)
        with self._lock:
            first = topic not in self._listeners
            self._listeners.setdefault(topic, []).append(listener)
        if first:
            try:
                self.request("topic.subscribe", topics=[topic])
            except BaseException:
                with self._lock:
                    self._listeners.pop(topic, None)
                raise
        return listener

    def _unlisten(self, listener: AppListener) -> None:
        with self._lock:
            left = [each for each in self._listeners.get(listener.topic, ()) if each is not listener]
            if left:
                self._listeners[listener.topic] = left
                return
            self._listeners.pop(listener.topic, None)
        if not self.closed:
            try:
                self.request("topic.unsubscribe", topics=[listener.topic])
            except LampError:
                pass

    def publish(self, topic: str, msg: Any, *, latest: bool = False) -> None:
        """As ``Lamp.publish``, on a topic the app's manifest grants to publish. The lamp passes it
        on as it is; the part that reads the topic decides (#11396: safety at the consumers)."""
        self.request("topic.publish", topic=topic, msg=msg, latest=latest)

    # The ops, as today

    def say(self, text: str, **_: Any) -> dict[str, Any]:
        return self.request("say", text=text)

    def light(self, colour: str, level: int, seconds: float | None = None, **_: Any) -> dict[str, Any]:
        for_ms = 10_000 if seconds is None else max(1, round(seconds * 1000))
        return self.request("light", colour=colour, level=level, for_ms=for_ms)

    def gesture(self, name: str, **_: Any) -> dict[str, Any]:
        return self.request("gesture", name=name)

    # What an app can't do

    def _not_in_an_app(self, what: str) -> AppModeError:
        return AppModeError(f"an app can't {what}: it runs only as a program (pai deploy), with the bridge")

    def call(self, service: str, *_: Any, **__: Any) -> Any:
        raise self._not_in_an_app(f"call the service {service}")

    def think_fast(self, *_: Any, **__: Any) -> Any:
        raise self._not_in_an_app("think fast (no op on the app socket yet)")

    def think_slow(self, *_: Any, **__: Any) -> Any:
        raise self._not_in_an_app("think slow (no op on the app socket yet)")

    def deploy(self, *_: Any, **__: Any) -> Any:
        raise self._not_in_an_app("deploy programs")
