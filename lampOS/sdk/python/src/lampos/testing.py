"""A fake lamp for tests: the v1 protocol on localhost, no lamp needed.

    async with FakeLamp(code="12345678") as fake:
        pairing = await Lamp.pair("12345678", fake.host, pin=fake.pin, port=fake.port, keyring=ring)
        async with await Lamp.connect(keyring=ring) as lamp:
            await lamp.gesture("nod")
        assert fake.asked("gesture") == [{"name": "nod"}]

It speaks docs/control.schema.json: a welcome with a fresh nonce, pairing
checked against its code, hello checked against the paired key, and every
request validated against the schema when `jsonschema` is installed. It does
what a test tells it (`emit`, `refuse_next`, `lose_lease`), and keeps every
request it took. It moves nothing, so it never stands in for a lamp check.
"""

from __future__ import annotations

import array
import asyncio
import base64
import contextlib
import datetime
import hashlib
import io
import ipaddress
import json
import math
import os
import random
import re
import shutil
import ssl
import sys
import tempfile
import threading
import time
import unicodedata
import wave
from collections import defaultdict
from typing import Any

from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey
from cryptography.hazmat.primitives.asymmetric.ec import SECP256R1, generate_private_key
from cryptography.x509.oid import NameOID
from websockets.asyncio.client import connect as ros_connect
from websockets.asyncio.server import ServerConnection, serve, unix_serve
from websockets.exceptions import ConnectionClosed

from . import schema
from .keys import HELLO, b64, pin_of, proof, unb64
from .moves import MOVE_FARTHEST, SKILL_FARTHEST, move_refusal, move_why
from .ros.testing import PRESENCE as _ROS_PRESENCE
from .ros.testing import SUBPROTOCOL as ROS_SUBPROTOCOL
from .ros.testing import FakeAgent, FakeBody, FakeBridge
from .ros.testing import _say as _ros_say
from .ros.testing import _think_fast as _ros_think_fast

# The fake's camera picture: the smallest whole JPEG (start and end markers).
FAKE_JPEG = bytes([0xFF, 0xD8, 0xFF, 0xD9])

# The fake's pose (`pose`): one person standing in a 640x480 picture, the 17
# COCO keypoints in COCO order, as lamp-npu answers whatever model it runs.
FAKE_POSE = {
    "score": 0.87,
    "keypoints": [
        {"x": x, "y": y, "score": 0.9}
        for x, y in (
            (320.0, 100.0), (330.0, 90.0), (310.0, 90.0), (340.0, 95.0), (300.0, 95.0),
            (360.0, 160.0), (280.0, 160.0), (380.0, 230.0), (260.0, 230.0), (390.0, 300.0), (250.0, 300.0),
            (345.0, 300.0), (295.0, 300.0), (350.0, 380.0), (290.0, 380.0), (352.0, 460.0), (288.0, 460.0),
        )
    ],
}

# The fake's microphone, as the ears share it on mic1/audio: a 20 ms block of
# 320 samples, mono, 16 kHz, S16LE.
AUDIO_RATE = 16_000
AUDIO_BLOCK = 320
AUDIO_EVERY_S = 0.02
# Why lamp-control refuses or ends a microphone stream with more than one
# person in view (microphone.rs `SOMEONE_ELSE`).
SOMEONE_ELSE = "someone else is here"

# The fake's speaker, as lamp-control's speaker.rs takes it: mono S16LE at 16
# kHz (the default) or 24 kHz, each binary frame at most 9,600 bytes of
# samples; the voice buffers 300 ms, and frames of 10 to 100 ms are asked of a
# program. Its words, as that file has them.
SPEAKER_RATES = (16_000, 24_000)
SPEAKER_FRAME_MAX = 9_600
SPEAKER_BUFFER_MS = 300
SPEAKER_PRIVATE = "the lamp is private"
SPEAKER_MUTED = "the lamp is muted"


def _door_client(text: str) -> str:
    """The id lamp-control gives an app's or a skill run's connection: ``c_`` and 16 hex of the SHA-256 of
    ``app:<name>`` or ``skill-run:<run>`` (app_socket.rs, runs.rs). Written here apart from the client's own, so the
    two check each other."""
    return "c_" + hashlib.sha256(text.encode()).hexdigest()[:16]


def tone_block(sequence: int, hz: float = 440.0, level: int = 1000) -> bytes:
    """Block `sequence` of a quiet tone, as signed 16-bit little-endian
    samples: 640 bytes, continuous from one block to the next."""
    start = sequence * AUDIO_BLOCK
    return b"".join(
        int(level * math.sin(2 * math.pi * hz * (start + n) / AUDIO_RATE)).to_bytes(2, "little", signed=True)
        for n in range(AUDIO_BLOCK)
    )

try:
    import jsonschema
except ImportError:  # validation is a test nicety, not a need
    jsonschema = None


def _certificate() -> tuple[bytes, bytes]:
    key = generate_private_key(SECP256R1())
    name = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, "fake-lamp")])
    now = datetime.datetime.now(datetime.timezone.utc)
    cert = (
        x509.CertificateBuilder()
        .subject_name(name)
        .issuer_name(name)
        .public_key(key.public_key())
        .serial_number(x509.random_serial_number())
        .not_valid_before(now - datetime.timedelta(minutes=1))
        .not_valid_after(now + datetime.timedelta(days=1))
        .add_extension(x509.SubjectAlternativeName([x509.IPAddress(ipaddress.ip_address("127.0.0.1"))]), critical=False)
        .sign(key, hashes.SHA256())
    )
    pem_key = key.private_bytes(
        serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8, serialization.NoEncryption()
    )
    return cert.public_bytes(serialization.Encoding.PEM), pem_key


# `look`'s targets lamp-control doesn't route, in parts.rs's words: `name`
# (the lamp has no sound direction). A lamp-control before the face look
# (stable 11091 and older) refuses `face` too: `face_look=False`.
LOOK_WAITS = {
    "name": "not in this release: look at who said the lamp's name (the lamp has no sound direction)",
}
LOOK_FACE_OLD = "not in this release: look at a face or a name"
# What the body says when it has no face to turn to.
NO_FACE_IN_VIEW = "no face in view"

# What lamp-control refuses today, in its own words (crates/control/src/
# parts.rs, `waits_for`): pass it as `refuses=` for a fake that answers as a
# lamp does now. `lamp fake` does.
# lamp-control's words for `joints` naming roll, shoulder or elbow (parts.rs).
JOINTS_WAIT = "not routed yet: waits for the body's goal stream for roll, shoulder and elbow; yaw and pitch go now"
# And for a `joints` leaving out yaw or pitch while the body hasn't said where it is.
JOINTS_UNKNOWN = "name both yaw and pitch while the body has not said where it is in the last 15 s (get body)"
LAMP_CONTROL_REFUSES = {
    "play": "not routed yet: waits for client packages",
}

# `look` and `joints` are not in it: the product lamp-body opens its lease
# socket (stable 10824 and later), so a lamp takes a look, and `joints` at yaw
# and pitch, refusing roll, shoulder and elbow with JOINTS_WAIT (above).


# `express`'s feelings and their moves, as lamp-control's feelings.rs.
FEELING_MOVES = {"glad": "glad-lift", "lively": "perk", "low": "low-droop"}


# `low` goes no smaller than three quarters (feelings.rs `least_step`).
FEELING_LEAST_STEP = {"glad": 1, "lively": 1, "low": 3}


def _feeling_move(request: dict) -> str | None:
    """The move lamp-control sends for this strength: the skill's own from
    0.5 up, below it a quarter step of it, by its own name; none under 0.0625.
    Halves round up, as Rust's and JS's do (jarvis's P3 on #4020)."""
    step = math.floor(min(max(request.get("strength", 0.5) / 0.5, 0.0), 1.0) * 4 + 0.5)
    if step == 0:
        return None
    step = max(step, FEELING_LEAST_STEP[request["feeling"]])
    name = FEELING_MOVES[request["feeling"]]
    return name if step == 4 else f"{name}-{step * 25}"


# A light's pattern, as lamp-control checks it before the ring (lamp_msgs'
# LightPattern::check, with the breath's low at 1): the least level each is
# seen at, and the words it refuses with.
PATTERN_LEAST_LEVEL = {
    "breathe": (2, "a breath's low is from 1 to under the light's level"),
    "candle": (3, "a candle flickers at level 3 and up"),
    "pulse": (2, "a pulse is seen at level 2 and up"),
}
# The ring plays one pulse a minute for one asker, and shows a second steady,
# without its pulse (lamp_msgs' PULSE_GAP_US): the door has answered by then.
PULSE_GAP_S = 60.0

# Hello's `limits`, as lamp-control says them with its rates off (session.rs
# `limits`): no rate but its two guards, refused actions and phrase changes.
LIMITS = {
    "rates": "off",
    "refused": [{"most": 20, "within_ms": 1_000}],
    "phrases": [{"most": 6, "within_ms": 60_000}],
    "hold_max_ms": 30_000,
    "lease_max_ms": 600_000,
    "say_max_bytes": 900,
    "sounds": {
        "rate_hz": 24_000,
        "clip_max_ms": 30_000,
        "clip_max_bytes": 1_444_140,
        "part_max_chars": 49_152,
        "parts_max": 64,
        "clips_max": 64,
        "store_max_bytes": 20_000_000,
    },
    "notes": {
        "key_max_bytes": 64,
        "value_max_bytes": 16_384,
        "keys_max": 256,
        "bytes_max": 262_144,
        "writes": [{"most": 30, "within_ms": 60_000}],
        "reads": [{"most": 120, "within_ms": 60_000}],
    },
    "ring": {"pixels": 32},
    "quiet_hours": "off",
}

