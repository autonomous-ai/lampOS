"""A fake pai-bridge: Mirror built and tested with no lamp.

On one port, as pai-bridge does on the lamp (~/lamp-tools/lamp-sdk/DESIGN.md), it serves Mirror's built page (dist/)
over HTTP and Foxglove's WebSocket protocol (subprotocol foxglove.websocket.v1, JSON payloads), with made-up data:

  body/joint_states   every joint sweeping (pai_msgs/JointState: radians from each servo's middle, count 2048), 12.5/s
  body/limits         the reference lamp's (lamp-75c9's) bounds and stand, every 10 s
  light/state         the ten colours in turn, a level from 3 to 5 (pai_msgs/Light), and light/drawn the same, as a
                      ring at rest draws the person's light (--no-drawn: a ring that never says what it drew)
  camera/jpeg         a test picture, 5 a second (foxglove.CompressedImage, a base64 JPEG)
  mic1/audio          a 440 Hz tone, and mic2/audio a 660 Hz one (its sequence its own, 1000 on): 20 ms blocks, 16 kHz
                      mono S16LE, sent as pai-bridge sends json+pcm: {"audio": <the header>, "pcm_b64": <the samples>};
                      mic2/sleep_audio is advertised and says nothing
  voice/heard, voice/said, voice/state   a short exchange every few seconds (pai_msgs/Speech, words coming then whole)
  voice/privacy       92 a second, as a real lamp says it (its `n` counts them)
  and a dozen more JSON topics (air/state, room/presence, ears/level, humans/faces/tracked, ...)

Services: dev/echo (answers with what it was sent), voice/say (says it on voice/said), body/mood, lamp/socket.
A message a page publishes goes to every subscriber of its topic, on a new channel if the topic is new; a topic that
is no topic name (an empty part, as in invalid//topic) is refused with a status, as pai-bridge refuses what the bus
will not take. As in pai-bridge, a camera frame's time in its message frame is its capture time; --camera-age makes
every capture that much older; --lamp-rates sends the camera as a real lamp does, 1.67 a second (about 5 KB each,
as always). --without TOPIC starts a bridge that never has that topic (a microphone gone), and
--without-service NAME one that never has that service. --refuse-subscribe TOPIC refuses the first two subscribes to
it with pai-bridge's words for a feed it cannot open ("TOPIC: ..."); --late-capacity TOPIC holds back the first
subscribe to it and says, --late-by seconds later (6 by default), pai-bridge's "256 subscriptions are held already,
the most", which names no subscription, as a refusal can come late. As pai-bridge does (sdk/bridge/src/origin.rs),
a browser page is taken only from the bridge's own address or this machine's loopback: another origin gets a 403;
--own-origin-only takes its own page's only, to show a page what a lamp's refusal looks like; --hold-page S, for its
first S seconds, refuses every browser's WebSocket and never answers a page request (a lamp whose page doesn't answer
a look at it), then is itself again.

  /usr/local/bin/python3.12 -m venv .venv && .venv/bin/pip install -r dev/requirements.txt
  npm run build && .venv/bin/python dev/fake_bridge.py [--port 8765] [--host 127.0.0.1]
  then open http://127.0.0.1:8765/
"""

from __future__ import annotations

import argparse
import asyncio
import base64
import ipaddress
import io
import json
import math
import random
import re
import struct
import time
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont
from websockets.asyncio.server import ServerConnection, serve
from websockets.datastructures import Headers
from websockets.exceptions import ConnectionClosed
from websockets.http11 import Request, Response

SUBPROTOCOL = "foxglove.websocket.v1"
DIST = Path(__file__).resolve().parent.parent / "dist"
TYPES = {
    ".html": "text/html; charset=utf-8",
    ".js": "text/javascript; charset=utf-8",
    ".css": "text/css; charset=utf-8",
    ".glb": "model/gltf-binary",
    ".svg": "image/svg+xml",
    ".json": "application/json",
    ".png": "image/png",
    ".jpg": "image/jpeg",
}

