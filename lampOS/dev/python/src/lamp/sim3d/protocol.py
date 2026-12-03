"""The JSON subset of Foxglove WebSocket v1 spoken by lamp-bridge."""

import asyncio
import contextlib
import json
import re
import struct
import time
from pathlib import Path

from websockets.exceptions import ConnectionClosed

from .._version import DISTRIBUTION, __version__

SUBPROTOCOL = "foxglove.websocket.v1"
OBJECT = '{"type":"object"}'
CAMERA = Path(__file__).with_name("camera-schema.json").read_text().strip()
SERVICES = [
    "voice/say",
    "body/mood",
    "body/gaze",
    "actions/call",
    "actions/tools",
    "skills/call",
    "skills/tools",
    "schedule/call",
    "memory/call",
    "eyes/who",
    "tasks/call",
    "think/fast",
    "think/slow",
    "lamp/socket",
    "apps/deploy",
    "apps/start",
    "apps/stop",
    "apps/remove",
    "apps/list",
    "apps/logs",
]
TOPICS = {
    "think/slow/events": ("json", "event"),
    "body/limits": ("lamp_msgs/BodyLimits", "latest"),
    "body/joint_states": ("lamp_msgs/JointState", "latest"),
    "body/gesture": ("lamp_msgs/BodyGesture", "event"),
    "ears/classes": ("lamp_msgs/SoundClasses", "latest"),
    "room/activity": ("lamp_msgs/RoomActivity", "latest"),
    "room/stood_up": ("lamp_msgs/StoodUp", "event"),
    "voice/state": ("lamp_msgs/VoiceState", "latest"),
    "expression/state": ("lamp_msgs/ExpressionState", "latest"),
    "light/request": ("lamp_msgs/LightRequest", "event"),
    "light/drawn": ("lamp_msgs/Light", "latest"),
    "light/state": ("lamp_msgs/Light", "latest"),
    "light/command": ("lamp_msgs/Light", "latest"),
    "light/reached": ("lamp_msgs/LightReached", "event"),
    "light/outranked": ("lamp_msgs/LightOutranked", "event"),
    "expression/sleep_claim": ("lamp_msgs/ExpressionSleepClaim", "latest"),
    "tasks/status": ("lamp_msgs/TaskStatus", "latest"),
    "room/presence": ("lamp_msgs/RoomPresence", "latest"),
    "air/state": ("lamp_msgs/AirState", "latest"),
    "voice/heard": ("lamp_msgs/Speech", "event"),
    "voice/said": ("lamp_msgs/Speech", "event"),
    "mic1/audio": ("lamp_msgs/Audio", "event"),
    "mic2/audio": ("lamp_msgs/Audio", "event"),
    "camera/jpeg": ("foxglove.CompressedImage", "event"),
    "humans/faces/tracked": ("lamp_msgs/Faces", "latest"),
    "ears/level": ("lamp_msgs/RoomSound", "latest"),
    "ears/sudden": ("lamp_msgs/SuddenSound", "event"),
}


def encode(value):
    return json.dumps(value, separators=(",", ":"), allow_nan=False)


def uint(value):
    if type(value) is not int or not 0 <= value <= 0xFFFFFFFF:
        raise ValueError("invalid protocol id")
    return value


def offered(i, name):
    def schema(part):
        return {
            "encoding": "json",
            "schemaEncoding": "jsonschema",
            "schemaName": name + "/" + part,
            "schema": OBJECT,
        }

    return {
        "id": i,
        "name": name,
        "type": name,
        "requestSchema": OBJECT,
        "responseSchema": OBJECT,
        "request": schema("Request"),
        "response": schema("Response"),
    }


class Peer:
    def __init__(self, ws):
        self.ws = ws
        self.subs = {}
        self.publishers = {}
        self.calls = {}
        self.queue = asyncio.Queue(128)
        self.closing = False

    def send(self, frame):
        if self.closing:
            return
        if self.queue.full():
            self.closing = True
            asyncio.create_task(self.ws.close(1013, "subscriber cannot keep up"))
        else:
            self.queue.put_nowait(frame if isinstance(frame, bytes) else encode(frame))

    async def write(self):
        while True:
            await self.ws.send(await self.queue.get())