def _clip(name: str, data: bytes) -> dict:
    """A clip as sound.upload and sound.list say it."""
    frames = _frames_of(data) or 0
    return {"name": name, "bytes": len(data), "ms": frames * 1_000 // 24_000}


def _frames_of(data: bytes) -> int | None:
    try:
        with wave.open(io.BytesIO(data)) as read:
            if read.getnchannels() != 1 or read.getsampwidth() != 2 or read.getframerate() != 24_000:
                return None
            return read.getnframes()
    except (wave.Error, EOFError):
        return None


def _clip_refusal(data: bytes) -> str | None:
    """Why lamp-control would refuse this clip, in sounds.rs `check_clip`'s
    words and order: its format, its length, a file shorter than its header
    says, then its loudness; None for one it keeps."""
    try:
        with wave.open(io.BytesIO(data)):
            pass
    except (wave.Error, EOFError):
        return "not a WAV file"
    frames = _frames_of(data)
    if frames is None:
        return "not 16-bit mono PCM at 24000 Hz"
    if not 1 <= frames <= 24_000 * 30:
        return "not 1 to 720000 frames (30 s at most)"
    with wave.open(io.BytesIO(data)) as read:
        pcm = read.readframes(frames)
    # Fewer bytes than the header's frames (an odd or an even count short):
    # hound's samples end early.
    if len(pcm) != 2 * frames:
        return "a WAV file cut short"
    return _clip_loudness_refusal(pcm)


# The voice's loudness cap on a clip, as lamp-control's sounds.rs `check_clip`
# holds it at upload: no sample past CLIP_PEAK_DBFS, and no 10 ms window
# (CLIP_WINDOW frames, the last one shorter) louder than CLIP_LOUDEST_DBFS RMS.
CLIP_PEAK_DBFS = -12.0
CLIP_LOUDEST_DBFS = -30.0
CLIP_WINDOW = 240


def _clip_loudness_refusal(pcm: bytes) -> str | None:
    samples = array.array("h", pcm)
    if sys.byteorder == "big":
        samples.byteswap()
    full = 32_767.0
    if max((abs(sample) for sample in samples), default=0) > full * 10 ** (CLIP_PEAK_DBFS / 20):
        return f"a peak past {CLIP_PEAK_DBFS:g} dBFS"
    loudest = max(
        (
            math.sqrt(sum(sample * sample for sample in samples[at : at + CLIP_WINDOW]) / len(samples[at : at + CLIP_WINDOW]))
            for at in range(0, len(samples), CLIP_WINDOW)
        ),
        default=0.0,
    )
    if loudest > full * 10 ** (CLIP_LOUDEST_DBFS / 20):
        return f"louder than {CLIP_LOUDEST_DBFS:g} dBFS RMS over 10 ms"
    return None


# How a synthetic hand moves (`hand_track`): across the picture and back
# (`wave`), round in a circle, left to right once, or held still.
HAND_PATHS = ("wave", "circle", "across", "still")
# How lamp-control turns `humans/hands/tracked` into `hand` events (Nine's
# watch.rs): told when first seen, moved or grown by `HAND_STEP`, or opened
# or closed, at most every `HAND_EVERY_US` with the newest held back until
# then; `seen: false` once, `HAND_GONE_US` after the last message. A message
# under `HAND_SURE`, or a share outside 0 to 1, is no hand. Its check runs
# every `HAND_CHECK_US`.
HAND_STEP = 0.05
HAND_EVERY_US = 250_000
HAND_GONE_US = 1_000_000
HAND_SURE = 0.5
HAND_CHECK_US = 250_000
HAND_FIELDS = ("x", "y", "size", "open", "confidence")


def hand_track(
    path: str = "wave", *, seconds: float = 3.0, hz: float = 15.0, open: bool = True, seed: int = 0, t0: int = 0
) -> list[dict]:
    """A synthetic hand track in `humans/hands/tracked`'s shape (Ten's): `x`
    and `y` the palm centre as shares of the picture from its left and top,
    `size` the palm box's width over the picture's, `open`, `confidence`, and
    `t` the lamp's monotonic clock in microseconds, from `t0`. A seeded jitter
    of a hundredth keeps it from being a perfect line, and the same seed gives
    the same track."""
    if path not in HAND_PATHS:
        raise ValueError(f"path: one of {', '.join(HAND_PATHS)}")
    jitter = random.Random(seed)
    frames = max(1, round(seconds * hz))
    track = []
    for n in range(frames):
        share = n / max(frames - 1, 1)
        angle = 2 * math.pi * share
        x, y = {
            "wave": (0.5 + 0.3 * math.sin(angle), 0.45),
            "circle": (0.5 + 0.25 * math.cos(angle), 0.5 + 0.25 * math.sin(angle)),
            "across": (0.15 + 0.7 * share, 0.5),
            "still": (0.5, 0.5),
        }[path]
        track.append(
            {
                "x": round(min(max(x + jitter.uniform(-0.01, 0.01), 0.0), 1.0), 4),
                "y": round(min(max(y + jitter.uniform(-0.01, 0.01), 0.0), 1.0), 4),
                "size": round(0.12 + jitter.uniform(-0.01, 0.01), 4),
                "open": open,
                "confidence": round(0.9 + jitter.uniform(-0.05, 0.05), 3),
                "t": t0 + round(n * 1_000_000 / hz),
            }
        )
    return track


def _two(value: float) -> float:
    # Rust's `round`: halves away from zero (the shares are never negative).
    return math.floor(value * 100 + 0.5) / 100


def hand_events(track: list[dict]) -> list[tuple[int, dict]]:
    """The `hand` events lamp-control says for a `humans/hands/tracked`
    track, as its watch.rs does, each with the topic time (µs) it is said
    at: `seen` with where the hand is, rounded to 2 places, never the
    tracker's clock; `seen: false` once it's gone. Each message is taken at
    its `t`, and the 250 ms check runs from the first."""
    events: list[tuple[int, dict]] = []
    newest: tuple[dict, int] | None = None
    told: dict | None = None
    told_us: int | None = None

    def news(now: int) -> None:
        nonlocal newest, told, told_us
        if newest is None:
            return
        hand, heard = newest
        if now - heard >= HAND_GONE_US:
            newest = None
            if told is None:
                return
            told, told_us = None, now
            events.append((now, {"seen": False}))
            return
        fresh = told is None or hand["open"] != told["open"] or any(
            abs(hand[k] - told[k]) >= HAND_STEP for k in ("x", "y", "size")
        )
        if not fresh or (told_us is not None and now - told_us < HAND_EVERY_US):
            return
        told, told_us = hand, now
        events.append((now, {"seen": True, **{k: hand[k] if k == "open" else _two(hand[k]) for k in HAND_FIELDS}}))

    check = track[0]["t"] + HAND_CHECK_US if track else 0
    for hand in track:
        while check < hand["t"]:
            news(check)
            check += HAND_CHECK_US
        if hand["confidence"] < HAND_SURE or not all(0 <= hand[k] <= 1 for k in ("x", "y", "size", "confidence")):
            continue
        newest = (hand, hand["t"])
        news(hand["t"])
    while newest is not None:
        news(check)
        check += HAND_CHECK_US
    return events


# lamp-control's `light` limits (protocol.rs, msgs' arbitration.rs): a ring
# light's fade, how long it is held, the ring's pixels, the colour levels.
LIGHT_FADE_MS = (1_000, 60_000)
LIGHT_FOR_MS = (1, 30_000)
LIGHT_LEVELS = (1, 5)
RING_PIXELS = 32


def _hex_rgb(text: Any) -> bool:
    return (
        isinstance(text, str)
        and len(text) == 7
        and text[0] == "#"
        and all(c in "0123456789abcdefABCDEF" for c in text[1:])
    )


# lamp_msgs::Light::TINTS: the ten colours' tints, to name the light nearest a computer's own pixels.
_TINTS = (
    ("yellow", (1.0, 0.80, 0.0)),
    ("red", (1.0, 0.0, 0.0)),
    ("green", (0.0, 1.0, 0.12)),
    ("blue", (0.0, 0.22, 1.0)),
    ("cyan", (0.0, 0.90, 1.0)),
    ("purple", (0.62, 0.0, 1.0)),
    ("orange", (1.0, 0.34, 0.0)),
    ("pink", (1.0, 0.22, 0.42)),
    ("white", (1.0, 0.88, 0.72)),
    ("warm", (1.0, 0.55, 0.0)),
)


def _rgb(text: str) -> tuple[int, int, int]:
    return int(text[1:3], 16), int(text[3:5], 16), int(text[5:7], 16)


def _drawn_pixels(given: list[str], brightness: int | None) -> list[tuple[int, int, int]]:
    """Each pixel at `brightness` (0 to 100, 100 when none), as lamp-control asks the
    ring for them (parts.rs `own_light`): the channel times the share, rounded."""
    share = (100 if brightness is None else min(brightness, 100)) / 100
    return [tuple(int(channel * share + 0.5) for channel in _rgb(pixel)) for pixel in given]


def _nearest_light(pixels: list[tuple[int, int, int]]) -> dict:
    """The named light nearest a computer's own pixels (parts.rs `nearest_light`):
    the tint of the mean of the lit ones, at the brightest channel's level."""
    brightest = max((max(pixel) for pixel in pixels), default=0)
    if brightest == 0:
        return {"on": False, "colour": "warm", "level": 1}
    lit = [pixel for pixel in pixels if any(pixel)]
    mean = [sum(pixel[at] for pixel in lit) / len(lit) for at in range(3)]
    top = max(max(mean), 1.0)
    tint = [channel / top for channel in mean]
    colour = min(_TINTS, key=lambda named: sum((named[1][at] - tint[at]) ** 2 for at in range(3)))[0]
    level = min(max(int(brightest / 255 * 5 + 0.5), 1), 5)
    return {"on": True, "colour": colour, "level": level}


def light_refusal(request: dict) -> str | None:
    """lamp-control's refusal of a computer's `light` (protocol.rs), in its
    words, as `bad_request`, in its order; None for one it takes. Only for a
    light it parses (whole numbers where it wants them): anything else is the
    schema's to refuse."""
    for field in ("level", "brightness", "fade_ms", "for_ms"):
        value = request.get(field)
        if value is not None and (isinstance(value, bool) or not isinstance(value, int)):
            return None
    colour, rgb, pixels = request.get("colour"), request.get("rgb"), request.get("pixels")
    if sum(given is not None for given in (colour, rgb, pixels)) != 1:
        return "one of colour, rgb or pixels"
    if colour is not None:
        if colour not in schema.colours():
            return f"colour: one of {', '.join(schema.colours())}"
        level = request.get("level")
        if level is None or not LIGHT_LEVELS[0] <= level <= LIGHT_LEVELS[1]:
            return f"level: from {LIGHT_LEVELS[0]} to {LIGHT_LEVELS[1]}, with colour"
        if request.get("brightness") is not None:
            return "brightness goes with rgb or pixels; colour has level"
    else:
        if request.get("level") is not None or request.get("pattern") is not None:
            return "level and pattern go with colour"
        brightness = request.get("brightness")
        if brightness is not None and not 0 <= brightness <= 100:
            return "brightness: from 0 to 100"
    if rgb is not None and not _hex_rgb(rgb):
        return "rgb: #rrggbb"
    if pixels is not None:
        if not isinstance(pixels, list) or len(pixels) != RING_PIXELS:
            return f"pixels: {RING_PIXELS} of them, one per pixel of the ring"
        if not all(_hex_rgb(pixel) for pixel in pixels):
            return "pixels: each #rrggbb"
    fade = request.get("fade_ms")
    if fade is not None and not LIGHT_FADE_MS[0] <= fade <= LIGHT_FADE_MS[1]:
        return f"fade_ms: from {LIGHT_FADE_MS[0]} to {LIGHT_FADE_MS[1]}"
    for_ms = request.get("for_ms")
    if for_ms is not None and not LIGHT_FOR_MS[0] <= for_ms <= LIGHT_FOR_MS[1]:
        return f"for_ms: from {LIGHT_FOR_MS[0]} to {LIGHT_FOR_MS[1]}"
    return None


def _whole(value: Any) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


def _frames(frames: Any) -> bool:
    """Whether a move's frames are what lamp-control parses (`Vec<[i32; 5]>`),
    so its check can read them."""
    return isinstance(frames, list) and all(
        isinstance(frame, list) and len(frame) == 5 and all(_whole(count) for count in frame) for frame in frames
    )


def _now() -> str:
    # As lamp-control stamps it (server.rs `rfc3339_utc`): UTC, to the second, ending `Z`.
    return datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


# A made-up air reading and computer, as lamp-control's `get` answers them
# (watch.rs `air_reading` and `device_reading`): the fake lamp's own.
AIR = {"pm1_0": 2.1, "pm2_5": 5.3, "pm4_0": 6.8, "pm10": 7.9, "co2_ppm": 620, "humidity": 45.0, "temperature": 27.4,
       "feel": "fresh", "known": True}
DEVICE = {"cpu_load": 0.25, "memory_used": 0.4, "disk_free": 0.6, "uptime_s": 3600,
          "temperature_c": {"cpu_thermal": 55.0}, "known": True}

def _not_granted(missing: list[str]) -> str:
    """What the lamp says for a missing grant (lamp-control's `not_granted`): for `camera` and `microphone` it
    says the way out."""
    said = f"not granted: {', '.join(missing)}"
    if any(g in ("camera", "microphone") for g in missing):
        return f"{said} (only the owner can add it: with a new pairing code that names it, or by changing the grants of this computer)"
    return said


def _pushed_moves(tar, skill: str) -> tuple[dict, list[tuple[str, str]]]:
    """The `moves/NAME.json` of a pushed package, as lamp-control keeps them
    (`pushed_moves::found_in`): each held to a move's check, the ones that
    fail left out with why, at most 64 by name."""
    import re

    kept: dict[str, dict] = {}
    left: list[tuple[str, str]] = []
    prefix = f"{skill}/moves/"
    files = sorted(
        (m for m in tar.getmembers() if m.isfile() and m.name.startswith(prefix) and m.name.endswith(".json")
         and "/" not in m.name[len(prefix):-5]),
        key=lambda m: m.name,
    )
    for member in files:
        stem = member.name[len(prefix):-5]
        if len(kept) >= 64:
            left.append((stem, "more than 64 moves: the first 64 by name are kept"))
        elif member.size > 256 * 1024:
            left.append((stem, "more than 262144 bytes"))
        elif not re.fullmatch(r"[a-z][a-z0-9_-]{0,31}", stem):
            left.append((stem, "a name of a letter then letters, digits, _ and -, at most 32"))
        else:
            try:
                body = json.loads(tar.extractfile(member).read())
                if not isinstance(body, dict) or set(body) != {"name", "step_ms", "frames"}:
                    raise ValueError("a move is exactly name, step_ms and frames")
            except ValueError as error:
                left.append((stem, f"not a move: {error}"))
                continue
            if body["name"] != stem:
                left.append((stem, f"the file is moves/{stem}.json but the move's name is {body['name']!r}"))
            elif (why := move_why(body["step_ms"], body["frames"])) is not None:
                left.append((stem, why))
            else:
                kept[stem] = {"step_ms": body["step_ms"], "frames": body["frames"]}
    return kept, sorted(left)


#: The ros-allow door's own topic names (crates/control/ros-allow.toml, T1): this fake declares
#: exactly these, no more (the kit's `voice/heard` and `tasks/status`, and `FakeBody`'s own
#: `expression/sleep_claim`, are never on the allow-list and are left out or removed below).
ROS_ALLOWED_TOPICS = (
    "room/presence", "room/stood_up", "light/state", "light/drawn", "body/joint_states",
    "body/limits", "body/gesture", "air/state", "ears/sudden", "expression/state", "lamp/state",
    "think/slow/events", "camera/jpeg",
)

#: Each topic/service/command's own grant, past "bus" (crates/control/ros-allow.toml's `grant`
#: field, "" meaning free of any grant besides `bus`): a connection without it never sees the
#: name in its advertise, and a direct subscribe/call naming it anyway is refused as unknown, as
#: if it were not there at all (docs/ros-door.md, "Grants": "not listed, not subscribable, not
#: callable"). The single source of truth for this fake; `tests/ros/test_allow.py` checks it
#: against the toml.
ROS_TOPIC_GRANTS = {
    "room/presence": "look", "room/stood_up": "look",
    "light/state": "", "light/drawn": "",
    "body/joint_states": "body", "body/limits": "body", "body/gesture": "body",
    "air/state": "air", "ears/sudden": "sound",
    "expression/state": "", "lamp/state": "",
    "think/slow/events": "agent", "camera/jpeg": "camera",
}
ROS_SERVICE_GRANTS = {
    "voice/say": "speak", "body/mood": "body", "body/gaze": "body",
    "think/slow": "agent", "think/fast": "agent", "light/request": "light",
}
ROS_COMMAND_GRANTS = {"light/request": "light"}

#: docs/ros-door.md "One command topic": not a bus topic (never forwarded to the bridge, never
#: listed by `lamp ls`), and a publish on it is turned into the door's own op instead
#: (`FakeLamp._ros_light_claim`), never just recorded, as eighth's own stopgap (d8735944b2, now
#: removed here) once let it through to the bus unchanged.
ROS_COMMAND_TOPICS = ("light/request",)


#: The most payload a client may publish in one message on demo/ or app/<id>/ (docs/ros-door.md).
ROS_PUBLISH_MOST = 16384


def _ros_listed(table: dict[str, str], name: Any, grants: list[str], client: str | None = None) -> bool:
    """Whether this connection is told of `name`: it is in the allow-list's table, and its grant is held or it
    needs none. A name the table does not have does not exist for the layer, whatever a bridge carries, except,
    for a topic (`client` given), `demo/` (every `ros` connection) and `app/<client>/` (that pairing's only).
    Those are listed while a connection advertises them or a latest value is kept (`FakeLamp._ros_advertised`,
    `_ros_unadvertised`)."""
    if client is not None and isinstance(name, str) and name.startswith((f"app/{client}/", "demo/")):
        return True
    return name in table and table[name] in ("", *grants)


def _ros_presence_toggle(bridge: Any, every: float = 5.0) -> None:
    """room/presence that really changes (eighth's T8 wishlist, not just repeated): someone
    arrives and leaves every `every` seconds, `nobody_s` counting up while away, so a tutorial
    that waits for a transition (not only a fresh kept value) sees one."""

    def loop() -> None:
        someone = True
        nobody_s = 0
        while not bridge._closed.wait(every):
            someone = not someone
            nobody_s = 0 if someone else nobody_s + int(every)
            bridge.emit("room/presence", {"someone": someone, "nobody_s": nobody_s, "by": "face"}, keep=True)

    threading.Thread(target=loop, name="simulated room presence", daemon=True).start()


def _ros_repeat(bridge: Any, topic: str, every: float = 1.0) -> None:
    """`topic`'s kept value said again every `every` s (as the kit's own `presence_said` does for
    room/presence): a tutorial that reads a topic as a stream (body/joint_states) sees one, even
    where nothing on the fake's own body is moving to produce fresh values."""

    def loop() -> None:
        while not bridge._closed.wait(every):
            with bridge.lock:
                kept = bridge.kept.get(topic)
            if kept is not None:
                bridge.emit(topic, kept)

    threading.Thread(target=loop, name=f"simulated {topic}", daemon=True).start()


def _ros_fake_bridge(fake: Any = None) -> Any:
    """The one bridge every "ros" connection of a `FakeLamp(ros=True)` is proxied to (T9, T16):
    `crates/control/ros-allow.toml`'s own topics (never the kit's `lamp_bridge()`'s `voice/heard`
    or `tasks/status`, which it is not on), and its services, the kit's own (`FakeBody`'s
    `body/mood`, `FakeAgent`'s `think/slow`, `_say` for `voice/say`, `_think_fast`) plus `body/gaze`
    (mapped to the door's `look`, docs/ros-door.md never had it) and `light/request`: BOTH a
    service (colour/level/for_ms/pattern, answers `{"sent": true}`, listed under `ls`'s services)
    and the one command topic (`ROS_COMMAND_TOPICS`, a publish is the claim, handled in
    `FakeLamp._ros_light_claim`), as eighth's doc-vs-code found the real allow-list has both. A
    bare bridge (`fake=None`, every test here but `FakeLamp` itself) never refuses the service for
    private/asleep — there is no lamp state to ask."""
    bridge = FakeBridge(fast=True)
    bridge.add_topic("room/presence", "lamp_msgs/RoomPresence", kind="latest", kept=dict(_ROS_PRESENCE))
    bridge.add_topic("room/stood_up", "lamp_msgs/StoodUp", kind="event")
    bridge.add_topic("light/state", "lamp_msgs/Light", kind="latest", kept={"on": True, "colour": "orange", "level": 2})
    bridge.add_topic("light/drawn", "lamp_msgs/Light", kind="latest", kept={"on": True, "colour": "orange", "level": 2})
    bridge.add_topic("body/joint_states", "lamp_msgs/JointState", kind="latest")
    bridge.add_topic("air/state", "lamp_msgs/AirState", kind="latest", kept={"co2_ppm": 612})
    bridge.add_topic("ears/sudden", "lamp_msgs/SuddenSound", kind="event")
    bridge.add_topic("lamp/state", "json", kind="latest", kept={"talking": False, "paused": False, "private": False, "asleep": False})
    bridge.add_topic("camera/jpeg", "foxglove.CompressedImage", kind="event")
    FakeBody(bridge, fast=True)  # body/gesture, body/limits, seeds body/joint_states' kept value, body/mood
    bridge.remove_topic("expression/sleep_claim")  # FakeBody's own; not on the allow-list (T1)
    FakeAgent(bridge, fast=True)  # think/slow/events, think/slow
    bridge.add_service("voice/say", lambda request: _ros_say(bridge, request))
    bridge.add_service("think/fast", _ros_think_fast)
    # Streaming (eighth's T8 wishlist): FakeBody(fast=True) never starts its own joints thread, so
    # body/joint_states would otherwise sit at its one seeded value forever; room/presence's kept
    # value alone never changes either. Both are read back over and over by a kit tutorial.
    _ros_repeat(bridge, "body/joint_states", every=0.08)
    _ros_presence_toggle(bridge)
    # The spec's own once-a-second repeat of the 3 polled state topics (eighth's T14 find: the
    # fake never repeated room/presence at all before this), on top of the toggle's own changes.
    _ros_repeat(bridge, "room/presence", every=1.0)
    _ros_repeat(bridge, "light/state", every=1.0)
    _ros_repeat(bridge, "air/state", every=1.0)

    def gaze(request: Any) -> dict[str, Any]:
        # eighth's doc-vs-code (15:11): the door's body/gaze takes a face-object or yaw/pitch in
        # degrees, never {"at": "face"} (the regular door's own "look" op's own shape, a
        # different layer).
        if not isinstance(request, dict):
            return {"ok": False, "why": "a face object or yaw and pitch of your own"}
        if isinstance(request.get("face"), dict):
            return {"ok": True, "at": {"yaw": 0.0, "pitch": 0.0}}
        if isinstance(request.get("hand"), dict):
            return {"ok": True, "follow": True}
        if isinstance(request.get("yaw"), (int, float)) and isinstance(request.get("pitch"), (int, float)):
            return {"ok": True}
        return {"ok": False, "why": "a face object or yaw and pitch of your own"}

    bridge.add_service("body/gaze", gaze)

    def light_request(request: Any) -> dict[str, Any]:
        # The service side of light/request, read as the door's own parser reads it
        # (crates/control/src/ros/services.rs, `light_op`): `light` {on, colour, level} with an
        # optional `pattern`, or `pixels`/`rgb`; `for_ms` 10 s unless given, 30 s at most. A request
        # the door cannot read fails the call with the door's words (serviceCallFailure); the flat
        # {"colour", "level"} is one of those, as on the lamp (the Reviewer's HOLD on #9546). A lamp
        # that cannot show it now answers {"sent": false, "why"}, as the claim's publish does
        # (`FakeLamp._ros_light_claim`); else {"sent": true}, never {"ok": ...}.
        if not isinstance(request, dict):
            raise ValueError("a light request is a JSON object")
        if "pixels" in request:
            pixels = request["pixels"]
            if not (isinstance(pixels, list) and all(
                isinstance(each, list) and len(each) == 3
                and all(isinstance(part, int) and 0 <= part <= 255 for part in each) for each in pixels
            )):
                raise ValueError("pixels are lists of [r, g, b] of 0 to 255")
            shown = None  # the ring's own drawing of pixels or rgb is not modelled on light/drawn
        elif "rgb" in request:
            shown = None
        else:
            light = request.get("light")
            if not isinstance(light, dict):
                raise ValueError("light is {on, colour, level}")
            if light.get("on") is False:
                raise ValueError("a light is asked for with a colour and a level, and lapses by itself")
            colour = light.get("colour")
            if not isinstance(colour, str):
                raise ValueError("light.colour is one of the ten colours")
            pattern = request.get("pattern")
            if isinstance(pattern, dict):
                pattern = pattern.get("kind")
            shown = {"on": True, "colour": colour, "level": light.get("level", 3)}
            if isinstance(pattern, str):
                shown["pattern"] = pattern
        if fake is not None:
            if fake.state["lamp"]["private"]:
                return {"sent": False, "why": "the lamp is private"}
            if fake.state["lamp"]["asleep"]:
                return {"sent": False, "why": "the lamp is asleep"}
        if shown is not None:
            least, why = PATTERN_LEAST_LEVEL.get(shown.get("pattern"), (1, ""))
            level = shown["level"]
            if not isinstance(level, (int, float)) or level < least:
                return {"sent": False, "why": why or "level: too low for this pattern"}
            bridge.emit("light/drawn", shown, keep=True)
        return {"sent": True}

    bridge.add_service("light/request", light_request)
    return bridge


class FakeLamp:
    """A lamp that speaks the protocol on 127.0.0.1 and records what it's asked."""

    LEASE_OPS = {"look", "move", "play", "joints"}

    def __init__(
        self,
        *,
        code: str = "12345678",
        grants: tuple[str, ...] | str = ("body", "light", "speak"),
        lamp_id: str = "lamp-fake",
        name: str = "Fake lamp",
        language: str | None = "en",
        build: str | None = None,
        auto_done: bool = True,
        refuses: dict[str, str] | None = None,
        follows_hand: bool = True,
        motion_done: bool = True,
        face_look: bool = True,
        face: dict[str, float] | None = None,
        app_reach: bool = False,
        local: bool = False,
        app: bool = False,
        app_name: str = "fake-app",
        app_grants: tuple[str, ...] | list[str] = ("speak", "hear", "light"),
        app_version: str = "1.0.0",
        app_settings: dict[str, Any] | None = None,
        app_tools: bool = False,
        panel_rate_s: float = 60.0,
        store_apps: bool = True,
        apps_helper: bool = True,
        ros: bool = False,
        ros_namespace: bool = True,
        says_client: bool | str = True,
    ):
        # `app`: also serve an installed app's socket (a unix socket, `app_path`, what LAMP_APP_SOCKET names on the lamp)
        # for `Lamp.connect_app`: no token and no key, the kernel's word on who connects is the trust, so a connection
        # IS the app `app_name` with `app_grants` (the installed manifest's, which lamp-control reads, never the app).
        # The messages are nine's (#7415, piece 3): phrases.set, app.took, app.settings.get, app.panel.set, and the
        # events phrase.heard, app.trigger and app.settings.
        self.app = app
        self.app_name = app_name
        self.app_version = app_version
        self.app_grants = list(app_grants)
        # `app_tools`: LAMP_APP_TOOLS on (#8406): hello says `tools: true`, `call_tool` sends the model's call as
        # `app.call`, and `app.answer` is taken (refused `off` without it). The calls in flight, and each call's end as
        # the voice would be told it (`{"result": ...}`, or `{"error": ...}` with the app's words or the lamp's).
        self.app_tools = app_tools
        # `says_client`: hello's ok says the connection's own client id, as lamp-control does since 4 Dec (a pairing's,
        # an app's, a run's); False is a lamp before it, which says none; a string is said instead (a test's own id,
        # to show a client takes the lamp's word over its own rule).
        self.says_client = says_client
        self.app_calls: dict[str, dict[str, Any]] = {}
        self.app_answers: dict[str, dict[str, Any]] = {}
        self._call_n = 0
        # The owner's values for the manifest's settings (`set_app_setting` changes one and tells the app), the
        # phrases each connection listens for (`phrases.set`), the turns an app took (`app.took`), and the panel.
        self.app_settings: dict[str, Any] = dict(app_settings or {})
        self.app_phrases: dict[int, list[str]] = {}
        self.app_took_turns: list[str] = []
        self.panel_rate_s = panel_rate_s
        self.app_panel: dict[str, Any] | None = None
        self._panel_rev = 0
        self._panel_at: float | None = None
        # What the app told Lamp's memory: the facts kept (`apps.remember`, three a minute an app, as
        # app_remember.rs; a refused ask is not counted) and the live context line (`apps.context`, `{line, for_ms}`
        # or None once cleared). `refuse_next("apps.remember", code)` makes the next one refused with any code.
        self.app_facts: list[str] = []
        self.app_context: dict[str, Any] | None = None
        self._remembered_at: list[float] = []
        self._context_at: float | None = None
        self.app_path: str | None = None
        self._app_server = None
        self._app_dir: tempfile.TemporaryDirectory | None = None
        self._app_ws: set[int] = set()
        # `local`: also serve lamp-control's control socket (a unix socket, `local_path`) for a skill's run,
        # where a one-run token from `mint_token` is what lets a connection in (`Lamp.local`).
        self.local = local
        self.local_path: str | None = None
        self._local_server = None
        self._local_dir: tempfile.TemporaryDirectory | None = None
        self._local_ws: set[int] = set()
        self.tokens: dict[str, dict[str, Any]] = {}
        self.code = code
        # True says `motion_done` in hello's limits and ends a gesture or a
        # move with a `done`, as lamp-control reading the body's word does
        # (#4209); False answers them as a lamp-control from before it:
        # taken, and no `done` follows.
        self.motion_done = motion_done
        # False holds a move to the caps every shipped lamp has (the yaw of
        # --reach 250 at most); True is a lamp started with LAMP_BODY_APP_REACH,
        # which takes a move to 90% of its hardware (the ceiling here).
        self.app_reach = app_reach
        # Ops refused `refused` with this why, as a lamp that doesn't route
        # them yet does (LAMP_CONTROL_REFUSES); none by default.
        self.refuses = dict(refuses or {})
        # False answers a look at `hand` as a lamp-control from before #4183
        # does: taken, with no `follow`, and nothing follows it.
        self.follows_hand = follows_hand
        # False answers a look at `face` as a lamp-control before it does
        # (refused, LOOK_FACE_OLD). `face` is where a face is from the head,
        # `{"yaw": .., "pitch": ..}` in degrees: a look at it is one turn
        # there; none, and the look is dropped, "no face in view".
        self.face_look = face_look
        self.face = face
        # gesture, move (with motion_done) and play end with `done` at once;
        # False leaves it to the test (`done`).
        self.auto_done = auto_done
        self._asker: dict[int, ServerConnection] = {}
        # "all": every grant the protocol names, as `lamp fake` pairs with. The
        # default stays narrow, as a real pairing the owner chose is.
        if isinstance(grants, str) and grants != "all":
            # A bare string would be split into letters: grants="hear" is a slip.
            raise ValueError(f'grants is "all" or a list of grant names, not {grants!r}')
        self.grants = list(schema.grants()) if grants == "all" else list(grants)
        self.lamp = {"id": lamp_id, "name": name, "v": schema.VERSION}
        # The owner's language the lamp says in welcome and hello; None leaves
        # it out, as a lamp from before it does.
        if language is not None:
            self.lamp["language"] = language
        # The lamp's build (`143+ab12cd34ef56`) in hello's answer only, never
        # the welcome (any connection gets that first); None leaves it out, as
        # a lamp that has none to say does.
        self.build = build
        self.host = "127.0.0.1"
        self.port = 0
        # The certificate's pin (full SHA-256), as the owner's app shows it,
        # and mDNS's 16-hex hint of it.
        self.pin = ""
        self.fp = ""
        self.clients: dict[str, dict] = {}
        self.requests: list[dict] = []
        # Every frame that arrived, taken or refused.
        self.received: list[dict] = []
        self.leases: dict[str, dict] = {}
        # Each computer's clips, by name (`sound.upload`), and its upload in
        # flight: as lamp-control's sounds.rs, without its loudness check.
        self.clips: dict[str, dict[str, bytes]] = defaultdict(dict)
        self._uploads: dict[str, dict] = {}
        # Each computer's notes (`notes.set`), as lamp-control's notes.rs keeps
        # them: its keys and values, held to the same caps, and gone with a
        # `revoke`.
        self.notes: dict[str, dict[str, Any]] = {}
        # The newest light a computer asked for, and until when (the fake's
        # `clock`): what the ring shows while it lasts (`light_state`).
        self.shown: tuple[dict, float, list[str] | None] | None = None
        # Each pulse the ring would play, and each it would drop as a second
        # within a minute from the same computer: (client, the light request).
        self.pulses_played: list[tuple[str, dict]] = []
        self.pulses_dropped: list[tuple[str, dict]] = []
        self._pulsed: dict[str, float] = {}
        self.clock = time.monotonic
        # The picture `camera.snapshot` and a stream's frames carry: the
        # smallest whole JPEG unless a test sets a real one (`fake.picture = jpeg`).
        self.picture: bytes = FAKE_JPEG
        # What `pose` answers for any JPEG: the person (None for nobody), the
        # picture's size and the model, unless a test sets its own.
        self.pose: dict | None = FAKE_POSE
        self.pose_size: tuple[int, int] = (640, 480)
        self.pose_model = "fake-movenet"
        # Pushed skills by name, and the one push in flight on the lamp.
        self.pushed: dict[str, dict] = {}
        self._pushing: dict | None = None
        # Pushed apps by name (`app.push`, docs/apps.md), and the one app push in flight. `store_apps` False is a lamp
        # without LAMP_STORE_APPS, `apps_helper` False one without the apps helper: every app op is refused, in the
        # lamp's words. `store_app_names` are the Store apps installed here, whose names a push may not take.
        self.store_apps = store_apps
        self.apps_helper = apps_helper
        self.pushed_apps: dict[str, dict] = {}
        self._app_pushing: dict | None = None
        self.store_app_names: set[str] = set()
        self.subscribed: dict[str, set[str]] = defaultdict(set)
        self.state: dict[str, Any] = {
            "presence": {"count": 0, "near": 0.0, "facing": False},
            # null until the lamp has heard them, as lamp-control's Watch answers.
            "light": None,
            "mood": None,
            "lamp": {"talking": False, "paused": False, "private": False, "asleep": False, "muted_after_fault": False},
            # Made-up readings, as lamp-control answers them; `set_air` changes
            # the air and tells `air.changed`, `{"known": False}` for none.
            "air": dict(AIR),
            "device": dict(DEVICE),
            "volume": {"level": 50, "muted": False},
            # A lamp that may stand, as lamp-control's `get` `body` answers it.
            "body": {"known": True, "joints": {"yaw": {"counts": 2015.0, "deg": 0.0, "min_deg": -3.5, "max_deg": 3.5, "min_counts": 1975.0, "max_counts": 2055.0, "home_counts": 2015.0, "folded_counts": None, "stand_counts": None}, "shoulder": {"counts": 2050.0, "deg": 0.0, "min_deg": -7.0, "max_deg": 59.8, "min_counts": 1970.0, "max_counts": 2730.0, "home_counts": 2050.0, "folded_counts": 2050.0, "stand_counts": 2650.0}, "elbow": {"counts": 2047.0, "deg": 0.0, "min_deg": -7.0, "max_deg": 55.6, "min_counts": 1967.0, "max_counts": 2680.0, "home_counts": 2047.0, "folded_counts": 2047.0, "stand_counts": 2600.0}, "roll": {"counts": 2044.0, "deg": 0.0, "min_deg": -2.6, "max_deg": 2.6, "min_counts": 2014.0, "max_counts": 2074.0, "home_counts": 2044.0, "folded_counts": None, "stand_counts": None}, "pitch": {"counts": 2000.0, "deg": 0.0, "min_deg": -1.3, "max_deg": 4.0, "min_counts": 1955.0, "max_counts": 2015.0, "home_counts": 2000.0, "folded_counts": None, "stand_counts": None}}, "stands": True, "speed_deg_s": 4.4, "acceleration_deg_s2": 35.2, "load_limit": 0.6, "heat_stop_c": 69, "counts_per_turn": 4096.0},
        }
        # Where an unmute brings it back to (lamp-actions' `before_mute`).
        self._before_mute = 50
        self._refusals: dict[str, list[tuple[str, str, int | None]]] = defaultdict(list)
        # Each connection whose head follows the hand (`look` at `hand`) and
        # its lease, until its stop, another look, or the lease ends; and the
        # last hand said.
        self.following: dict[int, tuple[ServerConnection, str]] = {}
        self.hand: dict | None = None
        # Each computer's own turn, by the id of the turn.start that opened
        # it, until its `done`; and each computer's mute, held by the
        # connection and request id of its listen.set false, until it says
        # true, its last connection closes or `hand_on_head` lifts it.
        self.turns: dict[str, int] = {}
        # The last `agent.task`'s number: each computer's task takes the next.
        self.tasks = 0
        self.mutes: dict[str, tuple[ServerConnection, int]] = {}
        self._client_of: dict[int, str] = {}
        self._connections: set[ServerConnection] = set()
        # Each connection's microphone stream (`microphone.stream`), and the
        # made-up ears' next block's `sequence`.
        self.listening: dict[int, asyncio.Task] = {}
        self.audio_sequence = 0
        # The one speaker stream (`speaker.stream`) of this lamp, if running:
        # its connection, computer, turn, rate and counters; the sound played
        # by each computer; and how long a stream may go with no frame and
        # how often it says its stats (the lamp's 2 s each; a test may
        # shorten them).
        self.speaker: dict[str, Any] | None = None
        self.speaker_turns = 0
        self.speaker_played: dict[str, bytearray] = defaultdict(bytearray)
        self.speaker_played_all = bytearray()
        # Each accepted frame's (sequence, sample bytes), in order.
        self.speaker_frames: list[tuple[Any, int]] = []
        self.speaker_idle_after = 2.0
        self.speaker_stats_every = 2.0
        self._next_lease = 1
        self._server = None
        self._connected: list = []
        self._folders: list[str] = []
        self._validator = (
            jsonschema.Draft202012Validator({**schema.schema(), "oneOf": [{"$ref": "#/$defs/request"}]})
            if jsonschema
            else None
        )
        self._app_validator = (
            jsonschema.Draft202012Validator({**schema.schema(), "oneOf": [{"$ref": "#/$defs/app_request"}]})
            if jsonschema
            else None
        )
        # The ROS-style door (docs/ros-door.md, T9): "ros" after hello, grant "bus", switches a
        # connection (either socket: `_serve` is shared) to speak foxglove.websocket.v1 for the
        # rest of its life. What it then speaks is not reimplemented here: this fake proxies the
        # connection, frame for frame, to one real `lampos.ros.testing.FakeBridge`, so a client
        # sees exactly what that bridge's own 238 kit tests are checked against.
        self.ros_on = ros
        self.ros_namespace = ros_namespace  # False: a client may publish anywhere (a program the rule would refuse, kept under test)
        self.ros_bridge: Any = None
        # demo/ and app/ topics: (connection, its channel id) -> the topic it advertises there
        self._ros_ads: dict[tuple[int, int], str] = {}
        self._ros_mode: dict[int, Any] = {}  # id(ws) of a switched connection -> its inner connection

    def _lamp_known(self) -> dict:
        """The `lamp` of hello's answer: the welcome's and, when known, the build."""
        return {**self.lamp, **({} if self.build is None else {"build": self.build})}

    async def __aenter__(self) -> "FakeLamp":
        cert, key = _certificate()
        self.pin = pin_of(x509.load_pem_x509_certificate(cert).public_bytes(serialization.Encoding.DER))
        self.fp = self.pin[:16]
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        # No TLS 1.3 session tickets, as the lamp's door (server.rs acceptor): read by websockets'
        # sync client on its reading thread while it writes the upgrade request, they lost that
        # request now and then (the ROS connects that timed out, 3 Dec).
        context.num_tickets = 0
        with tempfile.TemporaryDirectory() as folder:
            cert_path, key_path = os.path.join(folder, "c.pem"), os.path.join(folder, "k.pem")
            with open(cert_path, "wb") as file:
                file.write(cert)
            with open(key_path, "wb") as file:
                file.write(key)
            context.load_cert_chain(cert_path, key_path)
        self._server = await serve(self._serve, self.host, 0, ssl=context)
        self.port = self._server.sockets[0].getsockname()[1]
        if self.local:
            self._local_dir = tempfile.TemporaryDirectory()
            self.local_path = os.path.join(self._local_dir.name, "control.sock")
            self._local_server = await unix_serve(self._serve_local, self.local_path)
        if self.app:
            self._app_dir = tempfile.TemporaryDirectory()
            self.app_path = os.path.join(self._app_dir.name, "app.sock")
            self._app_server = await unix_serve(self._serve_app, self.app_path)
        if self.ros_on:
            self.ros_bridge = _ros_fake_bridge(self)
        return self

    async def __aexit__(self, *_exc) -> None:
        for lamp in self._connected:
            # A test may have dropped or closed it already (a lease held on a dead
            # socket): that must not mask the test's own result.
            with contextlib.suppress(Exception):
                await lamp.close()
        self._connected.clear()
        self._server.close()
        await self._server.wait_closed()
        if self._local_server is not None:
            self._local_server.close()
            await self._local_server.wait_closed()
            self._local_dir.cleanup()
        if self._app_server is not None:
            self._app_server.close()
            await self._app_server.wait_closed()
            self._app_dir.cleanup()
        # The bridge last: a `ros` connection's proxy (`_ros_proxy`) still closing its own connection
        # to the bridge when the bridge went first waited out its 10 s close timeout.
        if self.ros_bridge is not None:
            self.ros_bridge.close()
        for folder in self._folders:
            shutil.rmtree(folder, ignore_errors=True)
        self._folders.clear()

    async def connect(self, *, name: str | None = None) -> Any:
        """A `Lamp` paired with this fake and connected, for a test of your own
        program: no code, pin or keyring to set up. Its keyring is a folder of its
        own (removed on exit, your `LAMPOS_HOME` untouched), and it is closed when
        the fake is. Call it again for a second computer.

            async with FakeLamp() as fake:
                lamp = await fake.connect()
                await lamp.say("hello")
                assert fake.asked("say") == [{"text": "hello"}]
        """
        from .client import Lamp
        from .keys import Keyring

        name = name or f"test app {len(self._connected) + 1}"  # each computer has its own name
        folder = tempfile.mkdtemp(prefix="lampos-fake-")
        self._folders.append(folder)
        ring = Keyring(folder)
        await Lamp.pair(self.code, self.host, pin=self.pin, port=self.port, name=name, keyring=ring)
        lamp = await Lamp.connect(keyring=ring)
        self._connected.append(lamp)
        return lamp

    # What a test asks of it.

    def asked(self, op: str) -> list[dict]:
        """The fields of every `op` request taken, oldest first."""
        return [
            {k: v for k, v in request.items() if k not in ("id", "op")}
            for request in self.requests
            if request["op"] == op
        ]

    def refuse_next(self, op: str, code: str, why: str = "refused by the test", retry_ms: int | None = None) -> None:
        """The next `op` is answered with this error."""
        self._refusals[op].append((code, why, retry_ms))

    async def emit(self, event: str, **fields: Any) -> None:
        """Say `event` to every connection that subscribed to it."""
        frame = json.dumps({"ev": event, "at": _now(), **fields})
        for ws in list(self._connections):
            if event in self.subscribed[id(ws)]:
                await ws.send(frame)

    async def _agent_task(self, ws, client: str, request: dict) -> None:
        """`agent.task` as lamp-control answers it on a lamp whose agent is
        OpenClaw: the text is 1 to 2000 characters, not only white space; the
        task's number, then one `task.progress` and its `task.done`, told only
        to this computer's connections that subscribed. The fake holds no
        rate: `refuse_next("agent.task", "rate", ...)` stands for it."""
        id_, text = request["id"], request["text"]
        if not text.strip() or len(text) > 2000:
            self.requests.remove(request)
            await self._refuse(ws, id_, "bad_request", "text: 1 to 2000 characters")
            return
        self.tasks += 1
        task = self.tasks
        await self._ok(ws, id_, task=task, engine="openclaw")
        await self._tell_client(client, "task.progress", task=task, n=1, kind="reply", result="done in the fake")
        await self._tell_client(client, "task.done", task=task, state="finished", result="done in the fake")

    async def _tell_client(self, client: str, event: str, **fields: Any) -> None:
        """Say `event` to `client`'s own connections that subscribed to it, never another computer's."""
        frame = json.dumps({"ev": event, "at": _now(), **fields})
        for ws in list(self._connections):
            if self._client_of.get(id(ws)) == client and event in self.subscribed[id(ws)]:
                await ws.send(frame)

    async def set_air(self, **reading: Any) -> None:
        """The air sensor reads `reading` (`pm2_5=40.0, co2_ppm=1300, feel="stuffy"`, ...): `get` `air` answers it,
        and `air.changed` is told, as lamp-control tells a change past a step. With nothing, no sensor:
        `{"known": False}`."""
        self.state["air"] = {**reading, "known": True} if reading else {"known": False}
        if reading:
            await self.emit("air.changed", **reading)

    async def set_volume(self, level: int) -> None:
        """The person changes the volume (by voice or in the app), or a
        `volume` op does: `get("volume")` follows, and subscribers hear
        `volume.changed` when it changed, as lamp-control tells it from
        `speaker/volume`."""
        level = max(0, min(100, round(level)))
        now = {"level": level, "muted": level == 0}
        before, self.state["volume"] = self.state["volume"], now
        if before != now:
            await self.emit("volume.changed", **now)
        if now["muted"]:
            await self.end_speaker(SPEAKER_MUTED)

    def _show(self, request: dict, pixels: list[str] | None = None) -> None:
        """The ring shows a computer's light while it lasts; with `pixels`, a
        computer's own colours (each `#rrggbb`, as asked of the ring): the nearest
        named light beside them, and `shows.pixels` while it lasts (docs/control.md)."""
        if pixels is None:
            light = {"on": True, "colour": request["colour"], "level": request["level"]}
        else:
            drawn = _drawn_pixels(pixels, request.get("brightness"))
            light = _nearest_light(drawn)
            self.shown_pixels = pixels
            pixels = ["#{:02x}{:02x}{:02x}".format(*pixel) for pixel in drawn]
        self.shown = (light, self.clock() + request.get("for_ms", 30_000) / 1000, pixels)

    def light_state(self) -> dict:
        """`get`'s light, as lamp-control answers it (Nine's light/drawn): the
        person's own (`state["light"]`: on, colour, level) and `shows`, what the
        ring draws now. That's the newest light a computer asked for while it
        lasts, else the person's own. With neither, no `shows`. No pattern.
        null with nothing to say, as lamp-control answers before it has heard
        light/state or light/drawn. The person's own stands in for light/drawn
        here, as the ring publishes both when it draws the person's light."""
        own = dict(self.state.get("light") or {})
        if self.shown is not None and self.shown[1] > self.clock():
            own["shows"] = dict(self.shown[0])
            if self.shown[2] is not None:
                own["shows"]["pixels"] = list(self.shown[2])
        elif any(key in own for key in ("on", "colour", "level")):
            own["shows"] = {key: own[key] for key in ("on", "colour", "level") if key in own}
        return own or None

    async def emit_hand_track(self, track: list[dict], *, realtime: bool = False) -> None:
        """Say a `humans/hands/tracked` track (`hand_track`) as lamp-control
        would (`hand_events`): `hand` events by change, at most four a second,
        and `seen: false` once the hand is gone. `realtime` paces them by the
        track's clock; without it they go as fast as they can. A lost hand
        doesn't end a following: the head waits for it, as the lamp's does."""
        started = asyncio.get_running_loop().time()
        first = track[0]["t"] if track else 0
        for at, event in hand_events(track):
            if realtime:
                await asyncio.sleep(max(0.0, started + (at - first) / 1e6 - asyncio.get_running_loop().time()))
            self.hand = event if event["seen"] else None
            await self.emit("hand", **event)

    def stop_following(self, ws: ServerConnection | None = None) -> None:
        """End the following of `ws` (or of every connection). lamp-control
        says nothing for it: the head just stops following."""
        for key, (held_ws, _lease) in list(self.following.items()):
            if ws is None or held_ws is ws:
                del self.following[key]

    def _unfollow(self, lease: str) -> None:
        for key, (_ws, held) in list(self.following.items()):
            if held == lease:
                del self.following[key]

    def lose_audio(self, blocks: int) -> None:
        """The made-up ears skip `blocks` blocks, as sound lost on the way:
        the next block's `sequence` jumps, and each stream says it in `lost`."""
        self.audio_sequence += blocks

    async def set_private(self, private: bool = True) -> None:
        """The privacy switch: on, every microphone stream ends at once with
        `microphone.ended`, as lamp-control's do, and a new one is refused."""
        self.state["lamp"]["private"] = private
        if private:
            await self._end_listening("the lamp is private")
            await self.end_speaker(SPEAKER_PRIVATE)

    async def set_in_view(self, count: int) -> None:
        """How many people are in view (`presence`'s `count`): above one,
        every microphone stream ends at once with `microphone.ended`
        ("someone else is here"), and a new one is refused, as lamp-control
        does, since it can't tell the owner from anyone else."""
        self.state["presence"]["count"] = count
        if count > 1:
            await self._end_listening(SOMEONE_ELSE)

    def played_samples(self, client: str | None = None) -> bytes:
        """The sound the speaker played: the samples (mono S16LE, as sent)
        of every accepted frame, of `client`'s (a computer's id, `c_...`) or, with none given, of all of them in the order
        they came."""
        if client is not None:
            return bytes(self.speaker_played.get(client, b""))
        return bytes(self.speaker_played_all)

    def speaker_stray_total(self) -> int:
        """How many binary messages the speaker dropped as stray, over the
        stream that runs (what its next `speaker.stats` says)."""
        return self.speaker["stray"] if self.speaker is not None else 0

    async def end_speaker(self, why: str) -> None:
        """The speaker stream ends at once with `speaker.ended` (`why`: the
        lamp's words, `private`, `muted`, `idle`, `limit`, ...) to its
        computer, as lamp-control's does; nothing if none runs."""
        run, self.speaker = self.speaker, None
        if run is None:
            return
        run["task"].cancel()
        with contextlib.suppress(ConnectionClosed):
            await run["ws"].send(json.dumps({"ev": "speaker.ended", "why": why, "turn": run["turn"]}))

    async def _speaker_watch(self, run: dict) -> None:
        """What lamp-control's run thread does for a stream: `speaker.stats`
        every `speaker_stats_every`, and the end, `idle`, once no frame of
        sound has come for `speaker_idle_after`."""
        loop = asyncio.get_running_loop()
        next_stats = loop.time() + self.speaker_stats_every
        while True:
            now = loop.time()
            until = min(next_stats, run["last_frame"] + self.speaker_idle_after)
            await asyncio.sleep(max(until - now, 0))
            if self.speaker is not run:
                return
            now = loop.time()
            if now >= run["last_frame"] + self.speaker_idle_after:
                self.speaker = None
                with contextlib.suppress(ConnectionClosed):
                    await run["ws"].send(json.dumps({"ev": "speaker.ended", "why": "idle", "turn": run["turn"]}))
                return
            if now >= next_stats:
                next_stats = now + self.speaker_stats_every
                with contextlib.suppress(ConnectionClosed):
                    await run["ws"].send(json.dumps({
                        "ev": "speaker.stats", "turn": run["turn"], "buffered_ms": 0, "lost": 0,
                        "underruns": 0, "limited": 0, "stray": run["stray"],
                    }))

    def _speaker_frame(self, ws: ServerConnection, client: str, message: bytes) -> None:
        """A binary message, as lamp-control's `Speaker::frame`: dropped with
        no answer unless a stream runs; another connection's, or one of a
        size a stream doesn't take (empty, odd, over 9,600 bytes of samples,
        or a header that isn't `speaker.audio`'s), is counted `stray`; only
        real sound keeps the stream's idle clock going."""
        run = self.speaker
        if run is None:
            return
        if run["ws"] is not ws:
            run["stray"] += 1
            return
        samples = b""
        try:
            length = int.from_bytes(message[:4], "big")
            header = json.loads(message[4 : 4 + length])
            if len(message) >= 4 + length and header.get("ev") == "speaker.audio":
                samples = message[4 + length :]
        except (ValueError, AttributeError):
            pass
        if not samples or len(samples) > SPEAKER_FRAME_MAX or len(samples) % 2:
            run["stray"] += 1
            return
        run["last_frame"] = asyncio.get_running_loop().time()
        self.speaker_frames.append((header.get("sequence"), len(samples)))
        self.speaker_played[client].extend(samples)
        self.speaker_played_all.extend(samples)

    async def _speaker_stream(self, ws: ServerConnection, client: str, id_, request: dict) -> None:
        """`speaker.stream`, as lamp-control's speaker.rs: off ends this
        connection's own stream with no event; on again, from any computer,
        replaces the one that runs (its connection is told `speaker.ended`,
        `replaced`); never while the lamp is private or muted."""
        run = self.speaker
        if not request["on"]:
            if run is not None and run["ws"] is ws:
                self.speaker = None
                run["task"].cancel()
            await self._ok(ws, id_, stream="off")
            return
        if self.state["lamp"]["private"]:
            await self._refuse(ws, id_, "private", SPEAKER_PRIVATE)
            return
        if self.state["volume"]["muted"]:
            await self._refuse(ws, id_, "refused", SPEAKER_MUTED)
            return
        rate = request.get("sample_rate", 16_000)
        if rate not in SPEAKER_RATES:
            await self._refuse(ws, id_, "bad_request", "sample_rate: 16000 or 24000")
            return
        self.speaker_turns += 1
        new: dict[str, Any] = {
            "ws": ws, "client": client, "turn": self.speaker_turns, "rate": rate, "stray": 0,
            "last_frame": asyncio.get_running_loop().time(),
        }
        self.speaker = new
        if run is not None:
            run["task"].cancel()
            with contextlib.suppress(ConnectionClosed):
                await run["ws"].send(json.dumps({"ev": "speaker.ended", "why": "replaced", "turn": run["turn"]}))
        new["task"] = asyncio.ensure_future(self._speaker_watch(new))
        await self._ok(
            ws, id_, stream="on", sample_rate=rate, channels=1, format="s16le", frame_ms=[10, 100],
            buffer_ms=SPEAKER_BUFFER_MS, source="speaker", turn=new["turn"],
        )

    async def _end_listening(self, why: str) -> None:
        for key, task in list(self.listening.items()):
            self.listening.pop(key, None)
            task.cancel()
            ws = next((ws for ws in self._connections if id(ws) == key), None)
            if ws is not None:
                await ws.send(json.dumps({"ev": "microphone.ended", "why": why}))

    def _stop_listening(self, ws: ServerConnection) -> None:
        task = self.listening.pop(id(ws), None)
        if task is not None:
            task.cancel()

    async def _listen(self, ws: ServerConnection) -> None:
        """One block every 20 ms of a quiet 440 Hz tone, as binary frames:
        the header's length, the header, then the samples."""
        last: int | None = None
        while True:
            sequence = self.audio_sequence
            self.audio_sequence += 1
            lost = 0 if last is None else max(sequence - last - 1, 0)
            last = sequence
            samples = tone_block(sequence)
            header = json.dumps({
                "ev": "microphone.audio", "sequence": sequence, "lost": lost, "sample_rate": AUDIO_RATE,
                "channels": 1, "format": "s16le", "bytes": len(samples),
            }).encode()
            try:
                await ws.send(len(header).to_bytes(4, "big") + header + samples)
            except ConnectionClosed:
                return
            await asyncio.sleep(AUDIO_EVERY_S)

    async def lease_event(self, lease: str, state: str, why: str | None = None) -> None:
        """Tell a lease's holder its lease is `held`, `suspended` or `lost`
        (and, lost, end it here), as the lamp would."""
        holder = self.leases.get(lease)
        if holder is None:
            return
        if state == "lost":
            self.leases.pop(lease)
        else:
            # A suspended lease still stands, but the body is not held: a look
            # or `joints` under it is taken by the door and dropped by the body.
            holder["state"] = state
        event: dict[str, Any] = {"ev": "lease", "lease": lease, "state": state}
        if why is not None:
            event["why"] = why
        await holder["ws"].send(json.dumps(event))
        if state == "lost":
            self._unfollow(lease)

    async def lose_lease(self, lease: str, why: str = "hand") -> None:
        """The lamp takes a lease back, as a hand on the head would."""
        await self.lease_event(lease, "lost", why)

    async def done(self, re: int, how: str = "finished", why: str | None = None) -> None:
        """End the action whose request id was `re`, to the client that asked."""
        # A turn's outcome ends it, as the voice's does.
        self.turns = {client: started for client, started in self.turns.items() if started != re}
        await self._send_done(re, {"how": how} if why is None else {"how": how, "why": why})

    async def restart(self) -> None:
        """The lamp restarts, as on every update: each connection closes
        (1012, "service restart"), and pairings stay. A program connects
        again (`Lamp.keep_connected`)."""
        for ws in list(self._connections):
            await ws.close(1012, "the lamp restarts")

    async def hand_on_head(self) -> None:
        """A hand on the head lifts every computer's mute, as the voice does:
        each is told with a `done` `cut_short` on the listen.set that held it."""
        mutes, self.mutes = self.mutes, {}
        for ws, re in mutes.values():
            await ws.send(json.dumps({"ev": "done", "re": re, "how": "cut_short", "why": "a hand on the head"}))

    async def _look_done(self, ws: ServerConnection, id_: int, yaw: float, pitch: float, drop: str | None = None) -> None:
        """A look the door takes (`{"to": "body"}`), and the body's answer as
        its `done`: there, or, while the computer's body lease is suspended (a
        conversation), dropped as the body says it (body_lease.rs `done_of`)."""
        await self._ok(ws, id_, to="body")
        if not self.auto_done:
            return
        suspended = any(h["ws"] is ws and "body" in h["parts"] and h.get("state") == "suspended" for h in self.leases.values())
        if suspended:
            await self._send_done(id_, {"how": "dropped", "why": "the body is not held"})
        elif drop is not None:
            await self._send_done(id_, {"how": "dropped", "why": drop})
        else:
            await self._send_done(id_, {"how": "finished", "yaw": yaw, "pitch": pitch, "clamped": False})

    async def _send_done(self, re: int, fields: dict[str, Any]) -> None:
        ws = self._asker.get(re)
        if ws is not None:
            await ws.send(json.dumps({"ev": "done", "re": re, **fields}))

    # The protocol.

    def mint_token(self, grants: tuple[str, ...] | list[str], run: str = "run-1", skill: str = "skill") -> str:
        """A one-run token for `run` with exactly `grants`, as lamp-control mints one from the owner's yes for a
        skill (`Lamp.local(token)` on `local_path`). One live token a run: a second mint replaces the first."""
        for token in [t for t, held in self.tokens.items() if held["run"] == run]:
            self.tokens.pop(token)
        token = b64(os.urandom(32)).replace("+", "-").replace("/", "_").rstrip("=")
        self.tokens[token] = {"grants": list(grants), "run": run, "skill": skill}
        return token

    async def end_run(self, run: str) -> None:
        """The run ended: its token is no good and its connections close, saying why."""
        for token in [t for t, held in self.tokens.items() if held["run"] == run]:
            self.tokens.pop(token)
        for ws in [ws for ws in list(self._connections) if self._client_of.get(id(ws)) == _door_client(f"skill-run:{run}")]:
            await ws.close(1000, "the run ended")

    async def _serve_local(self, ws: ServerConnection) -> None:
        self._local_ws.add(id(ws))
        try:
            await self._serve(ws)
        finally:
            self._local_ws.discard(id(ws))

    async def _serve_app(self, ws: ServerConnection) -> None:
        self._app_ws.add(id(ws))
        try:
            await self._serve(ws)
        finally:
            self._app_ws.discard(id(ws))

    async def _serve(self, ws: ServerConnection) -> None:
        nonce = os.urandom(32)
        client: str | None = None
        self._connections.add(ws)
        try:
            await ws.send(json.dumps({"ev": "welcome", "at": _now(), "nonce": b64(nonce), "lamp": self.lamp}))
            async for text in ws:
                if isinstance(text, bytes):
                    # Binary: sound for the speaker, from a computer known.
                    known = self._client_of.get(id(ws))
                    if known is not None:
                        self._speaker_frame(ws, known, text)
                    continue
                try:
                    request = json.loads(text)
                except json.JSONDecodeError:
                    await self._refuse(ws, None, "bad_request", "not JSON")
                    continue
                self.received.append(request)
                id_ = request.get("id") if isinstance(request.get("id"), int) else None
                # As lamp-control's protocol.rs, once a move has parsed (an id,
                # and frames of five whole counts) and before grants or leases:
                # one it won't take, or the body would drop, is refused in its
                # words (#4217). Anything else is the schema's to refuse.
                if (
                    request.get("op") == "move"
                    and id_ is not None
                    and _whole(request.get("step_ms"))
                    and _frames(request.get("frames"))
                ):
                    refusal = move_refusal(
                        request["step_ms"], request["frames"], MOVE_FARTHEST if self.app_reach else SKILL_FARTHEST
                    )
                    if refusal is not None:
                        await self._refuse(ws, id_, "bad_request", refusal)
                        continue
                # As lamp-control's protocol.rs for a light: its own limits, in its
                # words, whether or not jsonschema is installed here.
                if request.get("op") == "light" and id_ is not None:
                    refusal = light_refusal(request)
                    if refusal is not None:
                        await self._refuse(ws, id_, "bad_request", refusal)
                        continue
                if request.get("op") in schema.app_ops():
                    # An app's own ops: only on an app's socket, held to the schema's `app_request`.
                    if id(ws) not in self._app_ws:
                        await self._refuse(ws, id_, "bad_request", f"{request['op']}: only on an app's socket")
                        continue
                    errors = list(self._app_validator.iter_errors(request)) if self._app_validator is not None else []
                    if errors:
                        await self._refuse(ws, id_, "bad_request", errors[0].message)
                        continue
                elif self._validator is not None and request.get("op") != "ros":
                    # "ros" (docs/ros-door.md) is not in control.schema.json yet: h3 owns that
                    # copy. Until it lands, this fake takes the op on its own id/op shape alone.
                    errors = list(self._validator.iter_errors(request))
                    if errors:
                        await self._refuse(ws, id_, "bad_request", errors[0].message)
                        continue
                if request.get("op") == "move" and not _whole(request.get("step_ms")):
                    await self._refuse(ws, id_, "bad_request", "step_ms: a whole number of ms")
                    continue
                if request.get("op") == "move" and not _frames(request.get("frames")):
                    await self._refuse(ws, id_, "bad_request", "frames: each frame is five whole counts")
                    continue
                op = request.get("op")
                if op == "pair" and id(ws) in self._app_ws:
                    await self._refuse(ws, id_, "bad_request", "this socket is not for pairing: it is an app's")
                    continue
                if op == "pair" and id(ws) in self._local_ws:
                    await self._refuse(ws, id_, "bad_request", "this socket is not for pairing: it is a skill run's")
                    continue
                if op == "pair":
                    await self._pair(ws, request, nonce)
                    continue
                if op == "hello":
                    client = await self._hello(ws, request, nonce)
                    if client is not None:
                        self._client_of[id(ws)] = client
                    continue
                if client is None:
                    await self._refuse(ws, id_, "no_hello", "hello first")
                    continue
                if op == "ros":
                    await self._ros_switch(ws, client, id_)
                    continue
                await self._op(ws, client, request)
        finally:
            self._connections.discard(ws)
            self.subscribed.pop(id(ws), None)
            self.app_phrases.pop(id(ws), None)
            self.following.pop(id(ws), None)
            # A computer gone lifts its mute: its last connection closed.
            gone = self._client_of.pop(id(ws), None)
            if gone is not None and gone not in self._client_of.values():
                self.mutes.pop(gone, None)
            self._stop_listening(ws)
            # Its connection closed: its speaker stream ends, with no event.
            if self.speaker is not None and self.speaker["ws"] is ws:
                self.speaker["task"].cancel()
                self.speaker = None
            for lease in [l for l, held in self.leases.items() if held["ws"] is ws]:
                self.leases.pop(lease)

    async def _refuse(self, ws, re, code: str, why: str, retry_ms: int | None = None) -> None:
        error: dict[str, Any] = {"code": code, "why": why}
        if retry_ms is not None:
            error["retry_ms"] = retry_ms
        await ws.send(json.dumps({"re": re, "ok": False, "error": error}))

    async def _ok(self, ws, re, **fields: Any) -> None:
        await ws.send(json.dumps({"re": re, "ok": True, **fields}))

    async def _pair(self, ws, request: dict, nonce: bytes) -> None:
        key = unb64(request["key"])
        if unb64(request["proof"]) != proof(self.code, bytes.fromhex(self.pin), key, nonce):
            await self._refuse(ws, request["id"], "unpaired", "the code does not match")
            return
        client = f"c_{len(self.clients) + 1:04x}"
        self.clients[client] = {"key": key, "name": request["name"], "grants": list(self.grants)}
        await self._ok(ws, request["id"], client=client, grants=self.grants)

    async def _hello(self, ws, request: dict, nonce: bytes) -> str | None:
        if id(ws) in self._app_ws:
            return await self._hello_app(ws, request)
        if id(ws) in self._local_ws or "token" in request:
            return await self._hello_token(ws, request)
        paired = self.clients.get(request["client"])
        try:
            if paired is None:
                raise ValueError
            Ed25519PublicKey.from_public_bytes(paired["key"]).verify(unb64(request["sig"]), HELLO + nonce)
        except Exception:
            await self._refuse(ws, request["id"], "unpaired", "not paired, or a bad signature")
            await ws.close()
            return None
        limits = {**LIMITS, "motion_done": True} if self.motion_done else LIMITS
        await self._ok(ws, request["id"], lamp=self._lamp_known(), grants=paired["grants"], limits=limits, **self._said_client(request["client"]))
        return request["client"]

    def _said_client(self, client: str) -> dict[str, str]:
        """hello's `client` field, as `says_client` has it: the connection's own id, none, or a test's."""
        if self.says_client is False:
            return {}
        return {"client": client if self.says_client is True else str(self.says_client)}

    async def _hello_app(self, ws, request: dict) -> str | None:
        """A hello on an app's socket (#7415): client c_0 and a zero signature, as the agent socket's, and no token;
        the app is known by the socket (the kernel's word on its cgroup), not by anything it sends. The reply adds the
        app's name and version beside the manifest's grants."""
        if request.get("client") != "c_0" or request.get("sig") != base64.b64encode(bytes(64)).decode() or "token" in request:
            await self._refuse(ws, request["id"], "bad_request", "on this socket hello is client c_0 and a zero sig, no token")
            await ws.close()
            return None
        client = _door_client(f"app:{self.app_name}")
        self.clients[client] = {"key": b"", "name": f"app {self.app_name}", "grants": list(self.app_grants)}
        limits = {**LIMITS, "motion_done": True} if self.motion_done else LIMITS
        said: dict[str, Any] = {"app": self.app_name, "version": self.app_version}
        if self.app_tools:
            said["tools"] = True
        await self._ok(ws, request["id"], lamp=self.lamp, grants=list(self.app_grants), limits=limits, **said, **self._said_client(client))
        return client

    async def _hello_token(self, ws, request: dict) -> str | None:
        """A hello on the control socket: a live one-run token and no key (client c_0, a zero signature)."""
        if id(ws) not in self._local_ws:
            # As lamp-control's other doors: a token is no part of hello there.
            await self._refuse(ws, request["id"], "bad_request", "token: only on a skill run's socket")
            return None
        # The hello an SDK sends here, exactly: client c_0 and the zero signature beside the token. A real client's id or
        # signature is refused, not ignored, as lamp-control does (bad_request).
        if request.get("client") != "c_0" or request.get("sig") != base64.b64encode(bytes(64)).decode():
            await self._refuse(ws, request["id"], "bad_request", "on this socket hello is client c_0, a zero sig and the token")
            await ws.close()
            return None
        held = self.tokens.get(request.get("token", ""))
        if held is None:
            await self._refuse(ws, request["id"], "no_grant", "no token for this run")
            await ws.close()
            return None
        client = _door_client(f"skill-run:{held['run']}")
        self.clients[client] = {"key": b"", "name": f"skill (run {held['run']})", "grants": held["grants"]}
        limits = {**LIMITS, "motion_done": True} if self.motion_done else LIMITS
        await self._ok(ws, request["id"], lamp=self.lamp, grants=held["grants"], limits=limits, run=held["run"], skill=held["skill"], **self._said_client(client))
        return client

    # The grant each event and state needs, as lamp-control's own (#3736).
    EVENT_GRANT = {
        "person.arrived": "look", "person.left": "look", "person.stood_up": "look", "person.facing": "look",
        "hand": "look",
        "phrase.heard": "hear", "name.heard": "hear", "sound.heard": "sound",
        "air.changed": "air",
        "volume.changed": "volume",
        "body.state": "body",
        "lamp.said": "speech",
        "task.progress": "agent", "task.done": "agent",
    }
    STATE_GRANT = {"presence": "look", "air": "air", "device": "device", "volume": "volume", "body": "body"}

    def _needs(self, op: str, request: dict) -> list[str]:
        if op == "phrases.set":
            return ["hear"]
        if op in ("apps.remember", "apps.context"):
            return ["remember"]
        if op == "subscribe":
            return sorted({self.EVENT_GRANT[e] for e in request.get("events", []) if e in self.EVENT_GRANT})
        if op == "get":
            return sorted({self.STATE_GRANT[s] for s in request.get("state", []) if s in self.STATE_GRANT})
        if op == "lease.take":
            # A lease's parts; a `sound.upload`'s or `skill.push`'s `parts` is a count.
            return [{"body": "body", "light": "light", "voice": "speak"}[p] for p in request.get("parts", [])]
        body = {"gesture", "move", "play", "joints", "look"}
        if op in body:
            return ["body", "look"] if op == "look" and request.get("at") in ("face", "hand") else ["body"]
        return {
            "express": ["body", "light"],
            "light": ["light"],
            "say": ["speak"],
            "sound": ["speak"],
            "camera.snapshot": ["camera"],
            "camera.stream": ["camera"],
            "pose": ["camera"],
            "sound.upload": ["speak"],
            "sound.list": ["speak"],
            "sound.remove": ["speak"],
            "notes.set": ["notes"],
            "notes.get": ["notes"],
            "notes.delete": ["notes"],
            "notes.list": ["notes"],
            "skill.push": ["skills"],
            "skill.list": ["skills"],
            "skill.remove": ["skills"],
            "app.push": ["skills"],
            "app.list": ["skills"],
            "app.remove": ["skills"],
            # A turn speaks and hears what is said to the lamp.
            "turn.start": ["speak", "hear"],
            "turn.end": ["speak"],
            "listen.set": ["hear"],
            # A task for the lamp's own agent: the owner's yes is the grant.
            "agent.task": ["agent"],
            "think.fast": ["agent"],
            "volume": ["volume"],
            "microphone.stream": ["microphone"],
            "speaker.stream": ["speaker"],
        }.get(op, [])

    def revoke(self, client: str) -> None:
        """The owner lets `client` go, as lamp-control's revoke: its key, its
        clips and its notes are gone."""
        self.clients.pop(client, None)
        self.clips.pop(client, None)
        self.notes.pop(client, None)
        # Its speaker stream ends with it, with no event (`end_of`).
        if self.speaker is not None and self.speaker["client"] == client:
            self.speaker["task"].cancel()
            self.speaker = None

    async def _notes(self, ws, client: str, request: dict) -> None:
        """One `notes.*` op, as lamp-control's notes.rs answers it: this
        computer's own keys only, the value at most 16384 bytes serialized, 256
        keys and 262144 bytes of keys and values in all."""
        id_, op = request["id"], request["op"]
        room = self.notes.get(client, {})

        def size(value: Any) -> int:
            return len(json.dumps(value, separators=(",", ":"), ensure_ascii=False).encode())

        def held(keys: dict) -> int:
            return sum(len(k.encode()) + size(v) for k, v in keys.items())

        if op == "notes.set":
            key, value = request["key"], request["value"]
            bytes_ = size(value)
            if bytes_ > 16_384:
                await self._refuse(ws, id_, "bad_request", f"value: {bytes_} bytes, over the 16384 one note may take")
                return
            after = {**room, key: value}
            if len(after) > 256 or held(after) > 262_144:
                await self._refuse(
                    ws, id_, "refused",
                    f"this computer's notes are full: it keeps 256 keys at most and 262144 bytes in all (now {len(room)} keys, {held(room)} bytes)",
                )
                return
            self.notes[client] = after
            await self._ok(ws, id_, key=key, bytes=bytes_)
        elif op == "notes.get":
            if request["key"] in room:
                await self._ok(ws, id_, key=request["key"], found=True, value=room[request["key"]])
            else:
                await self._ok(ws, id_, key=request["key"], found=False)
        elif op == "notes.delete":
            deleted = request["key"] in room
            if deleted:
                del room[request["key"]]
            await self._ok(ws, id_, key=request["key"], deleted=deleted)
        else:
            prefix = request.get("prefix", "")
            keys = [{"key": k, "bytes": size(v)} for k, v in sorted(room.items()) if k.startswith(prefix)]
            await self._ok(
                ws, id_, keys=keys, count=len(keys), total=len(room), bytes=held(room), keys_max=256, bytes_max=262_144
            )

    async def _upload(self, ws, client: str, request: dict) -> None:
        """One `sound.upload` part, as lamp-control's sounds.rs gathers it:
        in order from 0, the same clip, then checked and kept whole."""
        id_ = request["id"]
        key = (request["name"], request["sha256"].lower(), request["size"], request["parts"])
        if request["part"] == 0:
            self._uploads[client] = {"key": key, "next": 0, "bytes": b""}
        flight = self._uploads.get(client)
        if flight is None or flight["key"] != key or flight["next"] != request["part"]:
            self._uploads.pop(client, None)
            await self._refuse(ws, id_, "bad_request", "part: out of order; send the upload again from 0")
            return
        flight["bytes"] += base64.b64decode(request["data"])
        flight["next"] += 1
        if flight["next"] < request["parts"]:
            await self._ok(ws, id_, got=flight["next"])
            return
        data = self._uploads.pop(client)["bytes"]
        if len(data) != request["size"] or hashlib.sha256(data).hexdigest() != key[1]:
            await self._refuse(ws, id_, "bad_request", "sha256: not the clip's")
            return
        why = _clip_refusal(data)
        if why is not None:
            await self._refuse(ws, id_, "bad_request", f"clip: {why}")
            return
        kept = {n: b for n, b in self.clips[client].items() if n != request["name"]}
        if len(kept) >= LIMITS["sounds"]["clips_max"]:
            await self._refuse(ws, id_, "refused", "this computer keeps 64 clips already: remove one first")
            return
        if sum(map(len, kept.values())) + len(data) > LIMITS["sounds"]["store_max_bytes"]:
            await self._refuse(ws, id_, "refused", "this computer's clips would take over 20000000 bytes: remove one first")
            return
        self.clips[client][request["name"]] = data
        await self._ok(ws, id_, sound=_clip(request["name"], data))

    async def _push(self, ws, client: str, id_: int, request: dict) -> None:
        """A part of a push, as lamp-control and the helper take it: in order
        from 0, one push at a time, the whole checked against its SHA-256 and
        its manifest, then kept as this computer's."""
        import base64
        import hashlib
        import io
        import tarfile

        going = self._pushing
        if request["part"] == 0:
            if going and going["client"] != client:
                await self._refuse(ws, id_, "busy", "another computer's push is in flight")
                return
            going = self._pushing = {"client": client, "request": request, "data": b""}
        elif not going or going["client"] != client or request["part"] != going["part"] + 1:
            await self._refuse(ws, id_, "bad_request", "parts out of order")
            return
        going["part"] = request["part"]
        going["data"] += base64.b64decode(request["data"])
        if request["part"] < request["parts"] - 1:
            await self._ok(ws, id_, got=request["part"] + 1)
            return
        self._pushing = None
        data = going["data"]
        if len(data) != request["size"] or hashlib.sha256(data).hexdigest() != request["sha256"].lower():
            await self._refuse(ws, id_, "bad_request", "the package's SHA-256 doesn't match")
            return
        with tarfile.open(fileobj=io.BytesIO(data)) as tar:
            names = tar.getnames()
            manifest = json.loads(tar.extractfile("lamp-skill.json").read())
            moves, left_out = _pushed_moves(tar, manifest["name"])
        if names[0] != "lamp-skill.json" or manifest["name"] != request["name"]:
            await self._refuse(ws, id_, "refused", "not a package of that skill")
            return
        kept = self.pushed.get(request["name"])
        if kept and kept["client"] != client:
            await self._refuse(ws, id_, "refused", "another computer's skill has that name")
            return
        skill = {
            "name": manifest["name"],
            "version": manifest["version"],
            "sha256": request["sha256"].lower(),
            "on": True,
            "held": None,
        }
        # Listed as the helper lists it (lamp-skills `list_pushed_by`): no
        # `client`, which only this fake keeps; `author` is a signed skill's,
        # never a pushed test folder's.
        at = datetime.datetime.now(datetime.timezone.utc).replace(microsecond=0)
        self.pushed[request["name"]] = {
            **skill,
            "pushed_at": at.strftime("%Y-%m-%dT%H:%M:%SZ"),
            "pushed_at_unix_ms": int(at.timestamp() * 1000),
            "author": None,
            "client": client,
            # The moves of its `moves/` kept for `play` (lamp-control's
            # `pushed_moves`): this fake's, never listed.
            "moves": moves,
        }
        await self._ok(
            ws, id_, skill={**skill, "asks": [], "shown": []},
            moves={"kept": sorted(moves), "left_out": [{"name": n, "why": w} for n, w in left_out]},
        )

    async def _app_pushed_op(self, ws, client: str, id_: int, request: dict) -> None:
        """`app.push`, `app.list` and `app.remove`, as lamp-control and the apps helper take them: only with
        LAMP_STORE_APPS and the helper, and only this computer's own apps."""
        if not self.store_apps:
            await self._refuse(ws, id_, "refused", "apps are off on this lamp")
            return
        if not self.apps_helper:
            await self._refuse(ws, id_, "refused", "app push is not on this lamp")
            return
        op = request["op"]
        if op == "app.push":
            await self._push_app(ws, client, id_, request)
        elif op == "app.list":
            await self._ok(ws, id_, apps=[{k: v for k, v in a.items() if k != "client"} for a in self.pushed_apps.values() if a["client"] == client])
        else:
            kept = self.pushed_apps.get(request["name"])
            if not kept or kept["client"] != client:
                await self._refuse(ws, id_, "refused", "not one of this computer's pushed apps")
                return
            del self.pushed_apps[request["name"]]
            await self._ok(ws, id_, removed=request["name"])

    async def _push_app(self, ws, client: str, id_: int, request: dict) -> None:
        """A part of an app push, as a skill's (`_push`): in order from 0, one push at a time, the whole checked
        against its SHA-256, then its manifest (format 2, kind app, unsigned, grants within this pairing's, never
        `remember`), then kept as this computer's, replacing its app of that name."""
        import tarfile

        going = self._app_pushing
        if request["part"] == 0:
            if going and going["client"] != client:
                await self._refuse(ws, id_, "busy", "another computer's push is in flight")
                return
            going = self._app_pushing = {"client": client, "data": b""}
        elif not going or going["client"] != client or request["part"] != going["part"] + 1:
            await self._refuse(ws, id_, "bad_request", "parts out of order")
            return
        going["part"] = request["part"]
        going["data"] += base64.b64decode(request["data"])
        if request["part"] < request["parts"] - 1:
            await self._ok(ws, id_, got=request["part"] + 1)
            return
        self._app_pushing = None
        data = going["data"]
        sha = hashlib.sha256(data).hexdigest()
        if len(data) != request["size"] or sha != request["sha256"].lower():
            await self._refuse(ws, id_, "bad_request", "the package's SHA-256 doesn't match")
            return
        try:
            with tarfile.open(fileobj=io.BytesIO(data), mode="r:") as tar:
                names = tar.getnames()
                manifest = json.loads(tar.extractfile("lamp-skill.json").read())
        except (tarfile.TarError, KeyError, AttributeError, ValueError):
            await self._refuse(ws, id_, "refused", "not an app package")
            return
        if "lamp-skill.sig" in names:
            await self._refuse(ws, id_, "refused", "it carries lamp-skill.sig: a pushed app is unsigned")
            return
        if not isinstance(manifest, dict) or manifest.get("format") != 2 or manifest.get("kind") != "app" or manifest.get("name") != request["name"]:
            await self._refuse(ws, id_, "refused", "not a package of that app")
            return
        grants = self.clients[client]["grants"]
        for grant in manifest.get("grants", []):
            if grant == "remember" or grant not in grants:
                await self._refuse(ws, id_, "no_grant", f"not granted: {grant}")
                return
        if request["name"] in self.store_app_names:
            await self._refuse(ws, id_, "refused", "a Store app has that name")
            return
        kept = self.pushed_apps.get(request["name"])
        if kept and kept["client"] != client:
            await self._refuse(ws, id_, "refused", "another computer's app has that name")
            return
        app = {
            "name": manifest["name"],
            "title": manifest.get("title", manifest["name"]),
            "version": manifest.get("version", ""),
            "sha256": sha,
            "grants": list(manifest.get("grants", [])),
            "net": bool(manifest.get("net", False)),
            "logs": bool(manifest.get("logs", False)),
        }
        self.pushed_apps[request["name"]] = {**app, "stopped": False, "client": client}
        await self._ok(ws, id_, app={**app, "updated": kept is not None, "started": True, "from": "computer"})

    # An installed app's ops and events (#7415).

    async def _app_op(self, ws, request: dict) -> None:
        op, id_ = request["op"], request["id"]
        if op in ("apps.remember", "apps.context"):
            await self._app_memory(ws, request)
            return
        if op == "phrases.set":
            phrases = request["phrases"]
            if any(sum(unicodedata.category(c)[0] in "LMN" for c in phrase) < 8 for phrase in phrases):
                await self._refuse(ws, id_, "bad_request", "a phrase is at least 8 letters")
                return
            # At most 16 an app across its connections: this connection's new list and the others' kept ones.
            others = {p for key, held in self.app_phrases.items() if key != id(ws) for p in held}
            if len(others | set(phrases)) > 16:
                await self._refuse(ws, id_, "bad_request", "at most 16 phrases")
                return
            self.app_phrases[id(ws)] = list(phrases)
            await self._ok(ws, id_, phrases=len(phrases))
        elif op == "app.answer":
            await self._app_answer(ws, request)
        elif op == "app.took":
            self.app_took_turns.append(request["turn"])
            await self._ok(ws, id_)
        elif op == "app.settings.get":
            await self._ok(ws, id_, settings=dict(self.app_settings))
        else:
            # app.panel.set: text only, one a minute an app.
            if any(unicodedata.category(c) == "Cc" for c in [*request["title"], *"".join(request["lines"])]):
                await self._refuse(ws, id_, "bad_request", "text, no control characters")
                return
            now = self.clock()
            if self._panel_at is not None and now - self._panel_at < self.panel_rate_s:
                await self._refuse(ws, id_, "rate", "one panel a minute", retry_ms=round((self.panel_rate_s - (now - self._panel_at)) * 1000))
                return
            self._panel_at = now
            self._panel_rev += 1
            self.app_panel = {"title": request["title"], "lines": list(request["lines"]), "rev": self._panel_rev}
            await self._ok(ws, id_, rev=self._panel_rev)

    # The lamp's own words for a call with no answer of the app's (lamp_msgs::AppCalled::LAMP_WORDS).
    LAMP_WORDS = ("timeout", "too_long", "busy", "private", "stopped", "unknown tool", "not running")

    async def _app_answer(self, ws, request: dict) -> None:
        """`app.answer`, as lamp-control's app_calls.rs takes it: refused `off` with app tools off; the lamp's own words
        refused; a result over 2,048 bytes or an error over 200 characters ends the call as `too_long`; `taken` once,
        for the call in flight."""
        id_ = request["id"]
        if not self.app_tools:
            await self._refuse(ws, id_, "off", "app tools are off on this lamp")
            return
        error = request.get("error")
        if error is not None and (error == "" or any(unicodedata.category(c) == "Cc" for c in error)):
            await self._refuse(ws, id_, "bad_request", "app.answer takes call and one of result (an object) or error (one line)")
            return
        if error in self.LAMP_WORDS:
            await self._refuse(ws, id_, "bad_request", "error: the app's own words, never one of the lamp's")
            return
        if error is not None:
            end = {"error": "too_long" if len(error) > 200 else error}
        else:
            result = request["result"]
            end = {"error": "too_long"} if len(json.dumps(result, separators=(",", ":"))) > 2048 else {"result": result}
        taken = self.app_calls.pop(request["call"], None) is not None
        if taken:
            self.app_answers[request["call"]] = end
        await self._ok(ws, id_, taken=taken)

    async def call_tool(self, name: str, args: dict[str, Any] | None = None, *, call: str | None = None) -> str:
        """The voice's model calls the app's tool `name`: each app connection is told `app.call` with a call id (the
        lamp's `app-<boot>-<request>-<n>` shape), the name and `args`. Returns the call's id; its end is in
        `app_answers` once the app answers."""
        if not self.app_tools:
            raise RuntimeError("call_tool: FakeLamp(app_tools=True) first")
        self._call_n += 1
        call = call or f"app-1-{self._call_n}-1"
        self.app_calls[call] = {"name": name, "args": dict(args or {})}
        frame = json.dumps({"ev": "app.call", "call": call, "name": name, "args": dict(args or {})})
        for ws in [ws for ws in list(self._connections) if id(ws) in self._app_ws]:
            await ws.send(frame)
        return call

    async def stop_call(self, call: str, why: str = "timeout") -> None:
        """The lamp stops waiting for `call` (its 4.5 s): the voice is told `why`, the app `app.call.stopped`, and a
        later answer is not taken."""
        if self.app_calls.pop(call, None) is not None:
            self.app_answers[call] = {"error": why}
        frame = json.dumps({"ev": "app.call.stopped", "call": call, "why": why})
        for ws in [ws for ws in list(self._connections) if id(ws) in self._app_ws]:
            await ws.send(frame)

    async def _app_memory(self, ws, request: dict) -> None:
        """`apps.remember` and `apps.context`, as lamp-control answers them: nothing while the lamp is private, a
        fact's words at most 280 characters (the lamp tidies them first; this fake only strips them) and three facts
        a minute; a context line at most 120 characters for 1 ms to 10 minutes and one a second, an empty line with no
        time its clear."""
        op, id_ = request["op"], request["id"]
        if op == "apps.context":
            line, for_ms = request.get("line"), request.get("for_ms")
            # A clear (an empty line, no time) is never rated and never refused while private.
            if line == "" and for_ms is None:
                self.app_context = None
                await self._ok(ws, id_)
                return
            if not isinstance(line, str) or not line or len(line) > 120 or not (_whole(for_ms) and 1 <= for_ms <= 600_000):
                await self._refuse(ws, id_, "bad_request", "a line of 1 to 120 characters for 1 to 600000 ms; a clear has no for_ms")
                return
            if self.state["lamp"]["private"]:
                await self._refuse(ws, id_, "private", "Lamp is private")
                return
            # One line a second an app; only a line that was set counts.
            now = self.clock()
            if self._context_at is not None and now - self._context_at < 1:
                await self._refuse(ws, id_, "rate", "one line a second", retry_ms=max(1, round((1 - (now - self._context_at)) * 1000)))
                return
            self._context_at = now
            self.app_context = {"line": line, "for_ms": for_ms}
            await self._ok(ws, id_)
            return
        if self.state["lamp"]["private"]:
            await self._refuse(ws, id_, "private", "Lamp is private")
            return
        text = " ".join(str(request.get("text", "")).split())
        if not text or len(text) > 280:
            await self._refuse(ws, id_, "bad_request", "text: 1 to 280 characters once tidied")
            return
        now = self.clock()
        self._remembered_at = [at for at in self._remembered_at if now - at < 60]
        if len(self._remembered_at) >= 3:
            await self._refuse(ws, id_, "rate", "three facts a minute", retry_ms=max(1, round((60 - (now - self._remembered_at[0])) * 1000)))
            return
        self._remembered_at.append(now)
        self.app_facts.append(text)
        await self._ok(ws, id_, kept=True)

    async def _tell_apps(self, event: str, only_phrase: str | None = None, **fields: Any) -> None:
        frame = json.dumps({"ev": event, "at": _now(), **fields})
        for ws in list(self._connections):
            if id(ws) not in self._app_ws:
                continue
            if only_phrase is not None and only_phrase not in self.app_phrases.get(id(ws), []):
                continue
            await ws.send(frame)

    async def hear_phrase(self, phrase: str) -> None:
        """The person said `phrase`: each app connection that listens for it (`listen_for`) is told `phrase.heard`,
        the phrase only, never what was said."""
        await self._tell_apps("phrase.heard", only_phrase=phrase, phrase=phrase)

    async def trigger(self, trigger: str, phrase: str, turn: str = "turn-1") -> None:
        """A trigger of the app's manifest matched `phrase`: `app.trigger` with its name and a `turn` to `took`,
        whether or not the app ever called `listen_for`."""
        await self._tell_apps("app.trigger", trigger=trigger, phrase=phrase, turn=turn)

    async def set_app_setting(self, **changed: Any) -> None:
        """The owner changed settings in the app: the values are kept and the app is told `app.settings`, the keys
        that changed and every value now. (lamp-control checks a value against the manifest first: a bad one never
        gets here.)"""
        self.app_settings.update(changed)
        await self._tell_apps("app.settings", changed=sorted(changed), settings=dict(self.app_settings))

    async def stop_app(self, why: str = "the owner stopped the app") -> None:
        """The owner stops, removes or updates the app: no goodbye event, the connection closes with `why`."""
        for ws in [ws for ws in list(self._connections) if id(ws) in self._app_ws]:
            await ws.close(1000, why)

    async def _op(self, ws, client: str, request: dict) -> None:
        op, id_ = request["op"], request["id"]
        grants = self.clients[client]["grants"]
        # `speak` holds `volume` too, as lamp-control's `Grant::held_in` (#8610).
        missing = [g for g in self._needs(op, request) if g not in grants and not (g == "volume" and "speak" in grants)]
        if missing:
            await self._refuse(ws, id_, "no_grant", _not_granted(missing))
            return
        if self._refusals[op]:
            code, why, retry_ms = self._refusals[op].pop(0)
            await self._refuse(ws, id_, code, why, retry_ms)
            return
        if op in self.LEASE_OPS:
            held = [l for l, h in self.leases.items() if h["ws"] is ws and "body" in h["parts"]]
            if not held or (op == "joints" and request["lease"] not in held):
                await self._refuse(ws, id_, "no_lease", "take a body lease first")
                return
            # A lease a conversation suspended is still this computer's: the
            # door refuses the op as the suspension it is (session.rs), and
            # only a body op taken before the suspension is dropped by the
            # body, in its `done` (`fake.done(re, "dropped", ...)`).
            if all(self.leases[l].get("state") == "suspended" for l in held):
                await self._refuse(
                    ws,
                    id_,
                    "busy",
                    "suspended while someone talks to the lamp"
                    if op == "joints"
                    else "your lease on the body is suspended while someone talks to the lamp: it is yours again when they stop",
                )
                return
        if op in self.refuses:
            await self._refuse(ws, id_, "refused", self.refuses[op])
            return
        self.requests.append(request)
        self._asker[id_] = ws
        if op in schema.app_ops():
            await self._app_op(ws, request)
        elif op == "subscribe":
            self.subscribed[id(ws)].update(request["events"])
            await self._ok(ws, id_)
        elif op == "unsubscribe":
            self.subscribed[id(ws)].difference_update(request["events"])
            await self._ok(ws, id_)
        elif op == "get":
            # As lamp-control's session.rs answers `get`: the states under `state`, each by the name asked (`lamp`, not
            # `lamp.changed`'s `lamp_state`) (harness-reviewer's lamp run on 75c9, 28 Oct).
            await self._ok(ws, id_, state={k: self.light_state() if k == "light" else self.state.get(k) for k in request["state"]})
        elif op == "lease.take":
            if any(set(request["parts"]) & set(h["parts"]) for h in self.leases.values()):
                await self._refuse(ws, id_, "busy", "another client holds it")
                return
            lease = f"l_{self._next_lease}"
            self._next_lease += 1
            self.leases[lease] = {"ws": ws, "parts": request["parts"]}
            await self._ok(ws, id_, lease=lease, until=_now())
        elif op == "lease.renew":
            if request["lease"] not in self.leases:
                await self._refuse(ws, id_, "lease_lost", "that lease has ended")
                return
            await self._ok(ws, id_, lease=request["lease"], until=_now())
        elif op == "lease.release":
            self.leases.pop(request["lease"], None)
            await self._ok(ws, id_)
            self._unfollow(request["lease"])
        elif op == "stop":
            # The holder's stop ends its following, as any of its actions,
            # and its microphone stream, with no event.
            self.stop_following(ws)
            self._stop_listening(ws)
            # `stop` ends this connection's speaker stream too, with no event.
            if self.speaker is not None and self.speaker["ws"] is ws:
                self.speaker["task"].cancel()
                self.speaker = None
            await self._ok(ws, id_)
        elif op == "play":
            # As lamp-control: one of this computer's pushed skills' moves,
            # sent as a `move` is (the body takes it; with motion_done a `done` follows).
            name, skill = request["name"], request.get("skill")
            mine = {n: s.get("moves", {}) for n, s in sorted(self.pushed.items()) if s["client"] == client}
            if skill is not None:
                if not mine.get(skill):
                    why = f"no skill {skill} of yours has recorded moves"
                elif name not in mine[skill]:
                    why = f"no move {name} in your skill {skill}"
                else:
                    why = None
            else:
                have = [n for n, moves in mine.items() if name in moves]
                why = (
                    f"no move {name} in your pushed skills: skill.push one with moves/{name}.json" if not have
                    else f"the move {name} is in more than one of your skills ({', '.join(have)}): say which with skill"
                    if len(have) > 1 else None
                )
            if why:
                self.requests.remove(request)
                await self._refuse(ws, id_, "refused", why)
                return
            await self._ok(ws, id_, to="body")
            # Sent as a move: with motion_done its `done` follows.
            if self.motion_done and self.auto_done:
                await self.done(id_)
        elif op in ("gesture", "move"):
            # As lamp-control routes them: the body takes them; with
            # motion_done a `done` follows once the body says it ended
            # (`finished`, or `dropped`/`cut_short` with the body's why).
            await self._ok(ws, id_, to="body")
            if self.motion_done and self.auto_done:
                await self.done(id_)
        elif op == "light" and ("pixels" in request or "rgb" in request):
            # A computer's own colours (the ring, pixel by pixel), as
            # lamp-control's parts.rs: to the ring, each pixel at the brightness.
            given = request.get("pixels") or [request["rgb"]] * 32
            if len(given) != 32:
                self.requests.remove(request)
                await self._refuse(ws, id_, "bad_request", "pixels: 32 of them, one per pixel of the ring")
                return
            self._show(request, list(given))
            await self._ok(ws, id_, to="ring", pixels=len(given))
        elif op == "light":
            # As lamp-control's parts.rs: the pattern checked first, then to the
            # ring, which keeps its own one-pulse-a-minute (not said back).
            least, why = PATTERN_LEAST_LEVEL.get(request.get("pattern"), (1, ""))
            if request["level"] < least:
                self.requests.remove(request)
                await self._refuse(ws, id_, "refused", why)
                return
            if request.get("pattern") == "pulse":
                now = self.clock()
                if now - self._pulsed.get(client, -PULSE_GAP_S) < PULSE_GAP_S:
                    # The ring shows it without its pulse (ring_light.rs's
                    # start_moving starts it "as already played"): its colour
                    # and level steady, the old light replaced.
                    self.pulses_dropped.append((client, request))
                else:
                    self._pulsed[client] = now
                    self.pulses_played.append((client, request))
            self._show(request)
            await self._ok(ws, id_, to="ring")
        elif op == "express":
            # As lamp-control's feelings.rs: the feelings skill's three, its
            # move to the body (smaller below strength 0.5) and its light; with
            # motion_done its move's `done` follows (none when no move was
            # sent). The fake always shows the light.
            if request["feeling"] not in FEELING_MOVES:
                await self._refuse(ws, id_, "bad_request", "feeling: one of glad, lively, low")
                return
            move = _feeling_move(request)
            await self._ok(ws, id_, to="body", move=move, light=True)
            if move is not None and self.motion_done and self.auto_done:
                await self.done(id_)
        elif op == "look":
            # As lamp-control with --lease-socket (parts.rs `look`): `name`
            # isn't routed (nor `face`, with `face_look=False`); `hand` is
            # followed until a stop, another look or the lease ends, so no
            # `done` follows it; the body takes the rest, and its `done` says
            # where the head got to. A `face` is one turn toward `self.face`,
            # or dropped, "no face in view", when none is set.
            if isinstance(request["at"], str) and request["at"] in LOOK_WAITS:
                await self._refuse(ws, id_, "refused", LOOK_WAITS[request["at"]])
                return
            if request["at"] == "face" and not self.face_look:
                await self._refuse(ws, id_, "refused", LOOK_FACE_OLD)
                return
            # Another look ends a following. At `hand`, the body follows the
            # hand, waiting while it's gone; `follows_hand=False` is a
            # lamp-control from before #4183, which takes the look without
            # saying it follows.
            self.stop_following(ws)
            if request["at"] == "hand" and not self.follows_hand:
                await self._ok(ws, id_)
                return
            if request["at"] == "hand":
                lease = next(l for l, h in self.leases.items() if h["ws"] is ws and "body" in h["parts"])
                self.following[id(ws)] = (ws, lease)
                await self._ok(ws, id_, to="body", follow="hand")
                return
            if request["at"] == "face":
                if self.face is None:
                    await self._look_done(ws, id_, 0.0, 0.0, drop=NO_FACE_IN_VIEW)
                else:
                    await self._look_done(ws, id_, self.face["yaw"], self.face["pitch"])
                return
            at = request["at"] if isinstance(request["at"], dict) else {"yaw": 0.0, "pitch": 0.0}
            await self._look_done(ws, id_, at["yaw"], at["pitch"])
        elif op == "joints":
            # As lamp-control (parts.rs `joints`): roll, shoulder and elbow
            # wait for the body's goal stream; yaw and pitch go to the body as
            # the holder's look, a joint not named staying where `get` `body`
            # says it is, so its `done` follows as a look's does, and taking it
            # ends a hand-follow as any look does.
            targets = request["targets"]
            if any(joint in targets for joint in ("roll", "shoulder", "elbow")):
                self.requests.remove(request)
                await self._refuse(ws, id_, "refused", JOINTS_WAIT)
                return
            now = self.state["body"]["joints"]
            yaw, pitch = targets.get("yaw", now["yaw"]["deg"]), targets.get("pitch", now["pitch"]["deg"])
            if yaw is None or pitch is None:
                # The door's words when the body hasn't said where it is.
                self.requests.remove(request)
                await self._refuse(ws, id_, "refused", JOINTS_UNKNOWN)
                return
            self.stop_following(ws)
            await self._look_done(ws, id_, yaw, pitch)
        elif op == "volume":
            # As lamp-control through lamp-actions' app calls: a level, the
            # voice's 20-point step within its floor of 10 and ceiling of 100,
            # or a mute that an unmute takes back. The answer is the level it
            # left, and `volume.changed` follows when it changed.
            level = self.state["volume"]["level"]
            if request.get("to") is not None:
                level_next = request["to"]
            elif request.get("step") == "up":
                level_next = min(100, level + 20)
            elif request.get("step") == "down":
                level_next = 0 if level == 0 else max(10, level - 20)
            elif request.get("mute") is True:
                if level > 0:
                    self._before_mute = level
                level_next = 0
            else:
                level_next = level if level > 0 else self._before_mute
            await self.set_volume(level_next)
            await self._ok(ws, id_, **self.state["volume"])
        elif op == "skill.push":
            await self._push(ws, client, id_, request)
        elif op == "skill.list":
            await self._ok(ws, id_, skills=[{k: v for k, v in s.items() if k not in ("client", "moves")} for s in self.pushed.values() if s["client"] == client])
        elif op == "skill.remove":
            kept = self.pushed.get(request["name"])
            if not kept or kept["client"] != client:
                await self._refuse(ws, id_, "refused", "not one of this computer's pushed skills")
                return
            del self.pushed[request["name"]]
            await self._ok(ws, id_)
        elif op in ("app.push", "app.list", "app.remove"):
            await self._app_pushed_op(ws, client, id_, request)
        elif op.startswith("notes."):
            await self._notes(ws, client, request)
        elif op == "sound.upload":
            await self._upload(ws, client, request)
        elif op == "sound.list":
            await self._ok(ws, id_, sounds=[_clip(n, b) for n, b in sorted(self.clips[client].items())])
        elif op == "sound.remove":
            if self.clips[client].pop(request["name"], None) is None:
                await self._refuse(ws, id_, "refused", f"no clip named {request['name']} on this lamp for this computer")
                return
            await self._ok(ws, id_, removed=request["name"])
        elif op in ("say", "sound"):
            # As lamp-control: the voice takes it (a sound is its hum or one
            # of the computer's clips), and its `done` follows.
            if op == "sound" and request["name"] != "hum" and request["name"] not in self.clips[client]:
                self.requests.remove(request)
                await self._refuse(
                    ws, id_, "refused", f"no clip named {request['name']} on this lamp for this computer: sound.upload it first"
                )
                return
            await self._ok(ws, id_, to="voice")
            if self.auto_done:
                await self.done(id_)
        elif op == "camera.snapshot":
            # A picture with no camera behind it: the smallest whole JPEG.
            await self._ok(ws, id_, jpeg=base64.b64encode(self.picture).decode(), bytes=len(self.picture), age_ms=0)
        elif op == "camera.stream":
            if request["on"]:
                fps = request.get("fps", 2)
                await self._ok(ws, id_, stream="on", fps=fps, fps_now=None)
                frame = {"ev": "camera.frame", "jpeg": base64.b64encode(self.picture).decode(), "bytes": len(self.picture), "age_ms": 0, "fps_now": None}
                await ws.send(json.dumps(frame))
            else:
                await self._ok(ws, id_, stream="off")
        elif op == "turn.start":
            # As lamp-control: handed to the voice, kept as this computer's
            # turn until its `done`; finished at once with auto_done.
            self.turns[client] = id_
            await self._ok(ws, id_, to="voice")
            if self.auto_done:
                await self.done(id_)
        elif op == "turn.end":
            started = self.turns.pop(client, None)
            if started is None:
                self.requests.remove(request)
                await self._refuse(ws, id_, "busy", "not this computer's turn")
                return
            await self._ok(ws, id_, turn="ended", started=started)
            await self.done(started, "dropped", "dropped: ended by the computer")
        elif op == "agent.task":
            await self._agent_task(ws, client, request)
        elif op == "think.fast":
            # As lamp-tasks' think socket answers: the text is 1 to 8192 bytes, not only white space; the fake's
            # model answers with the question's own words after "fake model:".
            text = request.get("text", "")
            if not text.strip() or len(text.encode()) > 8192 or len((request.get("system") or "").encode()) > 4096:
                await self._refuse(ws, id_, "bad_request", "text: 1 to 8192 bytes, not only white space")
            else:
                await self._ok(ws, id_, text=f"fake model: {text}")
        elif op == "listen.set":
            # As lamp-control: false holds this computer's mute (again,
            # nothing new); true lifts it, or says nothing was held.
            if not request["on"]:
                self.mutes.setdefault(client, (ws, id_))
                await self._ok(ws, id_, mute="held")
            else:
                await self._ok(ws, id_, mute="lifted" if self.mutes.pop(client, None) else "nothing_held")
        elif op == "microphone.stream":
            # As lamp-control's microphone.rs: on again replaces it, off ends
            # it with no event, and none while the lamp is private.
            self._stop_listening(ws)
            if not request["on"]:
                await self._ok(ws, id_, stream="off")
            elif self.state["lamp"]["private"]:
                await self._refuse(ws, id_, "private", "the lamp is private")
            elif self.state["presence"]["count"] > 1:
                await self._refuse(ws, id_, "refused", SOMEONE_ELSE)
            else:
                await self._ok(
                    ws, id_, stream="on", sample_rate=AUDIO_RATE, channels=1, format="s16le",
                    block_ms=int(AUDIO_EVERY_S * 1000), source="mic1",
                )
                self.listening[id(ws)] = asyncio.ensure_future(self._listen(ws))
        elif op == "pose":
            # As lamp-control's pose: a JPEG of the computer's own, never
            # while private; the fake runs no model and answers `self.pose`.
            # `refuse_next("pose", "preparing", ..., 2000)` and the like stand
            # for the lamp's NPU states.
            try:
                picture = base64.b64decode(request.get("jpeg", ""), validate=True)
            except ValueError:
                picture = b""
            if self.state["lamp"]["private"]:
                self.requests.remove(request)
                await self._refuse(ws, id_, "private", "the lamp is private")
            elif not picture.startswith(b"\xff\xd8"):
                self.requests.remove(request)
                await self._refuse(ws, id_, "bad_request", "jpeg: not a JPEG")
            else:
                width, height = self.pose_size
                await self._ok(
                    ws, id_, pose=self.pose, width=width, height=height, model=self.pose_model,
                    ms={"decode": 0.0, "npu": 0.0, "post": 0.0, "total": 0.0},
                )
        elif op == "speaker.stream":
            await self._speaker_stream(ws, client, id_, request)
        else:
            await self._ok(ws, id_)
            if op == "play" and self.auto_done:
                await self.done(id_)

    async def _ros_switch(self, ws: ServerConnection, client: str, id_: int | None) -> None:
        """"ros" (docs/ros-door.md): refused `bad_request` with no id, `off` with the layer off,
        `no_grant` without "bus" (either socket: an app's `self.clients[client]["grants"]` is its
        manifest's, exactly as a pairing's is). Taken, this connection speaks only Foxglove frames
        from here, proxied to `self.ros_bridge` (never reimplemented): no door op is answered on
        it again, no door event sent on it again, as the spec requires."""
        if id_ is None:
            await self._refuse(ws, None, "bad_request", "ros: an id")
            return
        grants = self.clients[client]["grants"]
        if "bus" not in grants:  # as lamp-control's gate: no_hello, then no_grant, then off
            await self._refuse(ws, id_, "no_grant", _not_granted(["bus"]))
            return
        if not self.ros_on or self.ros_bridge is None:
            await self._refuse(ws, id_, "off", "the ros layer is off")
            return
        if self._refusals["ros"]:  # a test's refuse_next("ros", ...), e.g. "rate" for the cap of ros connections held
            code, why, retry_ms = self._refusals["ros"].pop(0)
            await self._refuse(ws, id_, code, why, retry_ms)
            return
        # bridge.lock (RLock): channels/services are mutated by the bridge's own threads (a
        # connection's advertise forwarding, FakeBody/FakeAgent setup); reading them unlocked
        # raced "dictionary changed size during iteration" about 2 times in 40 opening a second
        # ros connection on one pairing (eighth's T14 find) — the exception killed this task
        # before it ever sent the "ros" ok, so the client's hello just timed out.
        with self.ros_bridge.lock:
            hidden_channels = {
                cid for cid, channel in self.ros_bridge.channels.items()
                if not _ros_listed(ROS_TOPIC_GRANTS, channel["topic"], grants, client)
            }
            hidden_services = {
                sid for sid, service in self.ros_bridge.services.items()
                if not _ros_listed(ROS_SERVICE_GRANTS, service["name"], grants)
            }
        await self._ok(
            ws, id_,
            ros={
                "protocol": ROS_SUBPROTOCOL,
                "grants": sorted(grants),
                # ros_door.rs:36-56, Rust is truth (eighth's doc-vs-code, 15:11): no topics/services
                # counts here, and connections is PER_PEER_MAX (server.rs:123), not 4.
                "caps": {"protocol": ROS_SUBPROTOCOL, "connections": 16, "subscriptions": 64, "queued_max_bytes": 8 << 20, "ping_every_s": 20, "quiet_max_s": 120, "write_stall_s": 10},
            },
        )
        await self._ros_proxy(ws, client, grants, hidden_channels, hidden_services)

    async def _ros_proxy(
        self, ws: ServerConnection, client: str, grants: list[str], hidden_channels: set[int], hidden_services: set[int]
    ) -> None:
        """Frame for frame, both ways, between `ws` and a fresh connection of our own to
        `self.ros_bridge` (a real, separate WebSocket server, sync/threaded as the kit's own):
        what a client sees past "ros" is exactly what that bridge's own tests are checked
        against, except `hidden_channels`/`hidden_services` (this connection's own grants, T16):
        never advertised to it (`_ros_pump`, the bridge->client direction) and never
        subscribable/callable even by a channel id guessed outright (`_ros_namespace`, the
        client->bridge direction). Ends, and lets `_serve`'s loop end with it, when either side
        closes."""
        async with ros_connect(
            f"ws://127.0.0.1:{self.ros_bridge.port}", subprotocols=[ROS_SUBPROTOCOL], max_size=16 * 1024 * 1024
        ) as inner:
            self._ros_mode[id(ws)] = inner
            pump = asyncio.ensure_future(self._ros_pump(inner, ws, client, grants, hidden_channels, hidden_services))
            refused: set[int] = set()  # channel ids this client advertised outside its namespace
            commands: dict[int, str] = {}  # channel id -> the command topic it was advertised as
            try:
                async for frame in ws:
                    frame = await self._ros_namespace(ws, client, frame, refused, commands, grants, hidden_channels, hidden_services)
                    if frame is None:
                        continue
                    with contextlib.suppress(ConnectionClosed):
                        await inner.send(frame)
            finally:
                pump.cancel()
                self._ros_unadvertised([key for key in self._ros_ads if key[0] == id(ws)])
                with contextlib.suppress(Exception):
                    await pump
                self._ros_mode.pop(id(ws), None)

    async def _ros_namespace(
        self,
        ws: ServerConnection,
        client: str,
        frame: Any,
        refused: set[int],
        commands: dict[int, str],
        grants: list[str],
        hidden_channels: set[int],
        hidden_services: set[int],
    ) -> Any:
        """docs/ros-door.md, "Writing": a client may advertise and publish only in its own namespace,
        `app/<client id>/...` or `demo/...` (tokens `[a-z][a-z0-9_]{0,31}` joined by `/`, 96 bytes at most), plus
        the one command topic, `light/request` (`ROS_COMMAND_TOPICS`), reached under its own name, not a
        namespace, and only with its own grant (`ROS_COMMAND_GRANTS`). A channel outside both, or a command
        topic without its grant, is not advertised on: the client gets a `status` frame (level error) naming
        the rule, and what it publishes on that channel is dropped, as the lamp does. A command topic's
        channel is tracked in `commands` instead: never forwarded to the bridge (it is not put on the bus) and
        never refused here; its own publish is turned into a claim by `_ros_light_claim` below. A `subscribe`
        naming a channel in `hidden_channels` (this connection's own grants: T16) is answered as the bridge
        answers one it has never heard of, "subscribe to unknown channel N" — not refused, unknown, as if it
        were not there, even reached by a channel id guessed outright, never offered. The connection stays
        either way. A binary Service Call Request for an id in `hidden_services` is answered as the door answers
        a service it does not list, `serviceCallFailure` "there is no such service"
        (crates/control/src/ros/session.rs), and not passed on. Returns the frame to pass on, or None."""
        if isinstance(frame, bytes):
            if len(frame) >= 13 and frame[0] == 2:
                service = int.from_bytes(frame[1:5], "little")
                if service in hidden_services:
                    with contextlib.suppress(ConnectionClosed):
                        await ws.send(json.dumps({
                            "op": "serviceCallFailure", "serviceId": service,
                            "callId": int.from_bytes(frame[5:9], "little"), "message": "there is no such service",
                        }))
                    return None
            if len(frame) >= 5 and frame[0] == 1:
                channel = int.from_bytes(frame[1:5], "little")
                if channel in refused:
                    return None  # a clientPublish on a refused channel
                if commands.get(channel) == "light/request":
                    await self._ros_light_claim(ws, frame[5:])
                    return None
                topic = self._ros_ads.get((id(ws), channel))
                if topic is not None and len(frame) - 5 > ROS_PUBLISH_MOST:
                    with contextlib.suppress(ConnectionClosed):
                        await ws.send(json.dumps({
                            "op": "status", "level": 2,
                            # The door's own words (publish.rs, Refused::TooBig), naming no topic.
                            "message": f"a message of {len(frame) - 5} bytes: {ROS_PUBLISH_MOST} at most",
                        }))
                    return None
            return frame
        try:
            message = json.loads(frame)
        except ValueError:
            return frame
        if not isinstance(message, dict):
            return frame
        if message.get("op") == "subscribe":
            kept_subs, hidden_subs = [], []
            for each in message.get("subscriptions", []):
                channel = each.get("channelId") if isinstance(each, dict) else None
                (hidden_subs if channel in hidden_channels else kept_subs).append(each)
            for each in hidden_subs:
                with contextlib.suppress(ConnectionClosed):
                    await ws.send(json.dumps({
                        "op": "status", "level": 2,
                        "message": f"subscribe to unknown channel {each.get('channelId')}",
                    }))
            if not kept_subs:
                return None
            return json.dumps({**message, "subscriptions": kept_subs})
        if message.get("op") == "unadvertise":
            self._ros_unadvertised([(id(ws), cid) for cid in message.get("channelIds", []) if isinstance(cid, int)])
            return frame
        if message.get("op") != "advertise":
            return frame
        allowed = re.compile(rf"^(app/{re.escape(client)}|demo)(/[a-z][a-z0-9_]{{0,31}})+$")
        kept = []
        for channel in message.get("channels", []):
            topic = channel.get("topic") if isinstance(channel, dict) else None
            cid = channel.get("id") if isinstance(channel, dict) else None
            if topic in ROS_COMMAND_TOPICS:
                if ROS_COMMAND_GRANTS.get(topic, "") in ("", *grants):
                    if isinstance(cid, int):
                        commands[cid] = topic
                    continue  # neither kept (forwarded) nor refused: the bridge never hears of it
                # No grant for this command topic: falls through to the same refusal as a name
                # outside the namespace — it is reached no other way either.
            elif not self.ros_namespace:
                kept.append(channel)
                continue
            elif isinstance(topic, str) and len(topic.encode()) <= 96 and allowed.match(topic):
                if isinstance(cid, int):
                    self._ros_advertised((id(ws), cid), channel)
                kept.append(channel)
                continue
            if isinstance(cid, int):
                refused.add(cid)
            with contextlib.suppress(ConnectionClosed):
                await ws.send(json.dumps({
                    "op": "status", "level": 2,
                    "message": f"{topic}: a client may publish only under app/{client}/ or demo/ (names a-z, 0-9 and _, 96 bytes at most)",
                }))
        if not kept:
            return None
        return json.dumps({**message, "channels": kept})

    def _ros_advertised(self, key: tuple[int, int], channel: dict[str, Any]) -> None:
        """A demo/ or app/ topic is listed from its advertise, before any message: kind as the bus has it, else as
        this first advertiser says (none said: event), schemaName ros/Json whatever the client names. One the
        bridge will refuse (the other kind than declared) is left to it to say."""
        bridge = self.ros_bridge
        with bridge.lock:
            if key in self._ros_ads or bridge._kind_refused({**channel, "id": key[1]}) is not None:
                return
            self._ros_ads[key] = topic = channel["topic"]
            if not any(each["topic"] == topic for each in bridge.channels.values()):
                bridge.add_topic(topic, "ros/Json", kind=bridge._kind_of(channel))

    def _ros_unadvertised(self, keys: list[tuple[int, int]]) -> None:
        """Those channels are advertised no more. A topic with no advertiser left goes, unless it is latest and
        has a value kept (that stays until the lamp restarts; the fake models no expiry)."""
        bridge = self.ros_bridge
        with bridge.lock:
            for topic in {self._ros_ads.pop(key) for key in keys if key in self._ros_ads}:
                if topic in self._ros_ads.values():
                    continue
                if bridge._declared(topic) == "latest" and topic in bridge.kept:
                    continue
                bridge.kept.pop(topic, None)
                bridge.remove_topic(topic)

    async def _ros_light_claim(self, ws: ServerConnection, payload: bytes) -> None:
        """`light/request`'s publish (docs/ros-door.md "One command topic"): `{"claim": {"source",
        "priority", "clock_id", "until_us"}, "light": {...}, "pattern"?}`, turned into the fake's own
        light op/claim, never just recorded. `for_ms` is `until_us` minus now, at most 30000; an
        `until_us` already past or `light.on` false gives it back (no claim shown). A refusal (private, asleep, the
        pattern's own least level) is a `status` frame; the connection stays. What shows, claimed or
        given back, is visible through `light/drawn`, as the door's own light is. Not modelled here:
        quiet hours and the claim's own rate limit (the fake has neither today)."""
        try:
            request = json.loads(payload)
        except ValueError:
            return
        if not isinstance(request, dict):
            return
        claim, light = request.get("claim") or {}, request.get("light")
        pattern = request.get("pattern")

        async def refuse(why: str) -> None:
            with contextlib.suppress(ConnectionClosed):
                await ws.send(json.dumps({"op": "status", "level": 2, "message": f"light/request: {why}"}))

        if not isinstance(claim, dict) or not isinstance(light, dict):
            await refuse("claim and light are objects")
            return
        until_us = claim.get("until_us", 0)
        now_us = int(self.clock() * 1_000_000)
        if not isinstance(until_us, (int, float)) or until_us <= now_us or light.get("on") is False:
            # Given back, as the door's claim_to_light does for a claim past its time or an off
            # light (never a dark ring), before any refusal: the ring shows the person's own light.
            base = dict(self.state.get("light") or {})
            self.ros_bridge.emit("light/drawn", base, keep=True)
            return
        if self.state["lamp"]["private"]:
            await refuse("the lamp is private")
            return
        if self.state["lamp"]["asleep"]:
            await refuse("the lamp is asleep")
            return
        least, why = PATTERN_LEAST_LEVEL.get(pattern, (1, ""))
        if light.get("level", least) < least:
            await refuse(why)
            return
        # for_ms (until_us minus now, at most 30000 per the spec): this fake does not schedule the
        # claim's own expiry or give-back, only what light/drawn shows while it is asked for.
        shown = {**light, "pattern": pattern} if pattern else dict(light)
        self.ros_bridge.emit("light/drawn", shown, keep=True)

    async def _ros_pump(
        self, inner: Any, ws: ServerConnection, client: str, grants: list[str], hidden_channels: set[int], hidden_services: set[int]
    ) -> None:
        async for frame in inner:
            frame = self._ros_hide(frame, client, grants, hidden_channels, hidden_services)
            if frame is None:
                continue
            with contextlib.suppress(ConnectionClosed):
                await ws.send(frame)
        # The bridge behind went away (a restart, `drop_clients`): the client's connection ends with it, as a
        # lamp's door would end it, so a program that ran on blind learns it.
        with contextlib.suppress(Exception):
            await ws.close()

    @staticmethod
    def _ros_hide(frame: Any, client: str, grants: list[str], hidden_channels: set[int], hidden_services: set[int]) -> Any:
        """The bridge->client direction's half of T16: a channel or service this connection's own
        grants don't reach is never advertised to it, so it is never offered in the first place
        (docs/ros-door.md, "Grants": "not listed"). A list with nothing left is still sent, empty, as the door
        sends both. Message Data and Service Call Response
        binary frames carry only a subscription/call id the client itself chose (never the bare
        channel/service id), so they need no filtering here. Hiding a name from the lists does not stop a client
        guessing its id: `_ros_namespace` refuses a subscribe or a service call that names a hidden one."""
        if not isinstance(frame, str):
            return frame
        try:
            message = json.loads(frame)
        except ValueError:
            return frame
        if not isinstance(message, dict):
            return frame
        if message.get("op") == "unadvertise":
            told = [cid for cid in message.get("channelIds", []) if cid not in hidden_channels]
            return json.dumps({**message, "channelIds": told}) if told else None
        # By name, each time: a topic or service the bridge adds later is hidden as one it started with, and
        # its id joins the hidden set `_ros_namespace` refuses.
        for op, key, name, table, hidden, own in (
            ("advertise", "channels", "topic", ROS_TOPIC_GRANTS, hidden_channels, client),
            ("advertiseServices", "services", "name", ROS_SERVICE_GRANTS, hidden_services, None),
        ):
            if message.get("op") != op:
                continue
            kept = []
            for each in message.get(key, []):
                if _ros_listed(table, each.get(name), grants, own):
                    kept.append(each)
                    hidden.discard(each.get("id"))
                else:
                    hidden.add(each.get("id"))
            return json.dumps({**message, key: kept})
        return frame
