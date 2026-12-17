"""One connection to a paired robot's control door: pair, say hello, and the skill and app requests.

From the SDK's lampos/client.py, without what a command line never does (events, leases, streams, the sockets a
program on the robot itself uses)."""

from __future__ import annotations

import asyncio
import json
import logging
import re
import socket
import ssl
import sys
import warnings
from typing import Any

from websockets.asyncio.client import ClientConnection, connect as ws_connect
from websockets.exceptions import ConnectionClosed

from . import debug, schema
from .errors import BY_CODE, LampError, NotPaired, SecureConnectionFailed, Unreachable, WrongLamp, from_reply
from .keys import Keyring, Pairing, b64, is_pin, pin_of, proof, unb64

KEEPALIVE_S = 20.0
_log = logging.getLogger("pai.door")


def _tls() -> ssl.SSLContext:
    # The lamp's certificate is its own, self-signed: it is checked against
    # its pin (the full SHA-256 the owner's app shows), not a CA, before any
    # frame is sent.
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    context.check_hostname = False
    context.verify_mode = ssl.CERT_NONE
    return context


# macOS's errno for "no route to host": there, a program the owner never allowed
# on the Local Network setting is refused with it while `ping` still works.
_MAC_NO_ROUTE = 65


def _no_answer(host: str, port: int, error: BaseException) -> str:
    """One line for a lamp that did not answer: the address, the system's own
    reason, and what to check (the same advice as the connect guide's table)."""
    reason = str(error) or type(error).__name__
    line = (
        f"no answer from {host}:{port} ({reason}). Check the lamp's address and make sure "
        "this computer is on the lamp's network. Developer access is on by default after setup. "
        "Check whether the owner disabled Connect SDK. "
        "For a `lamp fake`, it ends when you stop it and a new run has a new address, so start it again and "
        "`lamp pair` again (or use the LAMPOS_HOME it printed)"
    )
    if sys.platform == "darwin" and getattr(error, "errno", None) == _MAC_NO_ROUTE:
        line += (
            "; on a Mac, turn Python on in System Settings, Privacy & Security, Local Network if it is listed; "
            "if it is not, see the connect guide's \"On a Mac when Python is not listed\""
        )
    return line


async def _open(host: str, port: int, pin: str) -> ClientConnection:
    if not is_pin(pin):
        raise WrongLamp("no pin to check the lamp by: the 64 hex the owner's app shows with the code")
    try:
        ws = await ws_connect(
            f"wss://{host}:{port}/v{schema.VERSION}",
            ssl=_tls(),
            max_size=1 << 20,
            ping_interval=KEEPALIVE_S,
        )
    except ssl.SSLError as error:
        # An SSLError is an OSError, but the lamp (or something) DID answer: the
        # network is fine, so say so rather than send the developer to check it.
        reason = getattr(error, "reason", None) or error
        raise SecureConnectionFailed(
            f"something answered at {host}:{port} but the secure connection failed ({reason}): "
            "check that the address is the lamp's and that nothing else answers on its port"
        ) from error
    except (OSError, asyncio.TimeoutError) as error:
        raise Unreachable(_no_answer(host, port, error)) from error
    seen = pin_of(ws.transport.get_extra_info("ssl_object").getpeercert(binary_form=True))
    if seen != pin:
        await ws.close()
        raise WrongLamp(f"the certificate at {host} is not the lamp's: {seen[:16]}..., not {pin[:16]}...")
    return ws


# lamp-control's control socket for a skill's run: the same WebSocket door over a unix socket, no TLS, no pairing,
# let in by a one-run token (docs/control.md, "The control socket"). Not the local agent's socket.
LOCAL_SOCKET = "/run/pai-control/control.sock"


