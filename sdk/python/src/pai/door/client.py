"""One connection to a paired robot's control door: pair, say hello, and the skill and app requests.

From the SDK's lampos/client.py, without what a command line never does (events, leases, streams, the sockets a
program on the robot itself uses)."""

from __future__ import annotations

import asyncio
import contextlib
import json
import logging
import os
import re
import socket
import ssl
import sys
import time
import unicodedata
import wave
import warnings
from collections import defaultdict
from typing import Any

from websockets.asyncio.client import ClientConnection, connect as ws_connect
from websockets.exceptions import ConnectionClosed

from . import debug, schema
from .errors import BY_CODE, LampError, NotPaired, SecureConnectionFailed, Unreachable, WrongLamp, from_reply
from .keys import Keyring, Pairing, b64, is_pin, pin_of, proof, unb64

KEEPALIVE_S = 20.0
_log = logging.getLogger("pai.door")
SPEAKER_EVENTS = ("speaker.stats", "speaker.ended")
SPEAKER_RATES = (16_000, 24_000)
SPEAKER_FRAME_MS = 100
SPEAKER_LEAD_MS = 200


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


class SpeakerStream:
    """A running `speaker.stream` (see `Lamp.speaker_stream`): write mono
    S16LE sound with `speaker_write`, or play a WAV with `play_wav`. `info`
    is the lamp's answer (`sample_rate`, `format`, `frame_ms`, `buffer_ms`,
    `source`, `turn`); `stats` is the newest `speaker.stats` (every 2 s);
    `ended` is the lamp's why once it ended the stream (`speaker.ended` of
    this stream's `turn`), None while it runs."""

    def __init__(self, lamp: "Lamp", info: dict):
        self.lamp = lamp
        self.info = info
        self.sample_rate: int = info.get("sample_rate", 16_000)
        self.turn = info.get("turn")
        self.stats: dict | None = None
        self.ended: str | None = None
        self.sequence = 0
        # An odd last byte of a write waits for the next one's first (a sample is two bytes).
        self._rest = b""
        # When the sound written so far has played, on the monotonic clock.
        self._plays_until = 0.0
        self._early: list[dict] = []

    def _event(self, event: dict) -> None:
        # Another stream's end (an old one this computer replaced, whose
        # `turn` is not ours) is not this stream's. Until the answer gives
        # our turn, events are kept and judged then.
        if self.turn is None:
            self._early.append(event)
            return
        if event.get("turn", self.turn) != self.turn:
            return
        if event["ev"] == "speaker.ended":
            self.ended = str(event.get("why", "ended"))
        else:
            self.stats = event

    @property
    def frame_bytes(self) -> int:
        return self.sample_rate * 2 * SPEAKER_FRAME_MS // 1000

    async def speaker_write(self, pcm: bytes) -> None:
        """Send `pcm` (mono signed 16-bit little-endian samples at this
        stream's rate) in binary frames of 100 ms at most, each with its
        `sequence`. It paces nothing: the lamp buffers 300 ms and drops what
        a slow computer's queue can't hold, so a caller sending a clip waits
        between writes (`drain`, or `play_wav`). Raises `closed` once the lamp
        ended the stream (see `ended`)."""
        data = self._rest + bytes(pcm)
        whole = len(data) - len(data) % 2
        data, self._rest = data[:whole], data[whole:]
        for at in range(0, len(data), self.frame_bytes):
            await self._send(data[at : at + self.frame_bytes])

    write = speaker_write

    async def _send(self, samples: bytes) -> None:
        if self.ended is not None:
            raise LampError(f"the speaker stream ended: {self.ended}", code="closed")
        header = json.dumps({"ev": "speaker.audio", "sequence": self.sequence}, separators=(",", ":")).encode()
        try:
            await self.lamp._ws.send(len(header).to_bytes(4, "big") + header + samples)
        except ConnectionClosed as error:
            raise LampError("the connection to the lamp closed", code="closed") from error
        self.sequence += 1
        now = time.monotonic()
        self._plays_until = max(self._plays_until, now) + len(samples) / (self.sample_rate * 2)

    async def drain(self) -> None:
        """Wait until the sound written so far has played, in real time (the
        stream's own count of it, not the lamp's), so the next write or the
        end of the stream doesn't cut it."""
        wait = self._plays_until - time.monotonic()
        if wait > 0:
            await asyncio.sleep(wait)

    async def play_wav(self, path: str | os.PathLike) -> None:
        """Play a WAV file of 16-bit mono PCM at this stream's rate, written
        in real time, in 20 ms frames; returns when it has been played
        (the lamp's own buffer too). Any other WAV is a `bad_request`."""
        try:
            clip = wave.open(str(path), "rb")
        except (OSError, EOFError, wave.Error) as error:
            raise LampError(f"{path}: not a WAV that can be read: {error}", code="bad_request") from error
        with clip:
            if clip.getnchannels() != 1 or clip.getsampwidth() != 2 or clip.getcomptype() != "NONE":
                raise LampError(f"{path}: a WAV of 16-bit mono PCM is needed", code="bad_request")
            rate = clip.getframerate()
            if rate not in SPEAKER_RATES:
                raise LampError(f"{path}: {rate} Hz; a speaker stream takes 16000 or 24000", code="bad_request")
            if rate != self.sample_rate:
                raise LampError(
                    f"{path}: {rate} Hz, but this stream takes {self.sample_rate}: "
                    f"open it with speaker_stream(sample_rate={rate})",
                    code="bad_request",
                )
            pcm = clip.readframes(clip.getnframes())
        await self.play_pcm(pcm)

    async def play_pcm(self, pcm: bytes, lead_ms: int = SPEAKER_LEAD_MS) -> None:
        """`pcm` written in real time as `play_wav` does, in 20 ms frames,
        returning when it has been played. Each frame goes `lead_ms` before its
        play time (200 ms unless given, at most 250): the lamp starts a stream
        only once it holds 120 ms and keeps at most 300 ms of it, so a lead
        over 120 ms is what adds to what it holds, and a late send is caught
        up rather than added to. 0 paces each frame at its own play time. On
        lamp-xxxx (23 Nov, 6 streams of 30 s each, one laptop over Wi-Fi):
        underruns 8 at a lead of 0, 9 at 100 and 4 at 200 (#8373)."""
        lead = max(0, min(int(lead_ms), 250)) / 1000
        start = time.monotonic()
        step = self.sample_rate * 2 * 20 // 1000
        sent = 0
        for at in range(0, len(pcm), step):
            # A frame goes at its own time less the lead, so a slow send is caught up, not added to.
            wait = start + sent / (self.sample_rate * 2) - lead - time.monotonic()
            if wait > 0:
                await asyncio.sleep(wait)
            piece = pcm[at : at + step]
            await self.speaker_write(piece)
            sent += len(piece)
        await self.drain()
        await asyncio.sleep(self.info.get("buffer_ms", 0) / 1000)


