"""The lamp, from a developer's computer: pair once, then connect, listen and act.

    async with await Lamp.connect() as lamp:
        lamp.on("person.arrived", lambda event: lamp.gesture("greeting"))
        await lamp.wait_closed()

Every message is docs/control.schema.json's. The client checks the names it
sends against the schema before sending, and turns a refusal into a typed
error (`lampos.errors`).
"""

from __future__ import annotations

import asyncio
import base64
import contextlib
import hashlib
import inspect
import json
import logging
import os
import re
import socket
import ssl
import stat
import sys
import time
import unicodedata
import wave
import warnings
from collections import defaultdict
from pathlib import Path
from typing import Any, Callable

from websockets.asyncio.client import ClientConnection, connect as ws_connect, unix_connect
from websockets.exceptions import ConnectionClosed, WebSocketException

from . import debug, errors, schema
from .errors import BY_CODE, LampError, NotPaired, SecureConnectionFailed, Unreachable, WrongLamp, from_reply
from .keys import Keyring, Pairing, b64, is_pin, pin_of, proof, unb64
from .moves import POSES_STEP_MS, poses_to_frames

Handler = Callable[[dict], Any]

# A ping this often keeps a connection that only listens open: the lamp
# closes one quiet for 2 minutes (lamp-control's QUIET_MAX, #3778).
KEEPALIVE_S = 20.0
# The actions lamp-control answers `{"to":"body"}` with no `done` after
# (docs/control.md): a wait for them ends at that answer. `say` and
# `turn.start` answer `{"to":"voice"}` and their `done` does follow.
# Ended at their answer by a lamp-control that doesn't say `motion_done` in
# hello's limits (from before #4209): it hands them to the body and says
# nothing back.
ENDS_AT_REPLY = frozenset({"gesture", "move", "express", "play"})
# A phrase's floor in letters and digits, lamp-control's PHRASE_MIN_LETTERS.
# The SDK's check is a pre-check: it may let through what the lamp refuses,
# never the other way.
PHRASE_MIN_LETTERS = 8


class _OnPhrases:
    """A `phrase.heard` handler given `phrases=`: called only for those phrases, not for every phrase another
    handler of the same connection listens for (the lamp is asked for all of them, once). Phrases compare
    lowercased, as lamp-control lowercases them (`str::to_lowercase`, `protocol::phrase_words`) and as the JS SDK does
    (`toLowerCase`), never case-folded: the same rule everywhere, so a handler never misses a phrase the lamp said. It compares equal to
    the handler it wraps, so `off()` and a refused subscription take it back off by the handler itself."""

    def __init__(self, handler: Handler, phrases: list[str]) -> None:
        self.handler = handler
        self.phrases = {phrase.lower() for phrase in phrases}

    def __call__(self, event: dict) -> Any:
        said = event.get("phrase")
        if isinstance(said, str) and said.lower() not in self.phrases:
            return None
        return self.handler(event)

    def __eq__(self, other: object) -> bool:
        return other is self or other == self.handler

    __hash__ = None  # type: ignore[assignment]


def _short_phrase(phrases: list[str] | None) -> None:
    """Refuse a phrase under the lamp's floor before it leaves the computer,
    in the lamp's words; the lamp checks it again."""
    for phrase in phrases or ():
        # The lamp counts Unicode Alphabetic or Numeric, which takes in marks
        # such as Devanagari's vowel signs; the stdlib has no Alphabetic, so
        # count letters, marks and numbers, a superset (Nine's and
        # harness-reviewer's P2 on #3914).
        if sum(unicodedata.category(c)[0] in "LMN" for c in phrase) < PHRASE_MIN_LETTERS:
            shown = json.dumps(phrase, ensure_ascii=False)
            raise BY_CODE["bad_request"](f"phrases: {shown} is too short: {PHRASE_MIN_LETTERS} letters at least")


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
        f"no answer from {host}:{port} ({reason}): check the lamp's address, that the owner "
        "turned developer access on in the app, and that this computer is on the lamp's network; "
        "for a `lamp fake`, it ends when you stop it and a new run has a new address, so start it again and "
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
LOCAL_SOCKET = "/run/lampos-control/control.sock"


# The local agent's socket (docs/control.md, "The local agent"): where a
# program of the user the owner named, on the lamp itself, reaches the door
# with no pairing. `LAMPOS_AGENT_SOCKET` names another place.
AGENT_SOCKET = "/run/lampos-agent/agent.sock"
AGENT_SOCKET_ENV = "LAMPOS_AGENT_SOCKET"
# An installed app's socket (#7415): the lamp gives each Store app one, named by this variable in the app's own
# environment; the kernel's word on who connects is the trust, so there is no pairing, key or token.
APP_SOCKET_ENV = "LAMP_APP_SOCKET"
APP_SOCKET = "/run/lampos-apps/apps.sock"


def _named_client(text: str) -> str:
    """The id lamp-control gives a connection named by `text`: `c_` and 16 hex of its SHA-256."""
    return "c_" + hashlib.sha256(text.encode()).hexdigest()[:16]


def app_client(name: str) -> str:
    """An installed app's client id, as lamp-control makes it from the app's name (app_socket.rs `app_client`):
    what its `app/<id>/` bus topics are named with."""
    return _named_client(f"app:{name}")


def run_client(run: str) -> str:
    """A skill run's client id, as lamp-control makes it from the run (runs.rs `run_client`)."""
    return _named_client(f"skill-run:{run}")


# What an app's panel takes (lamp-control checks them again).
PANEL_TITLE_MAX, PANEL_LINES_MAX, PANEL_LINE_MAX = 40, 6, 80
# How long an app's context line lasts unless it says (`context`): a minute. The lamp judges the line and its time
# (at most 120 characters, 1 ms to 10 minutes), as it judges a fact's words (`remember`, 280 once tidied).
CONTEXT_FOR_MS = 60_000


def _agent_socket() -> str | None:
    """The agent socket's path if there is one here (a socket file), else None."""
    path = os.environ.get(AGENT_SOCKET_ENV) or AGENT_SOCKET
    try:
        return path if stat.S_ISSOCK(os.stat(path).st_mode) else None
    except OSError:
        return None


async def _open_local(path: str) -> ClientConnection:
    """The door's WebSocket on the agent socket: no TLS and no pin; the socket's
    own check (the kernel's word on who connects) is what lets this program in."""
    return await unix_connect(
        path,
        f"ws://lamp.local/v{schema.VERSION}",
        max_size=1 << 20,
        ping_interval=KEEPALIVE_S,
    )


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


def _hex(colour) -> str:
    """`"#rrggbb"` from `"#rrggbb"` or `(r, g, b)`, each 0-255."""
    if isinstance(colour, str):
        return colour
    red, green, blue = colour
    if not all(isinstance(c, int) and 0 <= c <= 255 for c in (red, green, blue)):
        raise LampError(f"a colour's channels are 0 to 255: {colour!r}", code="bad_request")
    return f"#{red:02x}{green:02x}{blue:02x}"


# The longest say's text in UTF-8 bytes: the voice's own cap, which
# lamp-control holds too (protocol.rs SAY_MAX_BYTES, lamp-voice's
# MOST_WORDS_BYTES), checked here at the same bytes, never stricter.
SAY_MAX_BYTES = 900
# A `pose` request's longest JPEG: 204800 characters of base64 (protocol.rs
# POSE_JPEG_MAX_CHARS), 150 KiB of picture, so the frame stays under 256 KiB.
POSE_JPEG_MAX_CHARS = 204800
POSE_JPEG_MAX_BYTES = POSE_JPEG_MAX_CHARS // 4 * 3
# The 17 COCO keypoints a pose's `keypoints` come in, in this order.
POSE_KEYPOINTS = (
    "nose", "left_eye", "right_eye", "left_ear", "right_ear",
    "left_shoulder", "right_shoulder", "left_elbow", "right_elbow",
    "left_wrist", "right_wrist", "left_hip", "right_hip",
    "left_knee", "right_knee", "left_ankle", "right_ankle",
)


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