# The local agent's socket (docs/control.md, "The local agent"): where a
# program of the user the owner named, on the lamp itself, reaches the door
# with no pairing. `PAI_AGENT_SOCKET` names another place.
AGENT_SOCKET = "/run/pai-agent/agent.sock"
AGENT_SOCKET_ENV = "PAI_AGENT_SOCKET"
# An installed app's socket (#7415): the lamp gives each Store app one, named by this variable in the app's own
# environment; the kernel's word on who connects is the trust, so there is no pairing, key or token.
APP_SOCKET_ENV = "PAI_APP_SOCKET"
APP_SOCKET = "/run/pai-apps/apps.sock"
# What an app's panel takes (lamp-control checks them again).
PANEL_TITLE_MAX, PANEL_LINES_MAX, PANEL_LINE_MAX = 40, 6, 80
# How long an app's context line lasts unless it says (`context`): a minute. The lamp judges the line and its time
# (at most 120 characters, 1 ms to 10 minutes), as it judges a fact's words (`remember`, 280 once tidied).
CONTEXT_FOR_MS = 60_000


async def _welcome(ws: ClientConnection) -> dict:
    first = json.loads(await asyncio.wait_for(ws.recv(), timeout=5))
    debug.frame("<-", first)
    if first.get("ev") != "welcome" or "nonce" not in first:
        raise LampError("the lamp's first frame was not a welcome", code="bad_welcome")
    try:
        first["nonce_bytes"] = unb64(first["nonce"], 32)
    except ValueError as error:
        raise LampError(f"the welcome's nonce is not 32 bytes of base64: {error}", code="bad_welcome") from error
    return first


def _check(op: str, fields: dict) -> None:
    """The names the schema enumerates, checked before sending."""
    if op not in schema.ops() and op not in schema.app_ops():
        raise LampError(f"no op {op!r} in v{schema.VERSION}", code="bad_request")
    text = fields.get("text")
    if op == "say" and isinstance(text, str):
        # Any control character (Unicode Cc, as Rust's char::is_control), a
        # newline or tab too: the door and the voice refuse them.
        if any(unicodedata.category(c) == "Cc" for c in text):
            raise LampError("text: words, no control characters", code="bad_request")
        if len(text.encode("utf-8")) > SAY_MAX_BYTES:
            raise LampError(f"text: at most {SAY_MAX_BYTES} bytes as the voice takes it", code="bad_request")
    # A gesture's name is held to its shape only, as the door holds it: any
    # body clip, `idle` and `scanning` too (never stricter than the lamp).
    name = fields.get("name")
    if op == "gesture" and name is not None and not (isinstance(name, str) and re.fullmatch(schema.gesture_pattern(), name)):
        raise LampError(
            f"name {name!r}: a lowercase letter, then lowercase letters, digits, _ or -, at most 64", code="bad_request"
        )
    allowed = {
        "colour": schema.colours(),
        "pattern": schema.patterns(),
    }
    for field, names in allowed.items():
        value = fields.get(field)
        if names is not None and value is not None and value not in names:
            raise LampError(f"{field} {value!r}: one of {', '.join(names)}", code="bad_request")
    for value in fields.get("events", ()):
        if value not in schema.events():
            raise _no_event(value)
    # A lease's parts; a `sound.upload`'s or `skill.push`'s `parts` is a count.
    for value in fields.get("parts", ()) if op == "lease.take" else ():
        if value not in schema.parts():
            raise LampError(f"no part {value!r}", code="bad_request")