# The joints as the body names them (crates/body/src/bus_out.rs JOINTS), and the reference lamp's stood pose in counts
# (lamp-school body.ts STAND). The head's pitch is up with fewer counts.
NAMES = ["base_yaw", "shoulder", "elbow", "head_roll", "head_pitch"]
STAND = {"base_yaw": 2015, "shoulder": 2639, "elbow": 2570, "head_roll": 2044, "head_pitch": 1900}
WAY = {"base_yaw": 1, "shoulder": 1, "elbow": 1, "head_roll": 1, "head_pitch": -1}
DEG = 360 / 4096
COLOURS = ["warm", "yellow", "orange", "red", "pink", "purple", "blue", "cyan", "green", "white"]
TOPIC = re.compile(r"^[A-Za-z0-9_.-]+(/[A-Za-z0-9_.-]+)*$")
RATE = 16_000
BLOCK = RATE // 50  # 20 ms
EXCHANGES = [
    ("What's the weather like tomorrow?", "Tomorrow looks sunny, with a high of twenty-four degrees."),
    ("Can you make the light a bit warmer?", "Sure. Is that better?"),
    ("Remind me to stretch in an hour.", "Okay, I'll remind you to stretch at five past three."),
    ("Tell me a fun fact.", "Octopuses have three hearts, and two of them rest while they swim."),
]


HELD: dict[str, float] | None = None  # --pose: the joints held still instead of sweeping


def degrees_at(t: float) -> dict[str, float]:
    """Each joint's degrees from standing at `t` s: slow sweeps, each its own, inside what any lamp takes."""
    if HELD is not None:
        return HELD
    return {
        "head_pitch": 16 * math.sin(2 * math.pi * t / 5.0),
        "head_roll": 14 * math.sin(2 * math.pi * t / 7.0 + 1.0),
        "base_yaw": 35 * math.sin(2 * math.pi * t / 9.0),
        "shoulder": -18 + 18 * math.sin(2 * math.pi * t / 11.0),
        "elbow": 22 * math.sin(2 * math.pi * t / 6.0 + 0.5),
    }


def radians_at(t: float) -> list[float]:
    degrees = degrees_at(t)
    return [(STAND[n] + WAY[n] * degrees[n] / DEG - 2048) * 2 * math.pi / 4096 for n in NAMES]


class Client:
    """One page: what it subscribed to, the channels it publishes on, and its own queue of frames to send."""

    def __init__(self, ws: ServerConnection) -> None:
        self.ws = ws
        self.queue: asyncio.Queue[str | bytes] = asyncio.Queue(maxsize=2048)
        self.subs: dict[int, int] = {}  # subscription id -> channel id
        self.published: dict[int, str] = {}  # the page's channel id -> topic

    def put(self, item: str | bytes) -> None:
        try:
            self.queue.put_nowait(item)
        except asyncio.QueueFull:
            pass  # (a page that reads too slowly misses messages, as on the lamp)

    def send_json(self, message: dict) -> None:
        self.put(json.dumps(message))

    def deliver(self, channel: int, payload: bytes, stamp: int) -> None:
        for sub, at in list(self.subs.items()):
            if at == channel:
                self.put(struct.pack("<BIQ", 0x01, sub, stamp) + payload)

    async def write(self) -> None:
        while True:
            await self.ws.send(await self.queue.get())