def _no_event(name: str, *, on: bool = False) -> LampError:
    """The refusal for a name that is no event, with the event the name was
    meant for when it is a lease's or a look's end (`lease.ended` is `lease`,
    state `lost`)."""
    if name in ("lease", "done"):
        # Known to `on`, but sent to you with no subscription.
        return LampError(
            f"no event {name!r} to subscribe to: it comes without subscribing, "
            f"hear it with lamp.on({name!r}, handler)",
            code="bad_request",
        )
    if name.startswith("lease"):
        hint = (
            "a lease's changes come as the event 'lease' (state held, suspended or lost, "
            "and why): lamp.on('lease', handler)"
        )
    elif name.startswith("done"):
        hint = "the end of a look or a move comes as the event 'done': lamp.on('done', handler)"
    else:
        if on:
            # What `on` takes: the schema's, the streams' and the two that come unasked.
            names = sorted({*schema.events(), *CAMERA_EVENTS, *MICROPHONE_EVENTS, *SPEAKER_EVENTS})
            hint = f"one of {', '.join(names)}, or 'lease' or 'done'"
        else:
            hint = f"one of {', '.join(sorted(schema.events()))}"
    return LampError(f"no event {name!r}: {hint}", code="bad_request")


def binary_frame(message: bytes) -> dict:
    """A binary frame, a fast stream's `camera.frame` or a microphone
    stream's `microphone.audio`: its header, with the JPEG or the samples as
    `data` (bytes)."""
    length = int.from_bytes(message[:4], "big")
    frame = json.loads(message[4 : 4 + length])
    frame["data"] = message[4 + length :]
    return frame


# Events that come with a request, never subscribed to: a camera stream's,
# and a microphone stream's.
CAMERA_EVENTS = ("camera.frame", "camera.ended")
MICROPHONE_EVENTS = ("microphone.audio", "microphone.ended")
# A speaker stream's, also never subscribed to: its stats every 2 s and its end.
SPEAKER_EVENTS = ("speaker.stats", "speaker.ended")

# What the lamp takes of a speaker stream (docs/control.md, "The speaker"):
# mono S16LE at 16 kHz (the default) or 24 kHz, in binary messages of at most
# 9,600 bytes of samples; this client sends 100 ms at most, the frame length
# the lamp announces (`frame_ms`).
SPEAKER_RATES = (16_000, 24_000)
SPEAKER_FRAME_MAX_BYTES = 9_600
SPEAKER_FRAME_MS = 100
# How far ahead of its play time `play_pcm` sends a frame, in ms: over the lamp's 120 ms prefill, under its 300 ms hold (#8373).
SPEAKER_LEAD_MS = 200

# `keep_connected`'s pauses before connecting again, in seconds: the first
# after a closed connection, then longer while the lamp can't be reached (a
# restart takes a few seconds; an update about a minute).
RECONNECT_PAUSES = (1.0, 2.0, 5.0, 10.0)

_log = logging.getLogger("lampos")


def _said(task: "asyncio.Future", name: str) -> None:
    """Says an async handler's exception: nobody else awaits it."""
    if not task.cancelled() and task.exception() is not None:
        _log.error("your handler for %s raised", name, exc_info=task.exception())


class Subscription:
    """What `Lamp.on` returns: an awaitable, not a future. Awaited, it raises
    the lamp's refusal; one nobody awaits is raised by `Lamp.wait_closed`
    instead, never lost."""

    def __init__(self, task: asyncio.Future, lamp: "Lamp | None" = None):
        self.task = task
        self.awaited = False
        self._lamp = lamp

    def __await__(self):
        self.awaited = True
        # A refusal that came before this await was kept for `wait_closed`;
        # it is the caller's now, and only it leaves the list.
        lamp = self._lamp
        if lamp is not None and self.task.done() and not self.task.cancelled():
            error = self.task.exception()
            if error is not None:
                lamp._refusals = [kept for kept in lamp._refusals if kept is not error]
        return self.task.__await__()

    def done(self) -> bool:
        return self.task.done()


class Lease:
    """A lease on some of the lamp's parts, renewed for its holder until it is
    released or lost. `state` follows the lamp's lease events."""

    def __init__(self, lamp: "Lamp", parts: list[str], for_ms: int, why: str | None):
        self.lamp = lamp
        self.parts = parts
        self.for_ms = for_ms
        self.why = why
        self.id: str | None = None
        self.state = "none"
        self.lost_why: str | None = None
        self._renewing: asyncio.Task | None = None

    async def take(self) -> "Lease":
        fields: dict[str, Any] = {"parts": self.parts, "for_ms": self.for_ms}
        if self.why:
            fields["why"] = self.why
        reply = await self.lamp.request("lease.take", **fields)
        self.id = reply["lease"]
        self.state = "held"
        self.lamp._leases[self.id] = self
        self._renewing = asyncio.create_task(self._renew())
        return self

    async def _renew(self) -> None:
        # Renewed at half its time, so one late renewal does not lose it; a
        # lamp that says no (10 min a take, or lost) ends the renewing.
        while self.state in ("held", "suspended"):
            await asyncio.sleep(self.for_ms / 2000)
            if self.state not in ("held", "suspended"):
                return
            try:
                await self.lamp.request("lease.renew", lease=self.id, for_ms=self.for_ms)
            except LampError as error:
                self.state, self.lost_why = "lost", error.why
                return

    def _event(self, event: dict) -> None:
        self.state = event["state"]
        if self.state == "lost":
            self.lost_why = event.get("why")

    @property
    def held(self) -> bool:
        return self.state == "held"

    async def release(self) -> None:
        if self._renewing:
            self._renewing.cancel()
        if self.id and self.state in ("held", "suspended"):
            self.state = "released"
            try:
                await self.lamp.request("lease.release", lease=self.id)
            except LampError:
                pass

    async def __aenter__(self) -> "Lease":
        return await self.take()

    async def __aexit__(self, *_exc) -> None:
        await self.release()


class Following:
    """The head following a hand (`look` at `"hand"`), under a body lease of
    its own. lamp-body follows on the lamp, waiting while the hand is gone,
    until `stop()`, the client's `stop`, another look, or the lamp taking
    the body back (a hand on the head, a conversation). lamp-control
    answers `{"to": "body", "follow": "hand"}` and says no `done`, so
    `ended` is told here: `{"how": "finished", "why": "stopped"}`, or
    `{"how": "cut_short", "why": "stop" | "another look" | the lease's why}`.
    The client's `stop` lets go of its lease too. After another look the
    lease stays held, since that look runs under it, and the lamp's own life
    stands back until `stop()` or the block ends; a new `follow_hand()` lets
    go of it first. Where the hand is comes as `hand` events
    (`lamp.on("hand", ...)`): `seen` with `x`, `y`, `size`, `open`,
    `confidence`, and `seen: false` once it's gone. Needs the `body` and
    `look` grants."""

    def __init__(self, lamp: "Lamp", for_ms: int, why: str | None):
        self.lamp = lamp
        self.lease = Lease(lamp, ["body"], for_ms, why)
        self.ended: asyncio.Future = asyncio.get_running_loop().create_future()

    async def start(self) -> "Following":
        # One following a connection: the one before it ends, and its lease
        # is let go, or this one's take would be refused `busy`.
        before = self.lamp._following
        if before is not None:
            before.end("cut_short", "another look")
            await before._end()
        await self.lease.take()
        self.lamp.on("lease", self._lease_event)
        try:
            reply = await self.lamp.request("look", at="hand")
        except BaseException:
            await self._end()
            raise
        if reply.get("follow") != "hand":
            # A lamp that took the look but doesn't say it follows (a
            # lamp-control from before #4183): let go rather than claim it does.
            await self._end()
            raise errors.BY_CODE["refused"]("this lamp doesn't follow a hand yet")
        # Another look or a stop from this client ends it (`Lamp.look`,
        # `Lamp.stop`).
        self.lamp._following = self
        return self

    def end(self, how: str, why: str | None) -> None:
        if not self.ended.done():
            self.ended.set_result({"how": how, "why": why})

    def _lease_event(self, event: dict) -> None:
        if event.get("lease") == self.lease.id and event.get("state") == "lost":
            self.end("cut_short", event.get("why"))

    @property
    def following(self) -> bool:
        return not self.ended.done() and self.lease.held

    async def wait(self) -> dict:
        """Until it ends: how, and why."""
        return await asyncio.shield(self.ended)

    async def stop(self) -> dict:
        """Stop following: the lease is let go, and the head goes back to the
        lamp's own pose. Says how it ended (`finished`, "stopped", if it was
        still following)."""
        self.end("finished", "stopped")
        await self._end()
        return self.ended.result()

    async def _end(self) -> None:
        # The lamp keeps it while its lease is held, so a new following can
        # let go of it.
        if self.lamp._following is self:
            self.lamp._following = None
        self.lamp.off("lease", self._lease_event)
        await self.lease.release()

    async def __aenter__(self) -> "Following":
        return await self.start()

    async def __aexit__(self, *_exc) -> None:
        await self.stop()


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
        lamp-75c9 (23 Nov, 6 streams of 30 s each, one laptop over Wi-Fi):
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


