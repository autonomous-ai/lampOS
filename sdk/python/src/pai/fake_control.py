"""A fake pai-control app socket: the contract for ``topic.subscribe`` and ``topic.publish``.

DRAFT (sdk/docs/one-library.md, #11396). This is what pai's app mode is tested against, and what
the lamp's pai-control is to serve (Builder 4, from 21 Dec). Run on a unix socket, it speaks the
door's protocol: ``welcome`` first, then a ``hello`` (no token; the fake takes the app it was
made for, as the lamp takes the cgroup's), then requests.

The two new ops, and the events they bring:

- ``{"id", "op": "topic.subscribe", "topics": [t, ...]}``: each topic must match the manifest's
  ``topics.read`` (a name, or a ``prefix/*`` group). The reply is ``{"re", "ok": true, "topics"}``;
  each message on a topic is then the event ``{"ev": "topic.message", "topic", "msg"}``.
  ``topic.unsubscribe`` takes the same ``topics`` and always answers ok.
- ``{"id", "op": "topic.publish", "topic", "msg", "latest"}``: ``topic`` must match
  ``topics.publish``. The lamp puts ``msg`` on the bus as it is: no gate and no rewrite (the
  person's ask, #11396). Safety is the consumer's.

Anything not granted is ``{"re", "ok": false, "error": {"code": "no_grant", "why"}}``. ``say``,
``light`` and ``gesture`` are answered ok when their grant (``speak``, ``light``, ``body``) is held.
"""

from __future__ import annotations

import json
import os
import tempfile
import threading
from typing import Any

OPS_GRANTS = {"say": "speak", "light": "light", "gesture": "body"}


def matches(topic: str, granted: list[str]) -> bool:
    """Whether ``topic`` is one of ``granted``: a name, or a ``prefix/*`` group (any depth under it)."""
    for each in granted:
        if each.endswith("/*"):
            if topic.startswith(each[:-1]) and len(topic) > len(each) - 1:
                return True
        elif topic == each:
            return True
    return False


