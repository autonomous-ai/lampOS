"""One bounded, session-local stream for tools and resources."""

import asyncio
import math
import time
from collections import defaultdict, deque
from functools import partial

from anyio import BrokenResourceError, ClosedResourceError
from mcp.server.fastmcp.exceptions import ToolError
from pai.errors import UnknownTopic
from pai.mcp_server import _without_media, is_private_topic
from pydantic import AnyUrl

from .gaps import unavailable

STATES = {
    "presence": ("room/presence", "world/state"),
    "light": ("light/state", "light/drawn"),
    "mood": ("mood/state",),
    "robot": ("voice/state", "robot/pause", "privacy/state", "voice/mute"),
    "air": ("air/state",),
    "device": ("board/state", "board/heat"),
    "volume": ("speaker/volume",),
    "body": ("body/limits", "body/joint_states"),
}
EVENTS = {
    "controls/touch": "touch",
    "controls/pet": "touch",
    "controls/gesture": "button",
    "name/heard": "name.heard",
    "ears/classes": "sound.heard",
    "humans/hands/tracked": "hand",
    "room/stood_up": "person.stood_up",
    "body/joint_states": "body.state",
    "speaker/volume": "volume.changed",
    "air/state": "air.changed",
    "voice/said": "robot.said",
    **{topic: "robot.changed" for topic in STATES["robot"]},
}
EDGES = {"person.arrived", "person.left", "person.facing"}
# room/presence's `someone` ends 3.5 or 5 s after the last evidence once the
# lamp's eyes see the room empty. A leaving is told as before: someone held until
# `nobody_s` is 20 (pai_msgs's SOMEONE_WITHIN_S), and a value after a gap of
# more than its 3 s life holds nothing (pai_msgs::HeldPresence, docs/presence.md).
HELD_S = 20
LASTS_S = 3


def held_someone(was, data, gap_s):
    """`someone` as a reader that acts on a leaving reads it, or None if not said."""
    someone = data.get("someone")
    if not isinstance(someone, bool):
        return None
    if someone:
        return True
    nobody_s = data.get("nobody_s")
    return bool(was) and gap_s <= LASTS_S and isinstance(nobody_s, int) and nobody_s < HELD_S
TASKS = {"task.done", "task.progress"}
NO_EVENT = {
    "phrase.heard": "on-device phrase matching",
    "time": "the robot clock and time zone",
}


def resource_name(uri):
    if uri == "lamp://state/lamp":
        return "robot://state/robot"
    return "robot://" + uri[7:] if uri.startswith("lamp://") else uri


class Stream:
    def __init__(self, lamp, private, jobs):
        self.lamp = lamp
        self.private = private
        self.jobs = jobs
        self.rows = deque(maxlen=200)
        self.latest = 0
        self.changed = asyncio.Event()
        self.listeners = {}
        self.previous = {}
        self.clients = defaultdict(set)
        self.tasks = set()
        self.notifying = set()
        self.pending = deque(maxlen=200)
        self.submitting = False
        self.someone_held = None
        self.presence_at = None

    def visible(self, topic):
        return self.private or not is_private_topic(topic)

    def read(self, which):
        result = {}
        available = {row["topic"] for row in self.lamp.topics()}
        for name in dict.fromkeys(which or STATES):
            key = name
            if name == "lamp":
                name = "robot"
            if name not in STATES:
                raise ToolError(f"unknown state {name}")
            parts = {}
            for topic in STATES[name]:
                if not self.visible(topic):
                    continue
                try:
                    value = self.lamp.latest(topic, timeout=0.35) if topic in available else None
                except UnknownTopic:
                    value = None
                if topic == "world/state" and isinstance(value, dict):
                    value = {k: value[k] for k in ("people_in_view", "facing_lamp") if k in value}
                parts[topic] = _without_media(value)
            if name == "light":
                # One light, as before: what the ring draws (light/drawn), else its base setting
                # (light/state); both carry on, colour and level.
                drawn = parts.get("light/drawn")
                result[key] = drawn if drawn is not None else parts.get("light/state")
            else:
                result[key] = next(iter(parts.values())) if len(STATES[name]) == 1 else parts
        return result

    def start(self, extra=()):
        loop = asyncio.get_running_loop()
        topics = [*EVENTS, "room/presence", "world/state", *extra]
        if self.jobs:
            topics.append("think/slow/events")
        for topic in topics:
            if topic in self.listeners or not self.visible(topic):
                continue
            send = partial(loop.call_soon_threadsafe, self.receive, topic)
            self.listeners[topic] = self.lamp.subscribe(topic, send, queue_size=16)

    def receive(self, topic, data):
        if not isinstance(data, dict):
            return
        data = _without_media(data)
        if topic == "think/slow/events":
            key = (data.get("store"), data.get("task_id"))
            if not all(isinstance(k, str) for k in key):
                return
            if key not in self.tasks:
                if self.submitting:
                    self.pending.append(data)
                return
            done = data.get("state") in {
                "finished",
                "failed",
                "stopped",
                "cancelled",
                "needs_input",
            } or (data.get("state") == "unknown" and "error" in data)
            if done:
                self.tasks.remove(key)
            self.record("task.done" if done else "task.progress", topic, data)
            return
        old = self.previous.get(topic)
        self.previous[topic] = data
        if old is not None and old != data:
            for name, topics in STATES.items():
                if topic in topics:
                    self.changed_resource(f"robot://state/{name}")
        if topic == "room/presence":
            # The gap is on this process's receive clock: the bridge hands the payload
            # without its header's time, so a delivery stalled past 3 s ends a held someone
            # early, as a value that ran out would. An agent that starts mid-pause (someone
            # false, nobody_s under 20) holds nothing from before it, as HeldPresence does,
            # so the person's face back is told as `person.arrived`.
            now = time.monotonic()
            gap_s = math.inf if self.presence_at is None else now - self.presence_at
            held = held_someone(self.someone_held, data, gap_s)
            was, self.someone_held, self.presence_at = self.someone_held, held, now
            if was is not None and held is not None and was != held:
                self.record("person.arrived" if held else "person.left", topic, {"someone": held})
            return
        if topic == "world/state":
            key = "facing_lamp"
            if (
                old
                and isinstance(old.get(key), bool)
                and isinstance(data.get(key), bool)
                and old[key] != data[key]
            ):
                self.record("person.facing", topic, {key: data[key]})
            return
        if topic not in EVENTS:
            return
        event = EVENTS[topic]
        if event.endswith(".changed"):

            def fields(row):
                return {k: v for k, v in row.items() if k not in ("stamp", "seq", "at_ms")}

            if old is None or fields(old) == fields(data):
                return
        self.record(event, topic, data)

    def record(self, event, topic, data):
        self.latest += 1
        self.rows.append({"ev": event, "seq": self.latest, "topic": topic, "data": data})
        self.changed.set()
        self.changed = asyncio.Event()
        self.changed_resource("robot://events")
        self.changed_resource("robot://events/recent")

    def changed_resource(self, uri):
        for requested, sessions in self.clients.items():
            if resource_name(requested) == uri:
                for session in sessions:
                    self.schedule(session, requested)

    def schedule(self, session, uri):
        if (session, uri) not in self.notifying:
            self.notifying.add((session, uri))
            asyncio.create_task(self.notify(session, uri))

    async def notify(self, session, uri):
        try:
            await session.send_resource_updated(AnyUrl(uri))
        except (BrokenResourceError, ClosedResourceError, ConnectionError):
            self.clients[uri].discard(session)
        finally:
            self.notifying.discard((session, uri))

    async def after(self, since, seconds, events=None):
        if since < 0 or not math.isfinite(seconds) or not 0 <= seconds <= 120:
            raise ToolError("use a nonnegative cursor and wait 0 to 120 seconds")
        self.start()
        loop = asyncio.get_running_loop()
        end = loop.time() + seconds
        while True:
            found = [row for row in self.rows if row["seq"] > since and (not events or row["ev"] in events)]
            if self.lamp.closed and not found:
                raise ToolError("robot disconnected. Restart lamp-mcp to reconnect")
            if found or loop.time() >= end:
                return found
            try:
                await asyncio.wait_for(self.changed.wait(), min(1, end - loop.time()))
            except asyncio.TimeoutError:  # noqa: UP041 - Python 3.10
                continue


