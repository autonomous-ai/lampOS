"""The handshake of the ROS-style door (docs/ros-door.md): our pairing, then `ros`, then the kit's frames.

Synchronous, as the kit's client is: the TLS and pin check, the welcome, the pairing's `hello`, the op
`ros`; after its ok the same WebSocket carries Foxglove JSON frames and is handed to `client.Lamp`.
"""

from __future__ import annotations

import json
import os
import ssl
import sys
import time
from typing import Any

from websockets.exceptions import WebSocketException
from websockets.sync.client import connect as _connect, unix_connect as _unix_connect

from .. import client as door
from .. import debug, errors, schema
from ..errors import LampError, NotPaired, SecureConnectionFailed, Unreachable, WrongLamp, from_reply
from ..keys import Keyring, b64, is_pin, pin_of, unb64
from . import client
from .errors import NotConnected

_MAX_MESSAGE = 8 << 20  # the writer's budget (T3): one frame never above it


def _say(ws: Any, frame: dict) -> None:
    debug.frame("->", frame)
    ws.send(json.dumps(frame))


def _hear(ws: Any, timeout: float) -> dict:
    frame = json.loads(ws.recv(timeout=timeout))
    debug.frame("<-", frame)
    return frame


def _reply(ws: Any, number: int, timeout: float) -> dict:
    """The answer to request `number`, skipping the door's own events."""
    deadline = time.monotonic() + timeout
    while True:
        frame = _hear(ws, max(0.001, deadline - time.monotonic()))
        if frame.get("re") == number:
            return frame


def _switch(ws: Any, timeout: float) -> None:
    """After `hello`: ask for `ros`; a refusal is the door's own error (`no_grant`, `off`, `rate`, ...)."""
    _say(ws, {"id": 2, "op": "ros"})
    answer = _reply(ws, 2, timeout)
    if not answer.get("ok"):
        ws.close()
        raise from_reply(answer.get("error", {}))


def _welcome(ws: Any, timeout: float) -> bytes:
    first = _hear(ws, timeout)
    if first.get("ev") != "welcome" or "nonce" not in first:
        raise LampError("the lamp's first frame was not a welcome", code="bad_welcome")
    return unb64(first["nonce"], 32)


def choose(keyring: Keyring, lamp: str | None, host: str | None) -> tuple[Any, str | None]:
    """The pairing to use, and the address to dial instead of its kept one (or None).

    Kit programs name a lamp by its host (`lamp.connect("lamp-xxxx.local")` or `LAMP=lamp-xxxx.local`); ours
    are paired by id. So `lamp` is a pairing's id, else a pairing's kept host, else (with one pairing) an address
    for that one: the pin still says it is that lamp. With nothing named, `LAMP` is that address, else the only pairing."""
    pairings = keyring.pairings()
    if host is None and lamp is None:
        named = os.environ.get("LAMP", "").strip()
        lamp = named or None
    if lamp is not None:
        if lamp in pairings:
            return pairings[lamp], host
        bare = lamp.rsplit(":", 1)[0] if lamp.count(":") == 1 else lamp
        for each in pairings.values():
            if each.host in (lamp, bare):
                return each, host
        if len(pairings) == 1:
            return next(iter(pairings.values())), host or lamp
        return None, host
    return keyring.pairing(None), host


# The first tries' share of the timeout. A lamp answers the upgrade in tens of milliseconds; a
# request that is lost is never answered at all (see _upgrade), so waiting longer buys nothing.
_TRIES = (1.0, 2.0)