class Lamp:
    def __init__(self, ws: ClientConnection, welcome: dict, hello: dict):
        self._ws = ws
        self.info: dict = hello.get("lamp") or welcome.get("lamp", {})
        self.grants: list[str] = hello.get("grants", [])
        self.build = self.info.get("build") or hello.get("build")
        self._handlers: dict[str, list] = defaultdict(list)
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
                for handler in list(self._handlers.get(frame.get("ev"), ())):
                    handler(frame)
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

    async def speaker_stream_request(self, on: bool = True, sample_rate: int | None = None) -> dict:
        """The plain `speaker.stream` request, as `microphone_stream` is:
        `on` True opens it (replacing any stream of this lamp, whose
        connection is told `speaker.ended` `replaced`), False ends it.
        `sample_rate` is 16000 (the lamp's default) or 24000. Answers
        `sample_rate`, `format` (`s16le`), `frame_ms`, `buffer_ms`, `source`
        and `turn`. Prefer `speaker_stream`, which also sends the sound."""
        fields: dict[str, Any] = {"on": on}
        if sample_rate is not None:
            fields["sample_rate"] = sample_rate
        return await self.request("speaker.stream", **fields)

    @contextlib.asynccontextmanager
    async def speaker_stream(self, sample_rate: int = 16_000):
        """Play sound of your own through the lamp's speaker:

            async with lamp.speaker_stream() as out:
                await out.speaker_write(pcm)   # mono S16LE, 16 kHz
                await out.play_wav("clip.wav")

        Needs the `speaker` grant, which the owner ticks at pairing and is
        never pre-ticked: it lets a program sound like a person, so the
        pairing screen says so. The lamp plays it through its own speaker
        path (the person's volume; never while private or muted; words the
        lamp speaks and a stream don't mix), shows the ring's mark, and ends
        the stream after 2 s with no frame, 10 minutes, or when the lamp or
        the person speaks: `out.ended` says why. `sample_rate` is 16000
        (the default) or 24000. Leaving the block ends the stream."""
        if sample_rate not in SPEAKER_RATES:
            raise LampError(f"sample_rate: 16000 or 24000, not {sample_rate!r}", code="bad_request")
        # Heard from before the request, so an end that comes with or right
        # after the answer is not missed; its turn is known at the answer.
        out = SpeakerStream(self, {})
        for event in SPEAKER_EVENTS:
            self._handlers[event].append(out._event)
        try:
            info = await self.speaker_stream_request(True, sample_rate)
            out.info, out.sample_rate, out.turn = info, info.get("sample_rate", sample_rate), info.get("turn", 0)
            early, out._early = out._early, []
            for event in early:
                out._event(event)
            yield out
        finally:
            for event in SPEAKER_EVENTS:
                handlers = self._handlers.get(event, [])
                if out._event in handlers:
                    handlers.remove(out._event)
                if not handlers:
                    self._handlers.pop(event, None)
            # An end the lamp told is already over; and a closed connection has nothing to end.
            if out.ended is None and out.turn is not None:
                with contextlib.suppress(LampError):
                    await self.speaker_stream_request(False)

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