class Bridge:
    def __init__(self, dist: Path, without: frozenset[str] = frozenset()) -> None:
        self.dist = dist
        self.without = without  # --without: topics this bridge never has
        self.channels: dict[int, dict] = {}
        self.by_topic: dict[str, int] = {}
        self.kept: dict[str, bytes] = {}
        self.clients: set[Client] = set()
        self.next_channel = 1
        self.started = time.monotonic()
        self.voice = "resting"
        self.colour = "warm"
        self.request = 100
        self.held_light: tuple[str, int] | None = None
        self.refuse_subscribe: dict[str, int] = {}  # --refuse-subscribe: topic -> refusals left
        self.late_capacity: dict[str, int] = {}  # --late-capacity: topic -> late refusals left
        self.late_by = 6.0
        self.own_origin_only = False  # --own-origin-only: no loopback page either, only its own
        self.hold_until = 0.0  # --hold-page: till then (monotonic), browsers' WebSockets refused, page requests held
        self.camera_age = 0.0
        self.drawn = True  # --no-drawn: light/drawn is not said (a page may still publish it)
        self.services = {
            1: "dev/echo",
            2: "voice/say",
            3: "body/mood",
            4: "lamp/socket",
        }
        # The names the bridge's crate gives its types: pai_msgs/. (A browser cannot ask a bridge for them while its
        # default is still the older ones, so Mirror takes both.)
        for topic, schema in [
            ("body/joint_states", "pai_msgs/JointState"), ("body/limits", "pai_msgs/BodyLimits"),
            ("light/state", "pai_msgs/Light"), ("light/drawn", "pai_msgs/Light"), ("camera/jpeg", "foxglove.CompressedImage"),
            ("mic1/audio", "pai_msgs/Audio"), ("mic2/audio", "pai_msgs/Audio"), ("mic2/sleep_audio", "pai_msgs/Audio"),
            ("voice/heard", "pai_msgs/Speech"), ("voice/said", "pai_msgs/Speech"), ("voice/state", "pai_msgs/VoiceState"),
            ("voice/privacy", "json"),
            ("air/state", "pai_msgs/Air"), ("room/presence", "json"), ("world/state", "json"), ("ears/level", "pai_msgs/Level"),
            ("humans/faces/tracked", "pai_msgs/Faces"), ("diagnostics", "pai_msgs/Diagnostic"),
            ("body/gesture", "pai_msgs/BodyGesture"), ("health/state", "json"), ("tasks/status", "json"),
            ("schedule/next", "json"), ("controls/state", "pai_msgs/ControlsState"), ("ears/classes", "pai_msgs/SoundClasses"),
            ("lamp/did", "pai_msgs/LampDid"),
        ]:
            if topic not in without:
                self.channel(topic, schema)

    # ------------------------------------------------------------------ channels and messages

    def channel(self, topic: str, schema: str = "json") -> int:
        if topic in self.by_topic:
            return self.by_topic[topic]
        cid = self.next_channel
        self.next_channel += 1
        channel = {"id": cid, "topic": topic, "encoding": "json", "schemaName": schema, "schemaEncoding": "jsonschema", "schema": "{}"}
        self.channels[cid] = channel
        self.by_topic[topic] = cid
        for client in self.clients:
            client.send_json({"op": "advertise", "channels": [channel]})
        return cid

    def publish(self, topic: str, message: object, keep: bool = True, at_ns: int | None = None) -> None:
        """Out to every subscriber; `at_ns` is the time in its message frame (by default now, its sending time)."""
        if topic in self.without:
            return
        cid = self.channel(topic)
        payload = json.dumps(message, separators=(",", ":")).encode()
        if keep:
            self.kept[topic] = payload
        stamp = at_ns if at_ns is not None else time.time_ns()
        for client in self.clients:
            client.deliver(cid, payload, stamp)

    # ------------------------------------------------------------------ HTTP: the page's files

    async def process_request(self, connection: ServerConnection, request: Request) -> Response | None:
        holding = time.monotonic() < self.hold_until
        if request.headers.get("Upgrade", "").lower() == "websocket":
            browser = request.headers.get("Origin") is not None
            if (holding and browser) or not allowed(request.headers.get("Origin"), request.headers.get("Host", ""),
                                                    loopback=not self.own_origin_only):
                return connection.respond(403, "this bridge takes browser connections only from its own pages and local tools\n")
            return None
        if holding:  # a page that never answers: the browser lets go first
            await asyncio.sleep(3600)
            return connection.respond(503, "held\n")
        path = request.path.split("?", 1)[0]
        if path in ("", "/"):
            path = "/index.html"
        file = (self.dist / path.lstrip("/")).resolve()
        if self.dist.resolve() not in file.parents or not file.is_file():
            hint = "" if (self.dist / "index.html").is_file() else " (no dist/index.html: run npm run build first)"
            return connection.respond(404, f"not found: {path}{hint}\n")
        body = file.read_bytes()
        headers = Headers([("Content-Type", TYPES.get(file.suffix, "application/octet-stream")), ("Content-Length", str(len(body))),
                           ("Cache-Control", "no-cache")])
        return Response(200, "OK", headers, body)

    # ------------------------------------------------------------------ the protocol

    async def handle(self, ws: ServerConnection) -> None:
        client = Client(ws)
        self.clients.add(client)
        writer = asyncio.create_task(client.write())
        try:
            client.send_json({"op": "serverInfo", "name": "fake pai-bridge (Mirror dev/fake_bridge.py)", "capabilities": ["clientPublish", "services"],
                              "supportedEncodings": ["json"], "metadata": {}, "sessionId": str(time.time_ns())})
            client.send_json({"op": "advertise", "channels": list(self.channels.values())})
            side = {"encoding": "json", "schemaName": "json", "schemaEncoding": "jsonschema", "schema": "{}"}
            client.send_json({"op": "advertiseServices", "services": [
                {"id": sid, "name": name, "type": name, "request": side, "response": side} for sid, name in self.services.items()]})
            async for message in ws:
                if isinstance(message, str):
                    self.on_text(client, message)
                else:
                    self.on_binary(client, message)
        except ConnectionClosed:
            pass
        finally:
            self.clients.discard(client)
            writer.cancel()

    def on_text(self, client: Client, text: str) -> None:
        try:
            message = json.loads(text)
        except json.JSONDecodeError:
            client.send_json({"op": "status", "level": 2, "message": "that was not JSON"})
            return
        op = message.get("op")
        if op == "subscribe":
            for sub in message.get("subscriptions", []):
                sid, cid = int(sub["id"]), int(sub["channelId"])
                topic = self.channels.get(cid, {}).get("topic")
                if topic is None:
                    client.send_json({"op": "status", "level": 2, "message": f"there is no channel {cid}"})
                    continue
                if self.late_capacity.get(topic, 0) > 0:
                    self.late_capacity[topic] -= 1
                    asyncio.get_running_loop().call_later(
                        self.late_by, client.send_json, {"op": "status", "level": 2, "message": "256 subscriptions are held already, the most"})
                    continue
                if self.refuse_subscribe.get(topic, 0) > 0:
                    self.refuse_subscribe[topic] -= 1
                    client.send_json({"op": "status", "level": 2, "message": f"{topic}: the feed could not be opened"})
                    continue
                client.subs[sid] = cid
                if topic in self.kept:  # (the topic's kept value first, as the bridge does)
                    client.put(struct.pack("<BIQ", 0x01, sid, time.time_ns()) + self.kept[topic])
        elif op == "unsubscribe":
            for sid in message.get("subscriptionIds", []):
                client.subs.pop(int(sid), None)
        elif op == "advertise":
            for channel in message.get("channels", []):
                topic = str(channel["topic"])
                if not TOPIC.match(topic):
                    client.send_json({"op": "status", "level": 2, "message": f"{topic}: not a topic name"})
                    continue
                client.published[int(channel["id"])] = topic
                self.channel(topic, str(channel.get("schemaName") or "json"))
        elif op == "unadvertise":
            for cid in message.get("channelIds", []):
                client.published.pop(int(cid), None)

    def on_binary(self, client: Client, data: bytes) -> None:
        if not data:
            return
        if data[0] == 0x01 and len(data) >= 5:
            (cid,) = struct.unpack_from("<I", data, 1)
            topic = client.published.get(cid)
            if topic is None:
                client.send_json({"op": "status", "level": 1, "message": f"channel {cid} was not advertised"})
                return
            try:
                self.publish(topic, json.loads(data[5:]))
            except json.JSONDecodeError:
                client.send_json({"op": "status", "level": 2, "message": f"a message on {topic} that is not JSON"})
        elif data[0] == 0x02 and len(data) >= 13:
            sid, call, length = struct.unpack_from("<III", data, 1)
            encoding = data[13:13 + length].decode(errors="replace")
            name = self.services.get(sid)
            try:
                request = json.loads(data[13 + length:] or b"{}")
            except json.JSONDecodeError:
                request = None
            if name is None or request is None:
                why = "no such service" if name is None else "the request is not JSON"
                client.send_json({"op": "serviceCallFailure", "serviceId": sid, "callId": call, "message": why})
                return
            asyncio.get_running_loop().create_task(self.serve_call(client, sid, call, encoding, name, request))

    async def serve_call(self, client: Client, sid: int, call: int, encoding: str, name: str, request: object) -> None:
        if name == "dev/echo":
            reply: object = request
        elif name == "voice/say":
            text = str(request.get("text", "")) if isinstance(request, dict) else ""
            self.request += 1
            self.publish("voice/said", {"text": text, "finished": True, "locale": "en_GB", "request": self.request}, keep=False)
            await asyncio.sleep(0.3)
            reply = {"outcome": "spoken"}
        elif name == "body/mood":
            gesture = request.get("gesture", "nod") if isinstance(request, dict) else "nod"
            self.publish("body/gesture", {"gesture": gesture, "state": "begun"})
            reply = {"sent": True}
        else:
            reply = {"error": "no such socket"}
        label = encoding.encode()
        client.put(struct.pack("<BIII", 0x03, sid, call, len(label)) + label + json.dumps(reply).encode())

    # ------------------------------------------------------------------ the made-up lamp

    def t(self) -> float:
        return time.monotonic() - self.started

    def joints(self, _: int) -> None:
        t = self.t()
        now, soon = radians_at(t), radians_at(t + 0.001)
        self.publish("body/joint_states", {
            "name": NAMES, "position": [round(v, 6) for v in now], "velocity": [round((b - a) / 0.001, 5) for a, b in zip(now, soon)],
            "effort": [0.08, 0.21, 0.17, 0.03, 0.05], "commanded": [round(v, 6) for v in radians_at(t + 0.04)],
        })

    def limits(self, _: int) -> None:
        self.publish("body/limits", {"joints": [
            {"name": "base_yaw", "min": 820, "max": 3268, "home": 2015},
            {"name": "shoulder", "min": 1693, "max": 3017, "home": 2076, "folded": 2076, "stand": 2639},
            {"name": "elbow", "min": 1625, "max": 2948, "home": 2045, "folded": 2045, "stand": 2570},
            {"name": "head_roll", "min": 897, "max": 3153, "home": 2044},
            {"name": "head_pitch", "min": 1457, "max": 3029, "home": 1900},
        ], "speed": 1000.0, "acceleration": 2000.0, "heat_stop": 69, "stands": True})

    def light(self, n: int) -> None:
        if self.held_light:
            colour, level = self.held_light
            light = {"on": level > 0, "colour": colour, "level": max(1, level)}
        else:
            colour = COLOURS[(n // 5) % len(COLOURS)]  # (a new colour every 2.5 s, said every half second)
            light = {"on": True, "colour": colour, "level": 5 - (n // 5) % 3}
        self.colour = colour
        self.publish("light/state", light)
        if self.drawn:
            self.publish("light/drawn", light)

    def camera(self, n: int) -> None:
        picture = self.picture(n)
        stamp = picture["timestamp"]
        self.publish("camera/jpeg", picture, keep=False, at_ns=stamp["sec"] * 1_000_000_000 + stamp["nsec"])

    def picture(self, n: int) -> dict:
        width, height = 320, 240
        if not hasattr(self, "_ground"):
            ground = Image.new("RGB", (width, height))
            pen = ImageDraw.Draw(ground)
            for y in range(height):
                shade = int(18 + 40 * y / height)
                pen.line([(0, y), (width, y)], fill=(shade, shade + 6, shade + 22))
            for x in range(0, width, 40):
                pen.line([(x, 0), (x, height)], fill=(52, 60, 92))
            self._ground = ground
            self._font = ImageFont.load_default()
        image = self._ground.copy()
        pen = ImageDraw.Draw(image)
        t = self.t()
        x = width / 2 + (width / 2 - 40) * math.sin(t * 1.3)
        y = height / 2 + 50 * math.sin(t * 0.9 + 1)
        hue = [(255, 181, 71), (125, 211, 252), (74, 222, 128), (248, 113, 113)][(n // 15) % 4]
        pen.ellipse([x - 28, y - 28, x + 28, y + 28], fill=hue)
        pen.rectangle([0, 0, width, 22], fill=(8, 11, 22))
        pen.text((8, 5), f"fake camera  frame {n}  {time.strftime('%H:%M:%S')}", fill=(230, 235, 245), font=self._font)
        out = io.BytesIO()
        image.save(out, "JPEG", quality=72)
        stamp = time.time_ns() - int(self.camera_age * 1e9)
        return {"timestamp": {"sec": stamp // 1_000_000_000, "nsec": stamp % 1_000_000_000}, "frame_id": "camera",
                "data": base64.b64encode(out.getvalue()).decode(), "format": "jpeg"}

    def sound(self, n: int) -> None:
        for topic, hz, loud, first in (("mic1/audio", 440.0, 0.25, 0), ("mic2/audio", 660.0, 0.12, 1000)):
            start = n * BLOCK
            samples = [int(32767 * loud * math.sin(2 * math.pi * hz * (start + i) / RATE)) for i in range(BLOCK)]
            pcm = struct.pack(f"<{BLOCK}h", *samples)
            self.publish(topic, {"audio": {"sample_rate": RATE, "channels": 1, "sample_format": "S16LE", "sequence": first + n},
                                 "pcm_b64": base64.b64encode(pcm).decode()}, keep=False)

    def voice_state(self, state: str) -> None:
        self.voice = state
        self.publish("voice/state", {"state": state})

    async def talk(self) -> None:
        await asyncio.sleep(1.0)
        while True:
            for heard, said in EXCHANGES:
                self.request += 1
                self.voice_state("listening")
                words = heard.split()
                for k in range(1, len(words)):
                    self.publish("voice/heard", {"text": " ".join(words[:k]), "finished": False, "locale": "en_GB", "request": self.request}, keep=False)
                    await asyncio.sleep(0.22)
                self.publish("voice/heard", {"text": heard, "finished": True, "locale": "en_GB", "request": self.request}, keep=False)
                self.voice_state("thinking")
                await asyncio.sleep(0.8)
                self.voice_state("speaking")
                words = said.split()
                for k in range(2, len(words), 2):
                    self.publish("voice/said", {"text": " ".join(words[:k]), "finished": False, "locale": "en_GB", "request": self.request}, keep=False)
                    await asyncio.sleep(0.3)
                self.publish("voice/said", {"text": said, "finished": True, "locale": "en_GB", "request": self.request}, keep=False)
                await asyncio.sleep(0.6)
                self.voice_state("resting")
                await asyncio.sleep(4.0)

    def others(self) -> list[tuple[float, object]]:
        """A dozen more topics: each a period in seconds and what it says."""

        def air(n: int) -> None:
            t = self.t()
            self.publish("air/state", {"temperature_c": round(23.4 + 0.3 * math.sin(t / 30), 2), "humidity_pct": round(48 + 2 * math.sin(t / 40), 1),
                                       "co2_ppm": int(640 + 40 * math.sin(t / 20)), "sample": n})

        def presence(_: int) -> None:
            # As the reference says it (pai_msgs/RoomPresence, crates/msgs/src/presence.rs, lamp.testing): someone
            # at the desk 40 s of every minute, seen by face, then nobody, for how long.
            away = self.t() % 60 - 40
            self.publish("room/presence", {"someone": True, "nobody_s": 0, "by": "face"} if away < 0 else {"someone": False, "nobody_s": int(away)})

        def world(n: int) -> None:
            self.publish("world/state", {"person": {"present": True, "facing": n % 6 < 4, "distance_m": round(0.7 + 0.1 * math.sin(self.t() / 3), 2)},
                                         "voice": self.voice, "light": self.colour})

        def level(_: int) -> None:
            # As the reference says it (pai_msgs/RoomSound, crates/msgs/src/ears.rs): the last 100 ms against the
            # room's quiet, in dBFS, and whether the lamp's own voice is in it.
            self.publish("ears/level", {"level_db": round(-48 + 6 * random.random(), 1), "floor_db": -51.0,
                                        "own_voice": self.voice == "speaking"})

        def faces(_: int) -> None:
            x = 0.4 + 0.15 * math.sin(self.t() / 2)
            self.publish("humans/faces/tracked", {"faces": [{"id": "f12", "xmin": round(x, 3), "ymin": 0.3, "xmax": round(x + 0.18, 3), "ymax": 0.62,
                                                             "confidence": 0.94, "facing": True}]})

        def diagnostics(_: int) -> None:
            self.publish("diagnostics", {"name": "body", "level": "ok", "message": "5 joints, none warm",
                                         "values": [{"key": "hottest_c", "value": str(40 + int(self.t()) % 3)}]})

        def gesture(n: int) -> None:
            self.publish("body/gesture", {"gesture": ["nod", "tilt_left", "look_up"][(n // 2) % 3], "state": "begun" if n % 2 == 0 else "ended"})

        def health(_: int) -> None:
            self.publish("health/state", {"parts": {"voice": "ok", "eyes": "ok", "body": "ok", "ears": "ok"}, "uptime_s": int(self.t())})

        def tasks(n: int) -> None:
            self.publish("tasks/status", {"task_id": f"t-{n // 3 + 1}", "state": ["queued", "running", "done"][n % 3]})

        def schedule(_: int) -> None:
            self.publish("schedule/next", {"at": "2026-12-03T09:00:00+07:00", "what": "Stand-up with the team"})

        def controls(_: int) -> None:
            self.publish("controls/state", {"touch": False, "button": False, "privacy": False})

        def classes(_: int) -> None:
            speech = round(0.5 + 0.4 * math.sin(self.t() / 4), 2)
            self.publish("ears/classes", {"classes": [{"class": "speech", "score": speech}, {"class": "typing", "score": round(1 - speech, 2)}]})

        def did(n: int) -> None:
            self.publish("lamp/did", {"what": "shift" if n % 2 else "turn_to_call", "outcome": "done", "at_us": int(self.t() * 1e6)})

        def voice(_: int) -> None:
            self.publish("voice/state", {"state": self.voice})

        def privacy(n: int) -> None:
            self.publish("voice/privacy", {"private": False, "n": n})

        return [(1.0, air), (0.5, presence), (1.0, world), (0.1, level), (0.2, faces), (1.0, diagnostics), (3.0, gesture), (2.0, health),
                (7.0, tasks), (30.0, schedule), (0.5, controls), (1.0, classes), (9.0, did), (1.0, voice), (1 / 92, privacy)]


def allowed(origin: str | None, host: str, loopback: bool = True) -> bool:
    """Whether a WebSocket upgrade from a page of `origin` is taken, at the bridge reached as `host` (host:port), as
    pai-bridge's sdk/bridge/src/origin.rs takes it: no origin (no browser), this machine's loopback at any port, or
    the bridge's own address and port."""
    if origin is None:
        return True
    scheme, _, rest = origin.strip().partition("://")
    if scheme.lower() not in ("http", "https", "ws", "wss") or not rest or any(c in rest for c in "/?#@ "):
        return False
    name, _, port = rest.rpartition(":") if not rest.endswith("]") else (rest, "", "")
    if not name:
        name, port = rest, ""
    name = name.strip("[]").rstrip(".").lower()
    try:
        if loopback and (name == "localhost" or ipaddress.ip_address(name).is_loopback):
            return True
    except ValueError:
        pass
    return rest.lower() == host.lower()


async def every(period: float, step) -> None:
    """`step(n)` each `period` s, on a steady clock (a late step does not push the later ones back)."""
    loop = asyncio.get_running_loop()
    due, n = loop.time(), 0
    while True:
        try:
            step(n)
        except Exception as error:  # (one bad step must not end the fake)
            print(f"fake bridge: {getattr(step, '__name__', step)} failed: {error!r}", flush=True)
        n += 1
        due += period
        wait = due - loop.time()
        if wait < -1.0:
            due, wait = loop.time(), 0.0
        await asyncio.sleep(max(0.0, wait))


async def main() -> None:
    ask = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ask.add_argument("--host", default="127.0.0.1")
    ask.add_argument("--port", type=int, default=8765)
    ask.add_argument("--dist", type=Path, default=DIST, help="the built page (default: ../dist)")
    ask.add_argument("--pose", help="hold the joints still: pitch,roll,yaw,shoulder,elbow in degrees from standing (lamp-school's pose)")
    ask.add_argument("--light", help="hold the light: a colour and a level, e.g. warm,4 (level 0: off)")
    ask.add_argument("--camera-age", type=float, default=0.0, help="seconds every camera capture is older than now (default 0)")
    ask.add_argument("--without", action="append", default=[], help="a topic this bridge never has (again for more)")
    ask.add_argument("--no-drawn", action="store_true", help="never say light/drawn (a page may still publish it)")
    ask.add_argument("--without-service", action="append", default=[], help="a service this bridge never has (again for more)")
    ask.add_argument("--refuse-subscribe", action="append", default=[], help="refuse the first two subscribes to this topic")
    ask.add_argument("--late-capacity", action="append", default=[], help="refuse the first subscribe to this topic for room, late")
    ask.add_argument("--late-by", type=float, default=6.0, help="seconds a --late-capacity refusal comes after the subscribe")
    ask.add_argument("--lamp-rates", action="store_true", help="the camera at a real lamp's 1.67 a second, not 5")
    ask.add_argument("--own-origin-only", action="store_true", help="take a browser's WebSocket only from its own page")
    ask.add_argument("--hold-page", type=float, default=0.0,
                     help="for this many seconds from its start, refuse browsers' WebSockets and never answer a page request")
    args = ask.parse_args()
    global HELD
    if args.pose:
        pitch, roll, yaw, shoulder, elbow = (float(v) for v in args.pose.split(","))
        HELD = {"head_pitch": pitch, "head_roll": roll, "base_yaw": yaw, "shoulder": shoulder, "elbow": elbow}
    bridge = Bridge(args.dist, frozenset(args.without))
    if args.light:
        colour, level = args.light.split(",")
        bridge.held_light = (colour, int(level))
    bridge.camera_age = args.camera_age
    bridge.drawn = not args.no_drawn
    bridge.services = {sid: name for sid, name in bridge.services.items() if name not in args.without_service}
    bridge.refuse_subscribe = {topic: 2 for topic in args.refuse_subscribe}
    bridge.late_capacity = {topic: 1 for topic in args.late_capacity}
    bridge.late_by = args.late_by
    bridge.own_origin_only = args.own_origin_only
    bridge.hold_until = time.monotonic() + args.hold_page if args.hold_page > 0 else 0.0
    tasks = [every(0.08, bridge.joints), every(10.0, bridge.limits), every(0.5, bridge.light), every(0.6 if args.lamp_rates else 0.2, bridge.camera),
             every(0.02, bridge.sound), bridge.talk(), *(every(period, step) for period, step in bridge.others())]
    async with serve(bridge.handle, args.host, args.port, subprotocols=[SUBPROTOCOL], process_request=bridge.process_request,
                     max_size=8 * 1024 * 1024, compression=None, open_timeout=None if args.hold_page > 0 else 10):
        print(f"fake pai-bridge: http://{args.host}:{args.port}/ (the page from {args.dist})", flush=True)
        await asyncio.gather(*tasks)


if __name__ == "__main__":
    try:
        asyncio.run(main())
    except KeyboardInterrupt:
        pass