def _upgrade(url: str, timeout: float) -> Any:
    """The TLS connection and the WebSocket upgrade, tried again when the upgrade goes unanswered.

    websockets' sync client starts its reading thread before it writes the upgrade request. A
    lamp's TLS 1.3 sends session tickets right after the handshake, and that thread reading them
    while the request is written on the same TLS connection loses the request now and then (about
    1 in 25 connects on the laptop; the lamp never sees it and the client waits out its timeout).
    asyncio and the JS client use one thread and are not hit. A fresh connection is not hit again
    any more often, so short tries within the caller's timeout replace a 5 s stall with a ~1 s one.
    """
    deadline = time.monotonic() + timeout
    for share in (*_TRIES, None):
        left = deadline - time.monotonic()
        wait = left if share is None else min(share, left)
        try:
            return _connect(url, ssl=door._tls(), max_size=_MAX_MESSAGE, open_timeout=wait, compression=None, proxy=None)
        except TimeoutError:
            if share is None or deadline - time.monotonic() <= 0:
                raise
            if debug.on():
                print(f"lampos no answer to the upgrade within {wait:.1f} s: trying a fresh connection", file=sys.stderr, flush=True)
    raise AssertionError("unreachable")


def open_door(lamp: str | None = None, *, host: str | None = None, port: int | None = None, keyring: Keyring | None = None, timeout: float = 5.0) -> client.Lamp:
    """A paired computer's connection: TLS pinned to the lamp's certificate, `hello`, `ros`."""
    keyring = keyring or Keyring()
    pairing, host = choose(keyring, lamp, host)
    if pairing is None:
        raise NotPaired("no pairing here for that lamp: run `lamp pair` first")
    if not is_pin(pairing.fp):
        raise WrongLamp("no pin to check the lamp by: pair again")
    where, number = host or pairing.host, port or pairing.port
    try:
        ws = _upgrade(f"wss://{where}:{number}/v{schema.VERSION}", timeout)
    except ssl.SSLError as error:
        raise NotConnected(f"something answered at {where}:{number} but the secure connection failed ({error}): is it the lamp's address?") from error
    except (OSError, TimeoutError, WebSocketException) as error:
        raise NotConnected(f"nothing answered at {where}:{number} ({error}): is the lamp on, on this network, with developer access on?") from error
    try:
        seen = pin_of(ws.socket.getpeercert(binary_form=True))
        if seen != pairing.fp:
            raise WrongLamp(f"the certificate at {where} is not the lamp's: {seen[:16]}..., not {pairing.fp[:16]}...")
        nonce = _welcome(ws, timeout)
        _say(ws, {"id": 1, "op": "hello", "client": pairing.client, "sig": b64(keyring.hello(nonce))})
        answer = _reply(ws, 1, timeout)
        if not answer.get("ok"):
            raise from_reply(answer.get("error", {}))
        _switch(ws, timeout)
        return client.Lamp(f"wss://{where}:{number}", timeout=timeout, ws=ws, client_id=answer.get("client") or pairing.client)
    except BaseException:
        ws.close()
        raise


def open_app(path: str | None = None, *, timeout: float = 5.0) -> client.Lamp:
    """An installed app's connection on the app socket (no pairing; the manifest's grants), then `ros`."""
    path = path or os.environ.get(door.APP_SOCKET_ENV) or door.APP_SOCKET
    try:
        ws = _unix_connect(path, uri=f"ws://localhost/v{schema.VERSION}", max_size=_MAX_MESSAGE, open_timeout=timeout, compression=None)
    except (OSError, TimeoutError, WebSocketException) as error:
        raise errors.LampError(f"no app socket at {path}: pass `path`, or set {door.APP_SOCKET_ENV}", code="no_app_socket") from error
    try:
        _welcome(ws, timeout)
        _say(ws, {"id": 1, "op": "hello", "client": "c_0", "sig": b64(bytes(64))})
        answer = _reply(ws, 1, timeout)
        if not answer.get("ok"):
            raise from_reply(answer.get("error", {}))
        _switch(ws, timeout)
        app = answer.get("app")
        said = answer.get("client") or (door.app_client(app) if isinstance(app, str) and app else None)
        return client.Lamp(f"unix:{path}", timeout=timeout, ws=ws, client_id=said)
    except BaseException:
        ws.close()
        raise