class FakeControl:
    """pai-control's app socket for one app, on a unix socket in a folder of its own.

    ``manifest`` is the app's ``app.json`` as a dict (its ``name``, ``grants`` and ``topics``).
    ``published`` lists each ``(topic, msg)`` an app published; ``said``, ``lights`` and
    ``gestures`` the ops it asked. ``emit(topic, msg)`` sends a message to every app connection
    subscribed to it. Use it in a ``with`` block; ``path`` is the socket to set as PAI_APP_SOCKET.
    """

    def __init__(self, manifest: dict[str, Any]):
        from websockets.sync.server import unix_serve

        self.manifest = manifest
        self.grants = list(manifest.get("grants", ()))
        topics = manifest.get("topics") or {}
        self.read = list(topics.get("read", ()))
        self.publishing = list(topics.get("publish", ()))
        self.published: list[tuple[str, Any]] = []
        self.said: list[str] = []
        self.lights: list[dict[str, Any]] = []
        self.gestures: list[str] = []
        self._folder = tempfile.mkdtemp(prefix="pai-fake-control-")
        self.path = os.path.join(self._folder, "apps.sock")
        self._subscribed: dict[Any, set[str]] = {}
        self._lock = threading.Lock()
        self._server = unix_serve(self._serve, self.path)
        self._thread = threading.Thread(target=self._server.serve_forever, name="pai-fake-control", daemon=True)
        self._thread.start()

    # The protocol

    def _serve(self, ws: Any) -> None:
        ws.send(json.dumps({"ev": "welcome", "nonce": "A" * 43 + "=", "lamp": "fake-control"}))
        hello = json.loads(ws.recv())
        if hello.get("op") != "hello":
            ws.send(json.dumps({"re": hello.get("id"), "ok": False, "error": {"code": "bad_request", "why": "hello first"}}))
            return
        ws.send(json.dumps({
            "re": hello.get("id"), "ok": True, "lamp": "fake-control", "app": self.manifest.get("name"),
            "version": self.manifest.get("version"), "grants": self.grants,
            "topics": {"read": self.read, "publish": self.publishing},
        }))
        with self._lock:
            self._subscribed[ws] = set()
        try:
            for frame in ws:
                request = json.loads(frame)
                ws.send(json.dumps({"re": request.get("id"), **self._answer(ws, request)}))
        except Exception:  # the app went away
            pass
        finally:
            with self._lock:
                self._subscribed.pop(ws, None)

    def _answer(self, ws: Any, request: dict[str, Any]) -> dict[str, Any]:
        op = request.get("op")
        if op == "topic.subscribe":
            topics = list(request.get("topics") or ())
            refused = [topic for topic in topics if not matches(topic, self.read)]
            if refused or not topics:
                return _no_grant(f"{', '.join(refused) or 'an empty list'} not granted: app.json's topics.read does not list it")
            with self._lock:
                new = [topic for topic in topics if not any(topic in each for each in self._subscribed.values())]
                self._subscribed[ws].update(topics)
            for topic in new:
                self.on_subscribe(topic)
            return {"ok": True, "topics": topics}
        if op == "topic.unsubscribe":
            with self._lock:
                self._subscribed.get(ws, set()).difference_update(request.get("topics") or ())
            return {"ok": True}
        if op == "topic.publish":
            topic = request.get("topic")
            if not isinstance(topic, str) or not matches(topic, self.publishing):
                return _no_grant(f"{topic} not granted: app.json's topics.publish does not list it")
            self.published.append((topic, request.get("msg")))
            self.on_publish(topic, request.get("msg"), bool(request.get("latest")))
            return {"ok": True}
        if op in OPS_GRANTS:
            if OPS_GRANTS[op] not in self.grants:
                return _no_grant(f"{op} needs the {OPS_GRANTS[op]} grant")
            if op == "say":
                self.said.append(request.get("text"))
            elif op == "light":
                self.lights.append({key: request.get(key) for key in ("colour", "level", "for_ms")})
            else:
                self.gestures.append(request.get("name"))
            try:
                self.on_op(op, request)
            except Exception as error:  # the lamp behind it refused: said as the lamp says it
                return {"ok": False, "error": {"code": "refused", "why": str(error)}}
            return {"ok": True}
        return {"ok": False, "error": {"code": "unknown_op", "why": f"no op {op} on the fake"}}

    # What the lamp behind it does: nothing here but record (pai sim app's SimControl does it for real)

    def on_subscribe(self, topic: str) -> None:
        """The first app connection subscribed to ``topic``."""

    def on_publish(self, topic: str, msg: Any, latest: bool) -> None:
        """An app published ``msg``: on the bus, so a reader of it hears it, the app's own too. pai-control
        stamps the verified app on it, outside the app's payload (``by``), as the consumers will check it."""
        self.emit(topic, msg, by={"app": self.manifest.get("name")})

    def on_op(self, op: str, request: dict[str, Any]) -> None:
        """A granted ``say``, ``light`` or ``gesture``, to carry out."""

    # The bus, from the lamp's side

    def emit(self, topic: str, msg: Any, by: dict[str, Any] | None = None) -> None:
        """A message on the bus: sent to each app connection subscribed to ``topic``, with its sender
        (``by``) when an app sent it."""
        with self._lock:
            readers = [ws for ws, topics in self._subscribed.items() if topic in topics]
        for ws in readers:
            try:
                ws.send(json.dumps({"ev": "topic.message", "topic": topic, "msg": msg, **({"by": by} if by else {})}))
            except Exception:
                pass

    def close(self) -> None:
        self._server.shutdown()
        self._thread.join(timeout=2)
        try:
            os.unlink(self.path)
            os.rmdir(self._folder)
        except OSError:
            pass

    def __enter__(self) -> FakeControl:
        return self

    def __exit__(self, *_: Any) -> None:
        self.close()


def _no_grant(why: str) -> dict[str, Any]:
    return {"ok": False, "error": {"code": "no_grant", "why": why}}