class Lamp:
    def __init__(self, ws: ClientConnection, welcome: dict, hello: dict):
        self._ws = ws
        self.info: dict = hello.get("lamp") or welcome.get("lamp", {})
        self.grants: list[str] = hello.get("grants", [])
        self._next_id = 1
        self._waiting: dict[int, asyncio.Future] = {}
        self._reader = asyncio.create_task(self._read())

    @staticmethod
    async def pair(
        code: str,
        host: str,
        *,
        pin: str,
        port: int = schema.PORT,
        name: str | None = None,
        keyring: Keyring | None = None,
    ) -> Pairing:
        """Pair this computer with the lamp at `host`, with the owner's
        one-time code and the pin the app shows with it (the certificate's
        full SHA-256, 64 hex). The certificate is checked against the pin
        before any frame is sent (only the TLS handshake and the WebSocket's
        upgrade request go first), so the code's proof never reaches another
        host; there is no pairing without a pin."""
        keyring = keyring or Keyring()
        code = code.replace(" ", "")
        pin = pin.replace(" ", "").replace(":", "").lower()
        if not (len(code) == 8 and code.isdigit()):
            raise LampError("the code is the 8 digits the app shows", code="bad_request")
        ws = await _open(host, port, pin)
        try:
            welcome = await _welcome(ws)
            key = keyring.public()
            ask = {
                "id": 1,
                "op": "pair",
                "name": (name or socket.gethostname())[:64],
                "key": b64(key),
                "proof": b64(proof(code, bytes.fromhex(pin), key, welcome["nonce_bytes"])),
            }
            debug.frame("->", ask)
            await ws.send(json.dumps(ask))
            reply = json.loads(await asyncio.wait_for(ws.recv(), timeout=10))
            debug.frame("<-", reply)
        finally:
            await ws.close()
        if not reply.get("ok"):
            raise from_reply(reply.get("error", {}))
        lamp = welcome["lamp"]
        pairing = Pairing(
            lamp=lamp["id"],
            name=lamp.get("name", ""),
            client=reply["client"],
            grants=reply.get("grants", []),
            fp=pin,
            host=host,
            port=port,
        )
        keyring.remember(pairing)
        return pairing

    @classmethod
    async def connect(cls, lamp: str | None = None, *, keyring: Keyring | None = None) -> "Lamp":
        """Connect to a paired robot (by its id, or the only one paired) and say hello."""
        keyring = keyring or Keyring()
        pairing = keyring.pairing(lamp)
        if pairing is None:
            raise NotPaired("no pairing here for that lamp: run `pai pair` first")
        ws = await _open(pairing.host, pairing.port, pairing.fp)
        try:
            welcome = await _welcome(ws)
            sig = keyring.hello(welcome["nonce_bytes"])
            hello = {"id": 0, "op": "hello", "client": pairing.client, "sig": b64(sig)}
            debug.frame("->", hello)
            await ws.send(json.dumps(hello))
            reply = json.loads(await asyncio.wait_for(ws.recv(), timeout=10))
            debug.frame("<-", reply)
        except BaseException:
            await ws.close()
            raise
        if not reply.get("ok"):
            await ws.close()
            raise from_reply(reply.get("error", {}))
        return cls(ws, welcome, reply)

    async def __aenter__(self) -> "Lamp":
        return self

    async def __aexit__(self, *_exc) -> None:
        await self._ws.close()
        self._reader.cancel()

    async def request(self, op: str, *, on_id: Callable[[int], None] | None = None, **fields: Any) -> dict:
        """Send one request and await its reply; a refusal raises its error.
        `on_id(id)` is told the request's id before it is sent, so a caller can
        match a `done` (or any event naming it) that comes before the reply is
        read."""
        _check(op, fields)
        id_ = self._next_id
        self._next_id += 1
        if on_id is not None:
            on_id(id_)
        future = asyncio.get_running_loop().create_future()
        self._waiting[id_] = future
        try:
            sent = {"id": id_, "op": op, **fields}
            debug.frame("->", sent)
            await self._ws.send(json.dumps(sent))
        except ConnectionClosed as error:
            # The lamp has gone: the same typed `closed` as a request the
            # close cut short, not the socket library's own error. The reader
            # may have failed the future already; it is read here, so asyncio
            # has nothing left to report about it.
            self._waiting.pop(id_, None)
            if future.done():
                future.exception()
            else:
                future.cancel()
            raise LampError("the connection to the lamp closed", code="closed") from error
        reply = await future
        if not reply.get("ok"):
            raise from_reply(reply.get("error", {}))
        return reply

    async def _read(self) -> None:
        try:
            async for text in self._ws:
                if isinstance(text, bytes):
                    continue
                frame = json.loads(text)
                debug.frame("<-", frame)
                future = None
                if "re" in frame and "ok" in frame and frame["re"] is not None:
                    future = self._waiting.pop(frame["re"], None)
                if future is not None and not future.done():
                    future.set_result(frame)
        except ConnectionClosed:
            pass
        finally:
            why = getattr(self._ws, "close_reason", None)
            if why:
                _log.warning("the lamp closed the connection: %s", why)
            waiting, self._waiting = self._waiting, {}
            for future in waiting.values():
                if not future.done():
                    future.set_exception(LampError("the connection to the lamp closed", code="closed"))

    async def push_skill(self, folder) -> dict:
        """Check the skill folder as `pai skill check` does, pack it, and send
        it in parts; returns the lamp's `skill` (what it asks, whether it's
        on or held for the owner's yes). A check error, or a grant this
        pairing lacks, refuses it here, before any byte is sent."""
        from .push import asks_beyond, pack
        from ..store.skillcheck import check

        report = check(folder, shape_required=False)
        if not report.ok:
            raise LampError(f"{report.folder.name}: {report.errors[0]}", code="bad_request")
        for warning in report.warnings:
            # Said, not swallowed: a push without `lampos[check]` goes on, and
            # the developer hears that the lamp checks the shape instead.
            warnings.warn(f"{report.folder.name}: {warning}", stacklevel=2)
        if "skills" not in self.grants:
            raise BY_CODE["no_grant"]("not granted: skills")
        beyond = asks_beyond(folder, self.grants)
        if beyond:
            code, why = beyond
            raise BY_CODE[code](why)
        package = pack(folder)
        parts = package.parts()
        reply: dict = {}
        for part, data in enumerate(parts):
            reply = await self.request(
                "skill.push",
                name=package.name,
                sha256=package.sha256,
                size=len(package.data),
                part=part,
                parts=len(parts),
                data=data,
            )
        skill = reply.get("skill", {})
        # What the lamp kept of the package's `moves/` for `play` (a lamp
        # that has it): `{"kept": [...], "left_out": [{"name", "why"}]}`. A
        # lamp that doesn't say gets the check's own: the moves it would
        # refuse, with `kept` None (not known here).
        if "moves" in reply:
            return {**skill, "moves": reply["moves"]}
        left = [
            {"name": w.split(":", 1)[0].removeprefix("moves/").removesuffix(".json"), "why": w.split(": ", 1)[1]}
            for w in report.warnings
            if w.startswith("moves/")
        ]
        return {**skill, "moves": {"kept": None, "left_out": left}} if left else skill

    async def skills(self) -> list[dict]:
        """This computer's own pushed skills."""
        return (await self.request("skill.list")).get("skills", [])

    async def remove_skill(self, name: str) -> dict:
        """Take one of this computer's own pushed skills off the lamp."""
        return await self.request("skill.remove", name=name)

    # Apps of this computer's own (the `skills` grant too; docs/apps.md): a
    # Store-format package, unsigned, with the pairing as the owner's yes.

    async def push_app(self, path) -> dict:
        """Check the app at `path`, its folder (`app.json`, `src/`, ...) or
        its packed tar, as `lamp app check` does, pack a folder, and send it
        in parts; returns the lamp's `app` once installed (`name`, `title`,
        `version`, `sha256`, `grants`, `net`, `logs`, `updated`, `started`,
        `from`). A re-push of the name replaces this computer's app of it.
        A check error, a package over 4 MiB or signed, or a grant this
        pairing lacks (or `remember`) refuses it here, before any byte is
        sent."""
        from .push import app_asks_beyond, app_for_push, app_parts

        package = app_for_push(path)
        if "skills" not in self.grants:
            raise BY_CODE["no_grant"]("not granted: skills")
        beyond = app_asks_beyond(package.manifest, self.grants)
        if beyond:
            code, why = beyond
            raise BY_CODE[code](why)
        parts = app_parts(package.data)
        reply: dict = {}
        for part, data in enumerate(parts):
            reply = await self.request(
                "app.push",
                name=package.name,
                sha256=package.sha256,
                size=len(package.data),
                part=part,
                parts=len(parts),
                data=data,
            )
        return reply.get("app", {})

    async def apps(self) -> list[dict]:
        """This computer's own pushed apps."""
        return (await self.request("app.list")).get("apps", [])

    async def remove_app(self, name: str) -> dict:
        """Take one of this computer's own pushed apps off the lamp."""
        return await self.request("app.remove", name=name)