def register(server, stream):
    @server.tool()
    async def robot_state(which: list[str] | None = None) -> dict:
        """Read presence, light, mood, robot, air, device, volume or body. Missing readings are null."""
        return await asyncio.to_thread(stream.read, which)

    @server.tool()
    async def robot_events(since: int = 0, wait_s: float = 0) -> dict:
        """Read up to 200 events after a sequence number. Wait up to 120 seconds for new events."""
        rows = await stream.after(since, wait_s)
        return {"events": rows, "latest": stream.latest}

    @server.tool()
    async def robot_wait_for(
        events: list[str], phrases: list[str] | None = None, timeout_s: float = 60
    ) -> dict:
        """Wait for the first requested event, such as touch, name.heard or person.arrived."""
        aliases = {"lamp.said": "robot.said", "lamp.changed": "robot.changed"}
        events = [aliases.get(event, event) for event in events]
        allowed = {ev for topic, ev in EVENTS.items() if stream.visible(topic)} | EDGES
        if not stream.visible("world/state"):
            allowed.discard("person.facing")
        if stream.jobs:
            allowed.update(TASKS)
        for event in events:
            if event in NO_EVENT:
                unavailable(NO_EVENT[event])
        if not events or phrases or set(events) - allowed:
            raise ToolError(f"choose events from {sorted(allowed)}")
        rows = await stream.after(stream.latest, timeout_s, events)
        return rows[0] if rows else {"timed_out": True}

    def reader(name):
        async def state() -> dict:
            return (await robot_state([name]))[name]

        return state

    for name in STATES:
        server.resource(f"robot://state/{name}", name=name, mime_type="application/json")(reader(name))

    @server.resource("robot://events", mime_type="application/json")
    async def events() -> dict:
        return await robot_events()

    @server.resource("robot://events/recent", mime_type="application/json")
    async def recent() -> list:
        stream.start()
        return list(stream.rows)[-20:]

    @server.resource("robot://lease", mime_type="application/json")
    async def lease() -> dict:
        return {
            "available": False,
            "why": "not available on the kit yet — missing caller-owned leases",
        }

    low = server._mcp_server
    uris = {
        "robot://events",
        "robot://events/recent",
        *(f"robot://state/{name}" for name in STATES),
    }

    @low.subscribe_resource()
    async def subscribe(uri):
        if resource_name(str(uri)) not in uris:
            raise ValueError("resource has no updates")
        stream.start(STATES.get(resource_name(str(uri)).removeprefix("robot://state/"), ()))
        stream.clients[str(uri)].add(low.request_context.session)

    @low.unsubscribe_resource()
    async def unsubscribe(uri):
        stream.clients[str(uri)].discard(low.request_context.session)

    # MCP 1.x doesn't advertise installed resource subscription handlers itself.
    capabilities = low.get_capabilities

    def subscribed(*args, **kwargs):
        result = capabilities(*args, **kwargs)
        if result.resources is not None:
            result.resources.subscribe = True
        return result

    low.get_capabilities = subscribed