class Notes:
    """This computer's notes on the lamp: `await lamp.notes.set("mood",
    {"calm": True})`, `get`, `delete`, `list` (see `Lamp.notes_set`)."""

    def __init__(self, lamp: "Lamp") -> None:
        self._lamp = lamp

    async def set(self, key: str, value: Any) -> dict:
        return await self._lamp.notes_set(key, value)

    async def get(self, key: str, default: Any = None) -> Any:
        return await self._lamp.notes_get(key, default)

    async def delete(self, key: str) -> bool:
        return await self._lamp.notes_delete(key)

    async def list(self, prefix: str = "") -> dict:
        return await self._lamp.notes_list(prefix)


class LightHold:
    """A light kept on by `Lamp.hold_light`: asked again every half of the hold
    limit until `stop()` or a refusal."""

    def __init__(self, lamp: "Lamp", colour: str, level: int, pattern: str | None, hold_ms: int, on_error: Callable | None):
        self._task = asyncio.create_task(self._keep(lamp, colour, level, pattern, hold_ms, on_error))

    async def _keep(self, lamp, colour, level, pattern, hold_ms, on_error) -> None:
        while True:
            await asyncio.sleep(max(1.0, hold_ms / 2000))
            try:
                await lamp.light(colour, level, hold_ms, pattern)
            except LampError as error:
                if on_error is not None:
                    on_error(error)
                else:
                    warnings.warn(f"lampos: hold_light ended: {error}")
                return

    def stop(self) -> None:
        self._task.cancel()