class Bridge:
    def __init__(self, call, receive, *, clock=time.monotonic, unpublished_for=10.0):
        self.call = call
        self.receive = receive
        self.peers = set()
        self.channels = {}
        self.topics = {}
        self.kept = {}
        self.clock = clock
        self.unpublished_for = unpublished_for
        self.made = {}
        self.held = {}
        self.next_channel = 1
        self.session = str(time.time_ns())
        for topic, (schema, kind) in TOPICS.items():
            self.advertise(topic, schema, kind)

    def advertise(self, topic, schema="json", kind="unknown", *, client=False):
        if not isinstance(topic, str) or not topic or len(topic) > 256:
            raise ValueError("invalid topic")
        self.expire_topics()
        if not client:
            # A simulator-owned source is never removed when a client leaves.
            self.made.pop(topic, None)
        if topic not in self.channels:
            if len(self.channels) >= 256:
                raise ValueError("too many topics")
            cid = self.next_channel
            self.next_channel += 1
            channel = {
                "id": cid,
                "topic": topic,
                "encoding": "json",
                "schemaName": schema,
                "schemaEncoding": "jsonschema",
                "schema": CAMERA if topic == "camera/jpeg" else OBJECT,
                "lamp_kind": kind,
            }
            self.channels[topic] = channel
            self.topics[cid] = topic
            if client:
                self.made[topic] = None
            for peer in self.peers:
                peer.send({"op": "advertise", "channels": [channel]})
        return topic

    def release(self, peer, cid):
        publisher = peer.publishers.pop(cid, None)
        if publisher is None:
            return
        topic, _ = publisher
        self.held[topic] -= 1
        if not self.held[topic]:
            del self.held[topic]
            if topic in self.made:
                self.made[topic] = self.clock()

    def expire_topics(self):
        now = self.clock()
        expired = [topic for topic, since in self.made.items()
                   if since is not None and now - since >= self.unpublished_for]
        for topic in expired:
            self.forget(topic)

    def forget(self, topic):
        channel = self.channels.pop(topic, None)
        if channel is None:
            return
        self.topics.pop(channel["id"])
        self.kept.pop(topic, None)
        self.made.pop(topic, None)
        for peer in self.peers:
            peer.send({"op": "unadvertise", "channelIds": [channel["id"]]})
            peer.subs = {sid: name for sid, name in peer.subs.items() if name != topic}

    def listening(self, topic):
        return any(topic in peer.subs.values() for peer in self.peers)

    def publish(self, topic, value, *, client_kind=None):
        # Capture the original publication time once, including for late latest subscribers.
        payload = struct.pack("<Q", time.time_ns()) + encode(value).encode()
        if client_kind is None:
            self.made.pop(topic, None)
        if (client_kind or self.channels[topic]["lamp_kind"]) == "latest":
            self.kept[topic] = payload
        for peer in self.peers:
            for sub, name in peer.subs.items():
                if name == topic:
                    peer.send(struct.pack("<BI", 1, sub) + payload)

    def control(self, peer, msg):
        op = msg["op"]
        if op == "subscribe":
            for sub in msg["subscriptions"]:
                sid, topic = uint(sub["id"]), self.topics[uint(sub["channelId"])]
                if sid in peer.subs or len(peer.subs) >= 256:
                    raise ValueError("duplicate subscription or too many subscriptions")
                peer.subs[sid] = topic
                if topic in self.kept:
                    peer.send(struct.pack("<BI", 1, sid) + self.kept[topic])
        elif op == "advertise":
            for ch in msg["channels"]:
                cid = uint(ch["id"])
                if ch["encoding"] != "json" or cid in peer.publishers or len(peer.publishers) >= 256:
                    raise ValueError("invalid client advertisement")
                topic = ch["topic"]
                if (not isinstance(topic, str) or len(topic.encode()) > 96
                        or any(not re.fullmatch(r"[a-z][a-z0-9_]{0,31}", part)
                               or part in {"subs", "latest", "pubs", "declaration"}
                               for part in topic.split("/"))):
                    raise ValueError("invalid topic: lowercase tokens joined by /, 96 bytes at most")
                if topic == "camera/image":
                    raise ValueError("camera/image is the eyes' own topic: no client publishes on it")
                asked = ch.get("lamp_kind")
                if asked is not None and asked not in ("latest", "event"):
                    raise ValueError(f"channel {cid}: lamp_kind is latest or event, not {asked}")
                declared = self.channels.get(topic, {}).get("lamp_kind", "unknown")
                if asked == "latest" and declared == "event":
                    raise ValueError(f"{topic} is declared event: it keeps no value")
                if asked == "event" and declared == "latest":
                    raise ValueError(f"{topic} is declared latest: it keeps its value")
                kind = asked or ("latest" if declared == "latest" else "event")
                # Native undeclared channels remain json/unknown: lamp_kind on the
                # publisher chooses retention without declaring a bus topic type.
                self.advertise(topic, client=True)
                peer.publishers[cid] = (topic, kind)
                self.held[topic] = self.held.get(topic, 0) + 1
                if topic in self.made:
                    self.made[topic] = None
        elif op == "unsubscribe":
            for sid in msg["subscriptionIds"]:
                peer.subs.pop(uint(sid), None)
        elif op == "unadvertise":
            for cid in msg["channelIds"]:
                self.release(peer, uint(cid))
        else:
            raise ValueError("unsupported operation")

    async def service(self, peer, service, cid, params):
        try:
            name = SERVICES[service - 1] if 1 <= service <= len(SERVICES) else None
            reply = await self.call(name, params)
            peer.send(struct.pack("<BIII", 3, service, cid, 4) + b"json" + encode(reply).encode())
        except (ValueError, TypeError, OSError, TimeoutError, RuntimeError) as exc:
            peer.send(
                {"op": "serviceCallFailure", "serviceId": service, "callId": cid, "message": str(exc)}
            )
        finally:
            peer.calls.pop(cid, None)

    def binary(self, peer, data):
        if data[:1] == b"\x01" and len(data) >= 5:
            (cid,) = struct.unpack_from("<I", data, 1)
            topic, kind = peer.publishers[cid]
            value = json.loads(data[5:])
            # The native bridge hides same-name bus publications behind its own sources.
            if topic in ("camera/jpeg", "think/slow/events", "mic1/audio", "mic2/audio"):
                return
            self.receive(topic, value)
            self.publish(topic, value, client_kind=kind)
        elif data[:1] == b"\x02" and len(data) >= 13:
            service, cid, n = struct.unpack_from("<III", data, 1)
            try:
                if n != 4 or data[13:17] != b"json":
                    raise ValueError("expected JSON encoding")
                params = json.loads(data[17:])
                if not isinstance(params, dict):
                    raise TypeError("expected a JSON object")
                if cid in peer.calls or len(peer.calls) >= 16:
                    raise ValueError("duplicate call or too many outstanding calls")
                peer.calls[cid] = asyncio.create_task(self.service(peer, service, cid, params))
            except (TypeError, UnicodeError, ValueError) as exc:
                peer.send(
                    {"op": "serviceCallFailure", "serviceId": service, "callId": cid, "message": str(exc)}
                )
        else:
            raise ValueError("unrecognized binary frame")

    async def connection(self, ws):
        peer = Peer(ws)
        self.peers.add(peer)
        writer = asyncio.create_task(peer.write())
        try:
            peer.send(
                {
                    "op": "serverInfo",
                    "name": "lamp-bridge (MuJoCo)",
                    "sessionId": self.session,
                    "capabilities": ["clientPublish", "services"],
                    "supportedEncodings": ["json"],
                    # As the lamp's bridge says them: what lm doctor compares this library with.
                    "metadata": {"library": DISTRIBUTION, "library_version": __version__},
                }
            )
            peer.send({"op": "advertise", "channels": list(self.channels.values())})
            peer.send(
                {"op": "advertiseServices", "services": [offered(i, n) for i, n in enumerate(SERVICES, 1)]}
            )
            async for frame in ws:
                try:
                    if isinstance(frame, str):
                        self.control(peer, json.loads(frame))
                    else:
                        self.binary(peer, frame)
                except (ValueError, TypeError, KeyError, UnicodeError) as exc:
                    peer.send({"op": "status", "level": 2, "message": str(exc)})
        except ConnectionClosed:
            pass
        finally:
            for cid in list(peer.publishers):
                self.release(peer, cid)
            self.peers.remove(peer)
            tasks = [writer, *peer.calls.values()]
            for task in tasks:
                task.cancel()
            with contextlib.suppress(asyncio.CancelledError):
                await asyncio.gather(*tasks, return_exceptions=True)