class Lamp:
    """A connection to one paired lamp."""

    def __init__(self, ws: ClientConnection, welcome: dict, hello: dict):
        self._ws = ws
        self.welcome = welcome
        self.info: dict = hello.get("lamp") or welcome.get("lamp", {})
        self.grants: list[str] = hello.get("grants", [])
        self.limits: dict = hello.get("limits", {})
        self._next_id = 1
        self.close_reason: str | None = None  # why the lamp closed the connection, when it said
        # The run this connection is for, when the lamp says (a token's `hello`).
        self.run: str | None = hello.get("run")
        self.skill: str | None = hello.get("skill")  # and the skill it runs for
        # The installed app this connection is and its version, when the lamp says (an app socket's `hello`, or its
        # `welcome`): `connect_app`.
        self.app: str | None = hello.get("app") or welcome.get("app")
        self.app_version: str | None = hello.get("version") or welcome.get("version")
        # Whether the lamp sends this app the model's tool calls (`app.call`): an app socket's `hello` says `tools: true`
        # only with LAMP_APP_TOOLS on (#8406); False otherwise, and from a lamp built before it.
        self.tools: bool = hello.get("tools") is True
        self._waiting: dict[int, asyncio.Future] = {}
        self._done: dict[int, asyncio.Future] = {}
        self._handlers: dict[str, list[Handler]] = defaultdict(list)
        self._phrases: list[str] = []
        self._leases: dict[str, Lease] = {}
        # The hand this connection's head follows, if any (`follow_hand`).
        self._following: Following | None = None
        self._tasks: set[asyncio.Task] = set()
        # The first refusal of a subscription nobody awaited: `wait_closed`
        # raises it, so a listener the lamp refused never waits in silence
        # (harness-reviewer's P2 on #3760).
        # Refusals of subscriptions nobody awaited, oldest first, for
        # `wait_closed`; `_refused` is set when one is added.
        self._refusals: list[BaseException] = []
        self._refused = asyncio.Event()
        self._reader = asyncio.create_task(self._read())

    # Pairing and connecting.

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
    async def connect(
        cls,
        lamp: str | None = None,
        *,
        host: str | None = None,
        keyring: Keyring | None = None,
    ) -> "Lamp":
        """Connect to a paired lamp (by its id, or the only one paired) and
        say hello. With no pairing and no `host`, inside a skill's run on the
        lamp (`LAMP_CONTROL_TOKEN` set and not empty) it is `Lamp.local(token)`:
        the run's own grants, not the local agent's. A pairing, when there is
        one, wins as before."""
        keyring = keyring or Keyring()
        pairing = keyring.pairing(lamp)
        local = None
        if pairing is None and not host:
            token = (os.environ.get("LAMP_CONTROL_TOKEN") or "").strip()
            if token:
                return await cls.local(token)
        if pairing is None:
            # On the lamp itself, as the user the owner turned on: no pairing,
            # the agent socket. Never when a `host` was asked for.
            local = None if host else _agent_socket()
            if local is None:
                raise NotPaired("no pairing here for that lamp: run `lamp pair` first")
            ws = await _open_local(local)
        else:
            ws = await _open(host or pairing.host, pairing.port, pairing.fp)
        try:
            welcome = await _welcome(ws)
            if local is not None:
                # The socket's peer check has already said who this is: a
                # well-formed client and signature, neither read.
                hello = {"id": 0, "op": "hello", "client": "c_0", "sig": b64(bytes(64))}
            else:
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

    @classmethod
    async def connect_app(cls, *, path: str | None = None) -> "Lamp":
        """Connect, as an app the owner installed from the Store, to the socket the lamp made for it: `path`, or
        `LAMP_APP_SOCKET` in the environment (the unit sets it), or `/run/lampos-apps/apps.sock`. No pairing, key or
        token: the lamp knows the app by the kernel's word on who connects (its own cgroup), so `hello` is client `c_0`
        and a zero signature, neither read, and the grants are the installed manifest's, never the app's own word.
        `lamp.app` and `lamp.app_version` are the app's name and version, as the lamp says them. No socket is
        `no_app_socket`, in words that name the variable."""
        path = path or os.environ.get(APP_SOCKET_ENV) or APP_SOCKET
        try:
            is_socket = stat.S_ISSOCK(os.stat(path).st_mode)
        except OSError:
            is_socket = False
        if not is_socket:
            raise LampError(
                f"no app socket at {path}: pass `path`, or set {APP_SOCKET_ENV} (the lamp sets it for an installed app)",
                code="no_app_socket",
            )
        ws = await unix_connect(path, uri=f"ws://localhost/v{schema.VERSION}", max_size=1 << 20, ping_interval=KEEPALIVE_S)
        try:
            welcome = await _welcome(ws)
            hello = {"id": 0, "op": "hello", "client": "c_0", "sig": b64(bytes(64))}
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

    @classmethod
    async def local(cls, token: str | None = None, *, path: str | None = None) -> "Lamp":
        """Connect to lamp-control's control socket on the lamp itself, as a skill's run: the same door as a paired
        computer's, over a unix socket, let in by the run's one-run `token` (default: `LAMP_CONTROL_TOKEN` in the
        environment) with exactly the grants the owner's yes for that skill named. `path` defaults to
        `LAMP_CONTROL_SOCKET`, then `/run/lampos-control/control.sock`. No pairing and no certificate pin: the
        socket's owner check and the token are the trust. A missing, wrong or ended token is refused `no_grant`
        in the lamp's words; `lamp.run` is the run the lamp says this is."""
        token = token or os.environ.get("LAMP_CONTROL_TOKEN")
        if not token:
            raise BY_CODE["no_grant"]("no token for this run: pass one, or set LAMP_CONTROL_TOKEN")
        path = path or os.environ.get("LAMP_CONTROL_SOCKET") or LOCAL_SOCKET
        ws = await unix_connect(path, uri=f"ws://localhost/v{schema.VERSION}", max_size=1 << 20, ping_interval=KEEPALIVE_S)
        try:
            welcome = await _welcome(ws)
            # The usual hello with no key: client c_0 and a zero signature, and the token.
            hello = {"id": 0, "op": "hello", "client": "c_0", "sig": b64(bytes(64)), "token": token}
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

    @classmethod
    async def keep_connected(
        cls,
        setup: Callable[["Lamp"], Any],
        lamp: str | None = None,
        *,
        host: str | None = None,
        keyring: Keyring | None = None,
        pauses: tuple[float, ...] = RECONNECT_PAUSES,
    ) -> None:
        """Run a long-running program across the lamp's restarts (every update
        restarts it, and the connection closes). Connects, runs
        `await setup(lamp)` (subscribe, ask for leases, as after `connect`),
        and waits until the connection ends; then connects again and runs
        `setup` again on the new connection, after a pause that grows along
        `pauses` while the lamp can't be reached and starts over once it can.

        Never returns by itself: cancel it to stop. Raises at once what
        connecting again can't mend: no pairing (`NotPaired`), another lamp
        at the address (`WrongLamp`), a refusal of the hello (`unpaired`,
        revoked), and anything `setup` raises or a subscription's refusal
        (`no_grant`) that nobody awaited."""
        failures = 0
        while True:
            unreachable: BaseException | None = None
            try:
                connection = await cls.connect(lamp, host=host, keyring=keyring)
            except LampError as error:
                # `closed`: the lamp went while saying hello, as a restart does.
                if error.code != "closed":
                    raise
                unreachable = error
            except (OSError, asyncio.TimeoutError, WebSocketException, EOFError) as error:
                unreachable = error
            if unreachable is not None:
                wait = pauses[min(failures, len(pauses) - 1)]
                if debug.on():
                    print(f"lampos .. not reached ({type(unreachable).__name__}), again in {wait:g} s", file=sys.stderr, flush=True)
                failures += 1
                await asyncio.sleep(wait)
                continue
            failures = 0
            try:
                result = setup(connection)
                if inspect.isawaitable(result):
                    await result
                await connection.wait_closed()
            except LampError as error:
                # The lamp went in the middle of setup: connect again.
                if error.code != "closed":
                    raise
            finally:
                # Quiet when the lamp has gone already: its leases went with it.
                await connection.close()
            await asyncio.sleep(pauses[0])

    async def __aenter__(self) -> "Lamp":
        return self

    async def __aexit__(self, *_exc) -> None:
        await self.close()

    async def close(self) -> None:
        for lease in list(self._leases.values()):
            await lease.release()
        await self._ws.close()
        self._reader.cancel()

    async def wait_closed(self) -> None:
        """Until the lamp closes the connection, or raises the refusal of a
        subscription `on` asked for and nobody awaited (a missing grant,
        say)."""
        closed = asyncio.ensure_future(self._ws.wait_closed())
        try:
            # Checked again after every wake: an await elsewhere may have
            # taken the refusal that woke this, so the list says, not the wake.
            while not self._refusals:
                self._refused.clear()
                refused = asyncio.ensure_future(self._refused.wait())
                try:
                    done, _ = await asyncio.wait({closed, refused}, return_when=asyncio.FIRST_COMPLETED)
                finally:
                    refused.cancel()
                if closed in done and not self._refusals:
                    return
            raise self._refusals.pop(0)
        finally:
            closed.cancel()

    # Requests.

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

    async def _act(self, op: str, wait: bool, *, taken: Callable[[], None] | None = None, **fields: Any) -> dict:
        """An action: its reply when taken, or with `wait` its `done` event;
        for the actions no `done` follows yet (`ENDS_AT_REPLY`), the reply.
        `taken` runs once the lamp has taken it, before any wait for its
        `done`, and never for a refusal: what the lamp ends on taking it ends
        here then, even if the wait is cancelled (Reviewer-two's P2 on #5837).
        `request` takes the next id before it first yields, so this is it."""
        id_ = self._next_id
        # A lamp that says `motion_done` ends `gesture`, `move`, `play` (a move, by another
        # name) and an express's move with a `done` once the body says what became of
        # them; on one that doesn't, their wait ends at the answer, so none
        # is kept for them.
        at_reply = op in ENDS_AT_REPLY and not self.limits.get("motion_done")
        done = asyncio.get_running_loop().create_future() if wait and not at_reply else None
        if done is not None:
            self._done[id_] = done
        try:
            reply = await self.request(op, **{k: v for k, v in fields.items() if v is not None})
        except BaseException:
            if done is not None:
                self._done.pop(id_, None)
            raise
        if taken is not None:
            taken()
        # An express too slight to move (`"move": null`) sends the body
        # nothing, so no `done` follows: its wait ends at the answer.
        if done is not None and op == "express" and reply.get("move") is None:
            self._done.pop(id_, None)
            return reply
        return reply if done is None else await done

    # The reader.

    async def _read(self) -> None:
        try:
            await self._frames()
        except ConnectionClosed:
            # The lamp went away without a close (a restart, its Wi-Fi):
            # `wait_closed` returns, and the waiting requests fail below.
            pass
        # When the lamp said why it closed ("grants changed by the owner",
        # "this computer was revoked by the owner", "the lamp restarts"), one
        # line says it, so a developer is not left guessing.
        why = getattr(self._ws, "close_reason", None)
        if why:
            self.close_reason = why
            _log.warning("the lamp closed the connection: %s", why)

    async def _frames(self) -> None:
        try:
            async for text in self._ws:
                if isinstance(text, bytes):
                    # A fast camera frame or a microphone block: the
                    # header's length, the header, then the JPEG or the
                    # samples, given as `data` (bytes). Never logged.
                    self._event(binary_frame(text))
                    continue
                frame = json.loads(text)
                debug.frame("<-", frame)
                if "re" in frame and "ok" in frame:
                    future = self._waiting.pop(frame["re"], None) if frame["re"] is not None else None
                    if future and not future.done():
                        future.set_result(frame)
                elif "ev" in frame:
                    self._event(frame)
        finally:
            for future in [*self._waiting.values(), *self._done.values()]:
                if not future.done():
                    future.set_exception(LampError("the connection to the lamp closed", code="closed"))
            # The lamp ends a computer's leases when its last connection
            # closes and tells nobody: none of ours is held any more.
            for lease in self._leases.values():
                if lease.state in ("held", "suspended"):
                    lease.state, lease.lost_why = "lost", "the connection closed"

    def _event(self, event: dict) -> None:
        name = event["ev"]
        if name == "lease":
            lease = self._leases.get(event.get("lease", ""))
            if lease:
                lease._event(event)
        elif name == "done":
            future = self._done.pop(event.get("re"), None)
            if future and not future.done():
                future.set_result(event)
        for handler in self._handlers.get(name, []):
            # A handler that raises must neither end the connection (this runs in the reader) nor vanish:
            # it is said, with its traceback, on the `lampos` logger (stderr by default).
            try:
                result = handler(event)
            except Exception:
                _log.exception("your handler for %s raised", name)
                continue
            if inspect.isawaitable(result):
                task = asyncio.ensure_future(result)
                self._tasks.add(task)
                task.add_done_callback(self._tasks.discard)
                task.add_done_callback(lambda done, name=name: _said(done, name))

    # Events and state.

    def on(self, event: str, handler: Handler, *, phrases: list[str] | None = None) -> "Subscription":
        """Call `handler(event)` for each `event` the lamp says. A handler may
        be a coroutine. Subscribes at once, and returns that subscription:
        `await lamp.on(...)` raises the lamp's refusal (`NoGrantError` without
        the event's grant). Not awaited, a refusal is raised by
        `wait_closed` instead, never lost."""
        is_app_event = self.app is not None and event in schema.app_events()
        if event not in schema.events() and not is_app_event and event not in ("lease", "done", *CAMERA_EVENTS, *MICROPHONE_EVENTS, *SPEAKER_EVENTS):
            raise _no_event(event, on=True)
        _short_phrase(phrases)
        if self.app is not None and phrases and event == "phrase.heard":
            # On an app's socket the phrases are the app's whole list, replaced as one (`phrases.set`): a filter here
            # would never be sent to the lamp, and the handler would never fire.
            raise LampError("on an app's socket the phrases are the app's own list: use `await lamp.listen_for(phrases, handler)`", code="bad_request")
        # A handler given `phrases` hears only those; with none it hears every `phrase.heard`.
        self._handlers[event].append(_OnPhrases(handler, phrases) if phrases and event == "phrase.heard" else handler)
        if phrases:
            self._phrases = sorted(set(self._phrases) | set(phrases))
        # On an app's socket nothing is subscribed: `listen_for` turns `phrase.heard` on, and the app's own events come
        # unasked.
        if event not in schema.events() or (self.app is not None and event == "phrase.heard"):
            done = asyncio.get_running_loop().create_future()
            done.set_result({})
            return Subscription(done)
        task = asyncio.ensure_future(self.subscribe([event]))
        self._tasks.add(task)
        task.add_done_callback(self._tasks.discard)
        subscription = Subscription(task, self)
        task.add_done_callback(lambda task: self._subscribed(subscription, event, handler))
        return subscription

    def _subscribed(self, subscription: "Subscription", event: str, handler: Handler) -> None:
        task = subscription.task
        if task.cancelled():
            return
        error = task.exception()
        if error is None:
            return
        # A refused subscription takes its handler back off, so a later `on()`
        # for the event, once granted, doesn't call both.
        handlers = self._handlers.get(event, [])
        if handler in handlers:
            handlers.remove(handler)
        if not handlers:
            self._handlers.pop(event, None)
        # Only a refusal nobody awaited goes to `wait_closed`; a closed
        # connection is `wait_closed` returning, not a refusal.
        if subscription.awaited or getattr(error, "code", None) == "closed":
            return
        self._refusals.append(error)
        self._refused.set()

    def off(self, event: str, handler: Handler) -> None:
        """Stop calling `handler` for `event`. With no handler left for an
        event the lamp says, the client unsubscribes from it (in the
        background)."""
        handlers = self._handlers.get(event, [])
        if handler in handlers:
            handlers.remove(handler)
        if not handlers:
            self._handlers.pop(event, None)
            # On an app's socket `phrase.heard` and the app's own events were never subscribed: nothing to take back; a door
            # event `on()` did subscribe is unsubscribed as anywhere.
            if event in schema.events() and not (self.app is not None and event == "phrase.heard"):
                task = asyncio.ensure_future(self.request("unsubscribe", events=[event]))
                self._tasks.add(task)
                task.add_done_callback(self._tasks.discard)

    async def subscribe(self, events: list[str], phrases: list[str] | None = None) -> dict:
        _short_phrase(phrases)
        fields: dict[str, Any] = {"events": events}
        wanted = phrases or (self._phrases if "phrase.heard" in events else None)
        if wanted:
            fields["phrases"] = wanted
        return await self.request("subscribe", **fields)

    async def unsubscribe(self, events: list[str]) -> dict:
        for event in events:
            self._handlers.pop(event, None)
        return await self.request("unsubscribe", events=events)

    # An installed app's own calls (#7415; `connect_app`).

    async def listen_for(self, phrases: list[str], handler: Handler | None = None) -> dict:
        """The phrases this app listens for, replaced whole (an empty list clears them): at most 16 an app, each 8
        letters at least (the `hear` grant). `handler(event)`, when given, is called for each `phrase.heard`: the
        phrase matched, never what was said. The app's manifest triggers (`app.trigger`) are matched whether or not this
        is ever called. Only on an app's socket."""
        _short_phrase(phrases)
        answer = await self.request("phrases.set", phrases=list(phrases))
        # After the lamp took it, so a refusal (`no_grant`, `bad_request`) leaves no handler behind.
        if handler is not None:
            self._handlers["phrase.heard"].append(handler)
        return answer

    async def took(self, turn: str) -> dict:
        """Take the turn an `app.trigger` named (its `turn`): the voice keeps quiet. A `say`, gesture or light within
        3 s of the trigger counts as well; with neither, the voice answers itself."""
        return await self.request("app.took", turn=turn)

    async def answer(self, call: str, result: dict | None = None, *, error: str | None = None) -> bool:
        """Answer the model's call of one of the app's tools: an `app.call` event's `call` (`lamp.on("app.call", ...)`,
        with `name` and `args`), and exactly one of `result`, a JSON object of at most 2,048 bytes, or `error`, one line
        of the app's own words (at most 200 characters, never one of the lamp's: `timeout`, `too_long`, `busy`,
        `private`, `stopped`, `unknown tool`, `not running`). Answer within 4.5 s: after that the lamp sends
        `app.call.stopped` and takes no answer. True when the lamp took it, False when the call was not in flight (late,
        stopped, answered already). Only when `lamp.tools` is True; a lamp with app tools off refuses it `off`."""
        if (result is None) == (error is None):
            raise LampError("answer: exactly one of result (an object) or error (one line)", code="bad_request")
        if result is not None and not isinstance(result, dict):
            raise LampError("answer: result is a JSON object", code="bad_request")
        if error is not None and (not isinstance(error, str) or error == "" or any(unicodedata.category(c) == "Cc" for c in error)):
            raise LampError("answer: error is one line of text, no control characters", code="bad_request")
        fields: dict[str, Any] = {"call": call, "result": result} if result is not None else {"call": call, "error": error}
        return bool((await self.request("app.answer", **fields)).get("taken"))

    async def settings(self) -> dict:
        """The owner's values for every key of the manifest's settings (the default for one never set), by key. The
        schema is in the app's own manifest. A change comes as the event `app.settings` (`lamp.on("app.settings", ...)`),
        `changed` and every value now; lamp-control checked each against the schema first, so a bad value never arrives."""
        return (await self.request("app.settings.get")).get("settings", {})

    async def panel(self, title: str, lines: list[str] | None = None) -> int:
        """The app's panel in the owner's app: a title (40 characters at most) and up to 6 lines of 80, plain text,
        no control characters. One a minute: over it, the lamp's `rate` with `retry_ms`. Returns the panel's revision."""
        lines = list(lines or [])
        if not (1 <= len(title) <= PANEL_TITLE_MAX) or len(lines) > PANEL_LINES_MAX or any(len(line) > PANEL_LINE_MAX for line in lines):
            raise LampError(
                f"panel: a title of 1 to {PANEL_TITLE_MAX} characters and at most {PANEL_LINES_MAX} lines of {PANEL_LINE_MAX}",
                code="bad_request",
            )
        if any(unicodedata.category(c) == "Cc" for c in [*title, *"".join(lines)]):
            raise LampError("panel: text, no control characters", code="bad_request")
        if any(line == "" for line in lines):
            raise LampError("panel: a line is text, never empty (leave it out)", code="bad_request")
        return (await self.request("app.panel.set", title=title, lines=lines))["rev"]

    async def remember(self, text: str) -> bool:
        """Keep one fact for the lamp's known person, marked with this app as its source (the manifest's `remember`
        grant). The lamp tidies the words first (links, markup and double quotes left out) and refuses, never cuts,
        what is left over 280 characters (`BadRequestError`). True once memory kept it. Refused `off`, `no_grant`,
        `private`, `unavailable`, `rate` (three a minute an app; `retry_ms`) or `refused` (memory did not keep it)."""
        return bool((await self.request("apps.remember", text=text)).get("kept"))

    async def context(self, line: str, *, for_ms: int = CONTEXT_FOR_MS) -> None:
        """Tell the voice a live line beside what the person says, for `for_ms` (1 ms to 10 minutes), never kept:
        renew it while it holds ("set 2 of 3, 7 squats"). An empty line clears it (`clear_context`). The `remember`
        grant, as `remember`'s refusals, and `bad_request` for a line over 120 characters. Needs a lamp build with
        `apps.context`; an older one refuses it."""
        if line == "":
            return await self.clear_context()
        await self.request("apps.context", line=line, for_ms=for_ms)

    async def clear_context(self) -> None:
        """Take this app's context line back at once (it goes by itself after its `for_ms`)."""
        await self.request("apps.context", line="")

    async def get(self, *states: str) -> dict:
        """The states asked for (`presence`, `light`, `mood`, `lamp`, `body`),
        by name: the reply's `state`."""
        return (await self.request("get", state=list(states))).get("state", {})

    async def air(self) -> dict:
        """The air sensor's newest reading (the `air` grant): `pm1_0`,
        `pm2_5`, `pm4_0`, `pm10`, `co2_ppm`, `humidity`, `temperature`,
        `feel`, and `known`; only `{"known": False}` with no reading. Each
        change past a step comes as `lamp.on("air.changed", ...)`."""
        return (await self.get("air"))["air"]

    async def device(self) -> dict:
        """The lamp's own computer (the `device` grant): `cpu_load`,
        `memory_used`, `disk_free`, `uptime_s`, `temperature_c` by sensor,
        and `known`."""
        return (await self.get("device"))["device"]

    async def body_info(self) -> dict:
        """What the body may do, joint by joint, and where each joint is now:
        `get("body")`'s `body` (`yaw`, `pitch`, `roll`, `shoulder`, `elbow`,
        each with `deg` from its home, `min_deg`, `max_deg` and its counts;
        the speed, load and heat limits), or `known: False` when the body
        has said nothing in the last 15 s. The head's and base's bounds are
        a folded lamp's: a standing lamp's head may sit outside them, so
        don't clamp a target to them; the body holds every look to its
        own."""
        return (await self.get("body")).get("body", {})

    # Leases.

    def lease(self, *parts: str, for_ms: int = 30_000, why: str | None = None) -> Lease:
        """`async with lamp.lease("body"):` holds the body, renewed until the
        block ends or the lamp takes it back."""
        return Lease(self, list(parts), for_ms, why)

    # Actions.

    async def express(self, feeling: str, strength: float | None = None, *, wait: bool = False) -> dict:
        return await self._act("express", wait, feeling=feeling, strength=strength)

    async def gesture(self, name: str, *, wait: bool = False) -> dict:
        return await self._act("gesture", wait, name=name)

    async def look(
        self, at: str | None = None, *, yaw: float | None = None, pitch: float | None = None, wait: bool = False
    ) -> dict:
        """Turn the head (`at`, or `yaw`/`pitch` in degrees). Its answer when
        the door takes it; with `wait`, the body's `done` instead: `finished`
        with where the head got to, or `dropped` with why (`the body is not
        held` while a conversation suspends your lease). A look at `hand` has
        no `done` (`follow_hand`)."""
        if wait and at == "hand":
            raise BY_CODE["bad_request"]("a look at hand is followed until it ends, with no done: use follow_hand")
        target: Any = at if at is not None else {"yaw": yaw or 0.0, "pitch": pitch or 0.0}
        # Taken, another look ends a following (lamp-control's own rule), at
        # once, not after its `done`.
        return await self._act("look", wait, taken=self._another_look, at=target)

    def _another_look(self) -> None:
        if self._following is not None:
            self._following.end("cut_short", "another look")

    def follow_hand(self, *, for_ms: int = 10_000, why: str | None = None) -> Following:
        """`async with lamp.follow_hand() as following:` turns the head after
        the hand the lamp sees, under a body lease of its own, until the block
        ends, another look, or the lamp takes the body back. Or
        `following = await lamp.follow_hand().start()`, then
        `await following.stop()`. Listen with `lamp.on("hand", ...)` for
        where the hand is."""
        return Following(self, for_ms, why)

    async def move(
        self, frames: list[list[int]], step_ms: int, *, wait: bool = False, queue: bool = False
    ) -> dict:
        # `queue`: wait for this computer's own move playing and start on the step it ends, no ease back
        # between (the lamp's LAMP_BODY_MOVE_QUEUE; without it, or behind anything else, a move as before).
        if queue:
            return await self._act("move", wait, step_ms=step_ms, frames=frames, queue=True)
        return await self._act("move", wait, step_ms=step_ms, frames=frames)

    async def move_poses(self, poses: list[dict], *, hold_ms: int = 400, wait: bool = False) -> dict:
        """A move through `poses`, each the degrees of the joints it turns
        from the standing pose (`{"pitch": 10, "yaw": -8}`), eased there and
        back (`moves.poses_to_frames`). LampError `bad_request`, before sending, for poses
        a move can't make."""
        frames = poses_to_frames(poses, step_ms=POSES_STEP_MS, hold_ms=hold_ms)
        return await self.move(frames, POSES_STEP_MS, wait=wait)

    async def play(self, name: str, *, skill: str | None = None, wait: bool = False) -> dict:
        """Play a move recorded in a skill this computer pushed (its
        `moves/NAME.json`, kept when `push_skill` installed it), as a `move`
        of the same frames is played: the same body lease, caps and answer.
        `skill` says which when two of your skills have the name; the lamp
        refuses an ambiguous name, naming them."""
        return await self._act("play", wait, name=name, skill=skill)

    async def joints(self, lease: Lease, within_ms: int, *, wait: bool = False, **targets: float) -> dict:
        """Aim the joints named, in degrees, under `lease`. Its answer when the
        door takes it; with `wait`, the body's `done`, as `look`'s."""
        # lamp-control sends yaw and pitch as the holder's look, so taking it
        # ends a following too (parts.rs `joints`).
        return await self._act("joints", wait, taken=self._another_look, lease=lease.id, targets=targets, within_ms=within_ms)

    async def light(self, colour: str, level: int = 3, for_ms: int = 5_000, pattern: str | None = None) -> dict:
        """Light the ring in a named colour (`yellow`, `red`, `green`, `blue`,
        `cyan`, `purple`, `orange`, `pink`, `white`, `warm`) at `level` 1-5
        (3 by default) for `for_ms` (5 s by default, 30 s at most), steady or
        with a `pattern`. Under the person's own light and the conversation."""
        return await self._act("light", False, colour=colour, level=level, pattern=pattern, for_ms=for_ms)


    async def hold_light(self, colour: str, level: int, pattern: str | None = None, *, on_error: Callable | None = None) -> "LightHold":
        """Keeps a light on past the 30 s one ask lasts: asks it now and again
        at half of the lamp's hold limit (`limits["hold_max_ms"]`) until
        `stop()`. A later ask the lamp refuses ends the holding; the error goes
        to `on_error` (else a warning)."""
        hold_ms = int(self.limits.get("hold_max_ms", 30_000))
        await self.light(colour, level, hold_ms, pattern)
        return LightHold(self, colour, level, pattern, hold_ms, on_error)
    @property
    def language(self) -> str:
        """The owner's language, from hello: `en`, `vi`, `ja`, `zh` or `ko`, so a
        program's own lines can follow it. `en` from a lamp that says none (one
        from before this), and from a code this SDK does not know."""
        said = self.info.get("language")
        return said if said in ("en", "vi", "ja", "zh", "ko", "fr") else "en"

    @property
    def build(self) -> str | None:
        """The lamp's build, from hello: the text the owner's app shows
        (`143+ab12cd34ef56`), to quote in a bug report. None from a lamp that
        says none (one from before this, or one without its update state)."""
        said = self.info.get("build")
        return said if isinstance(said, str) and said else None

    @property
    def ring_pixels(self) -> int | None:
        """How many pixels the ring has, from hello's limits (none from a lamp
        before pixel lights)."""
        return (self.limits.get("ring") or {}).get("pixels")

    async def ring(
        self,
        pixels: list,
        *,
        for_ms: int = 5_000,
        brightness: int | None = None,
        fade_ms: int | None = None,
    ) -> dict:
        """Light the ring pixel by pixel for `for_ms` (5 s by default, 30 s at most): one colour
        per pixel, from pixel 0 around the ring, each `"#rrggbb"` or `(r, g, b)`
        from 0 to 255, exactly `ring_pixels` of them, at `brightness` 0-100
        (100 by default). Under the person's own light and the conversation,
        as `light` is. One colour alone fills the whole ring: `"#rrggbb"` or
        `(r, g, b)` as `light_rgb`, or one of `light`'s names (`"red"`) as `light` at level 3."""
        if isinstance(pixels, str) and not pixels.startswith("#"):
            # A named colour (`light`'s own names), as a newcomer's first guess.
            return await self.light(pixels, 3, for_ms)
        if isinstance(pixels, str) or (
            isinstance(pixels, (tuple, list)) and len(pixels) == 3 and all(isinstance(part, int) for part in pixels)
        ):
            return await self.light_rgb(pixels, for_ms=for_ms, brightness=brightness, fade_ms=fade_ms)
        if self.ring_pixels is not None and len(pixels) != self.ring_pixels:
            raise LampError(f"pixels: {self.ring_pixels} of them, one per pixel of the ring", code="bad_request")
        return await self._act(
            "light", False, pixels=[_hex(pixel) for pixel in pixels], brightness=brightness, fade_ms=fade_ms, for_ms=for_ms
        )

    async def light_rgb(
        self, rgb, *, for_ms: int, brightness: int | None = None, fade_ms: int | None = None
    ) -> dict:
        """Light the whole ring in one colour of your own, `"#rrggbb"` or
        `(r, g, b)`, for `for_ms`, at `brightness` 0-100."""
        return await self._act("light", False, rgb=_hex(rgb), brightness=brightness, fade_ms=fade_ms, for_ms=for_ms)

    async def light_off(self, *, for_ms: int = 30_000) -> dict:
        """Put the lamp's light out for `for_ms` (30 s at most), as a black
        ring: there is no level 0 for `light`, and a ring of black pixels is
        how a program turns the light off. The lamp's own light comes back
        when it lapses or at `stop()`; ask again before it lapses to keep it
        out. Needs a lamp with a pixel ring (`ring_pixels`)."""
        count = self.ring_pixels
        if count is None:
            raise LampError("light_off needs a lamp with a pixel ring: this one has none", code="bad_request")
        return await self.ring(["#000000"] * count, for_ms=for_ms)

    async def say(self, text: str, *, rephrase: bool = False, wait: bool = False) -> dict:
        """Say `text` in the lamp's voice, exactly as written, once the person
        isn't talking. `rephrase=True` lets the lamp's model say it in its own
        words instead, as before. `wait=True` returns its `done` once it has
        been said (`finished`), or `dropped`/`cut_short` with the voice's why."""
        return await self._act("say", wait, text=text, rephrase=True if rephrase else None)

    speak = say  # the grant is `speak`, the op is `say`: both names work

    # The camera (the `camera` grant): the eyes' own newest picture, never
    # while the lamp is private.

    async def camera_snapshot(self) -> bytes:
        """The camera's newest picture, a JPEG about 320 across."""
        reply = await self.request("camera.snapshot")
        return base64.b64decode(reply["jpeg"])

    async def camera_stream(self, on: bool = True, fps: int | None = None, size: str | None = None) -> dict:
        """Pictures as `camera.frame` events (`lamp.on("camera.frame", ...)`), at
        most `fps` a second (1 to 30), until `camera_stream(False)`, `stop`, or
        a `camera.ended` event. Where the eyes serve every frame (the answer's
        `fast: true`), each comes as the camera made it, `size` `640x480` (the
        default) or `1280x720`, with the JPEG as `data` (bytes); otherwise the
        eyes' newest frame, about 1 to 2 a second, with `jpeg` in base64. Each
        frame and the answer carry `fps_now`."""
        fields: dict[str, Any] = {"on": on}
        if fps is not None:
            fields["fps"] = fps
        if size is not None:
            fields["size"] = size
        return await self.request("camera.stream", **fields)

    async def pose(self, jpeg: bytes) -> dict:
        """One person's pose in `jpeg`, a JPEG of this computer's own (a
        camera frame it has), from the lamp's NPU: `{"pose", "width",
        "height", "model", "ms"}`. `pose` is `{"score", "keypoints"}`, the 17
        COCO keypoints in COCO order (`POSE_KEYPOINTS`), each `{"x", "y",
        "score"}` in the picture's own pixels, or None with no person. At most
        150 KiB of JPEG (`POSE_JPEG_MAX_BYTES`, so the request stays under the
        256 KiB frame): a 640x480 frame at high quality fits. Needs the
        camera grant and the lamp's own network; off unless the lamp's
        LAMP_NPU is on. `PreparingError` (with `retry_ms`) while the lamp
        fetches its model on first use; `UnavailableError` with no model or
        no NPU."""
        if not isinstance(jpeg, (bytes, bytearray, memoryview)):
            raise LampError("jpeg: the JPEG's bytes", code="bad_request")
        size = len(jpeg)
        if size == 0:
            raise LampError("jpeg: an empty picture, send one JPEG", code="bad_request")
        if size > POSE_JPEG_MAX_BYTES:
            raise LampError(
                f"jpeg: {size} bytes, over the {POSE_JPEG_MAX_BYTES} (150 KiB) a pose takes: "
                "send a smaller or more compressed frame (a 640x480 one at ordinary quality fits)",
                code="bad_request",
            )
        reply = await self.request("pose", jpeg=base64.b64encode(bytes(jpeg)).decode())
        return {k: reply.get(k) for k in ("pose", "width", "height", "model", "ms")}

    async def volume(self, *, to: int | None = None, step: str | None = None, mute: bool | None = None) -> dict:
        """The speaker's volume, the person's own: one of `to` (0-100), `step`
        ("up" or "down"), or `mute` (True or False). Returns the level it
        left, `{"level": ..., "muted": ...}`."""
        given = {k: v for k, v in {"to": to, "step": step, "mute": mute}.items() if v is not None}
        # Exactly one, as the lamp holds it (control.schema.json's `volume`).
        if len(given) != 1:
            raise LampError("volume: one of to, step or mute", code="bad_request")
        reply = await self._act("volume", False, **given)
        return {"level": reply["level"], "muted": reply["muted"]}

    # The microphone (the `microphone` grant): the ears' own sound, never
    # while the lamp is private, only on the lamp's own network.

    async def microphone_stream(self, on: bool = True) -> dict:
        """The room's sound as `microphone.audio` events
        (`lamp.on("microphone.audio", ...)`), one each 20 ms block: mono,
        16 kHz, signed 16-bit little-endian samples as `data` (bytes, 640 a
        block), with `sequence` and `lost` (blocks lost since the last one
        sent). Until `microphone_stream(False)`, `stop`, or a
        `microphone.ended` event: the lamp turned private, someone else came
        into view, the room went unseen, the ring didn't show its mark, or no sound came for 2 s
        (the lamp doesn't share its microphone, `LAMP_BUS_AUDIO`)."""
        return await self.request("microphone.stream", on=on)

    # The speaker (the `speaker` grant, never given by default): any sound
    # through the lamp's speaker, never while the lamp is private or muted,
    # only on the lamp's own network.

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

    async def sound(self, name: str) -> dict:
        """Play `hum`, the lamp's own, or one of this computer's clips by
        name (`upload_sound`), once the person isn't talking."""
        return await self._act("sound", False, name=name)

    async def upload_sound(self, name: str, wav: bytes | str | os.PathLike) -> dict:
        """Keep a clip on the lamp as `name`, over one of the same name, to
        play with `sound(name)`: a WAV of 16-bit mono PCM at 24 kHz, at most
        30 s, within the voice's loudness cap: no sample past -12 dBFS and no
        10 ms past -30 dBFS RMS (so a steady tone peaks near -27 dBFS at most).
        `wav` is its bytes or a path.
        Sent in parts, as the lamp takes them; the lamp checks it whole and
        refuses it with why. Returns the clip as kept: name, bytes, ms."""
        data = wav if isinstance(wav, bytes) else Path(wav).read_bytes()
        sha256 = hashlib.sha256(data).hexdigest()
        # 36 KiB a part: 48 Ki characters of base64, a part's most.
        step = 36 * 1024
        pieces = [data[at : at + step] for at in range(0, len(data), step)] or [b""]
        reply: dict = {}
        for part, piece in enumerate(pieces):
            reply = await self.request(
                "sound.upload",
                name=name,
                sha256=sha256,
                size=len(data),
                part=part,
                parts=len(pieces),
                data=base64.b64encode(piece).decode(),
            )
        return reply.get("sound", {})

    async def sounds(self) -> list[dict]:
        """This computer's clips on the lamp: each its name, bytes and ms."""
        return (await self.request("sound.list")).get("sounds", [])

    async def remove_sound(self, name: str) -> dict:
        """Delete one of this computer's clips from the lamp."""
        return await self.request("sound.remove", name=name)

    # Notes (the `notes` grant, docs/control.md "Notes"): this computer's own
    # small key/value memory on the lamp. It outlives the program and the
    # lamp's restart, belongs to this computer alone, and goes when the owner
    # lets it go.

    @property
    def notes(self) -> "Notes":
        """`lamp.notes.get/set/delete/list`: this computer's own notes."""
        return Notes(self)

    async def notes_set(self, key: str, value: Any) -> dict:
        """Keep `value` (any JSON, at most 16384 bytes serialized) under
        `key` (up to 64 of letters, digits and `. _ : -`): `{"key", "bytes"}`.
        A computer keeps 256 keys and 256 KiB at most (`limits["notes"]`)."""
        reply = await self.request("notes.set", key=key, value=value)
        return {"key": reply["key"], "bytes": reply["bytes"]}

    async def notes_get(self, key: str, default: Any = None) -> Any:
        """The value under `key`, or `default` when none is kept (a stored
        `None` is returned as `None`)."""
        reply = await self.request("notes.get", key=key)
        return reply["value"] if reply.get("found") else default

    async def notes_delete(self, key: str) -> bool:
        """Drop `key`; whether it was kept."""
        return bool((await self.request("notes.delete", key=key)).get("deleted"))

    async def notes_list(self, prefix: str = "") -> dict:
        """This computer's keys that start with `prefix`, sorted:
        `keys` (each `{"key", "bytes"}`), `count`, `total`, `bytes`,
        `keys_max` and `bytes_max`."""
        reply = await self.request("notes.list", prefix=prefix) if prefix else await self.request("notes.list")
        return {k: v for k, v in reply.items() if k not in ("re", "ok")}

    # A skill run's linked services (the control socket only, #6432).

    async def service_read(self, service: str, args: dict | None = None) -> Any:
        """One read of `service` (a lamp-services code, such as `gmail`)
        with `service_read`'s own `args`: lamp-services' `result`. Needs
        `<service>-read`."""
        return (await self.request("service.read", service=service, args=args or {})).get("result")

    async def service_write(self, service: str, args: dict | None = None) -> Any:
        """A write to `service`, only prepared: `result` holds its
        `read_back` and `held: True`, and the person's spoken yes sends it,
        never the run. Needs `<service>-write`."""
        return (await self.request("service.write", service=service, args=args or {})).get("result")

    # Turns and listening (docs/control.md): the person wins over each.

    async def start_turn(self, prompt: str | None = None, *, wait: bool = False) -> dict:
        """Open a conversation turn, as a tap on the head does: the person's
        next line is answered as spoken to the lamp. With `prompt`, the lamp
        says it first, as a `say`. The reply is `{"to": "voice"}`; with
        `wait`, its `done`: `finished` once the turn's answer has sounded,
        else `dropped` with the voice's why. Needs speak and hear."""
        return await self._act("turn.start", wait, prompt=prompt)

    async def end_turn(self) -> dict:
        """End the turn this computer started, never another's: the reply is
        `{"turn": "ended", "started": <the turn.start's id>}`. With no turn
        of this computer's, `BusyError`."""
        return await self._act("turn.end", False)

    async def set_listening(self, on: bool) -> dict:
        """`False` holds this computer's mute (`{"mute": "held"}`) until
        `set_listening(True)` (`{"mute": "lifted"}`, or `"nothing_held"`),
        this computer goes, or a hand on the head lifts it: then a `done`
        `cut_short`, "a hand on the head", names the request that held it
        (`lamp.on("done", ...)`). A `stop` doesn't lift it. Needs hear."""
        return await self._act("listen.set", False, on=on)

    # A task for the lamp's own agent (docs/control.md, "A task for the lamp's agent").

    async def agent_task(self, text: str) -> dict:
        """Start a task on the lamp's own agent (OpenClaw only), in `text`'s
        words (1 to 2000 characters). The reply is `{"task": <number>,
        "engine": "openclaw"}` once the task has started; its steps come as
        `task.progress` and its end as `task.done`, to this computer alone
        (`lamp.on("task.done", ...)`). Needs agent, which only the owner
        gives in the app. Refused `off` unless the lamp's
        LAMP_TASKS_COMPUTER_TASKS is on; at most one a minute and 20 a day.
        `task.done` carries `result`, the agent's last reply (untrusted),
        when one was seen. The real agent runs only on a lamp with
        LAMP_TASKS_COMPUTER_TASKS=on in lamp-tasks and OpenClaw as its agent;
        the virtual lamp (`lamp-sim --tasks`) runs a stand-in brain that only
        shows the event shape, and its answers say "stand-in brain on the
        virtual lamp: no real agent ran"."""
        reply = await self._act("agent.task", False, text=text)
        return {"task": reply.get("task"), "engine": reply.get("engine")}

    async def think_fast(self, text: str, system: str | None = None) -> str:
        """A short answer from the lamp's chat model (`think.fast`): `text` is
        what to ask (1 to 8192 bytes), `system` how to answer (at most 4096
        bytes); the reply is the answer's text. Needs agent, which only the
        owner gives in the app; refused `off` when the lamp has no think
        socket (LAMP_TASKS_THINK), `busy`, `refused` when the model won't
        answer, `unavailable` when it can't be reached; at most 6 a minute and
        200 a day. The model, key and endpoint are the lamp's."""
        reply = await self._act("think.fast", False, text=text, system=system)
        return reply["text"]

    # The ROS-style session (docs/ros-door.md, "Connecting").

    async def ros(self) -> dict:
        """Ask the lamp to switch THIS connection to its ROS-style session:
        the reply is `{"protocol": "foxglove.websocket.v1", "grants": [...],
        "caps": {...}}` (`topics` and `services`, counts, when the lamp says
        them). After it the connection carries Foxglove's WebSocket frames
        and no door op, so this `Lamp` is not used for door ops again (open
        a second connection for them). Needs `bus`, which only the owner
        gives in the app (an app's manifest asks it). Refused `no_grant`
        without it, `off` unless the lamp has LAMP_CONTROL_ROS=on, `rate`
        with a `retry_ms` when this pairing already holds as many ros
        connections as the door allows one computer (16)."""
        reply = await self._act("ros", False)
        return dict(reply["ros"]) if isinstance(reply.get("ros"), dict) else {}

    async def stop(self) -> dict:
        reply = await self._act("stop", False)
        if self._following is not None:
            # A stop ends what this client asked for; its lease goes too.
            following = self._following
            following.end("cut_short", "stop")
            await following._end()
        return reply

    # Skills of this computer's own, put on the lamp (the `skills` grant;
    # docs/control.md, "Skills pushed from a computer").

    async def push_skill(self, folder) -> dict:
        """Check the skill folder as `lamp skill check` does, pack it, and send
        it in parts; returns the lamp's `skill` (what it asks, whether it's
        on or held for the owner's yes). A check error, or a grant this
        pairing lacks, refuses it here, before any byte is sent."""
        from .push import asks_beyond, pack
        from .skillcheck import check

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

