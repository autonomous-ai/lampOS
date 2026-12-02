"""Fixtures: a fake bridge with some of a lamp's topics and services, and a connection to it."""

from __future__ import annotations

import base64
import itertools
import re
import sys
import threading
import time
from typing import Any

import pytest
from fake_bridge import FakeBridge

import lamp

PRESENCE = {"someone": True, "nobody_s": 0, "by": "face"}
JOINTS = {  # as lamp-body names them on the bus, in its servos' order
    "name": ["base_yaw", "shoulder", "elbow", "head_roll", "head_pitch"],
    "position": [0.1, -0.2, 0.3, 0.0, 0.05],
    "velocity": [],
    "effort": [],
    "commanded": [],
}
STORE = "0123456789abcdef0123456789abcdef"
ANSWER = "Sunny tomorrow, 24 C."
EVENTS = "think/slow/events"
# A standing lamp's body/limits and joints, as lamp-dbda said them (2 Dec, 22:40): the base turns
# 480 counts each way from home, the head's pitch 150 up and 15 down, its roll 1; the arm's degrees
# count from its stand. joint_states' positions are radians from each encoder's middle (2048).
LIMITS = {
    "joints": [
        {"name": "base_yaw", "min": 1564, "max": 2524, "home": 2044},
        {"name": "shoulder", "min": 1628, "max": 3061, "folded": 2048, "stand": 2641},
        {"name": "elbow", "min": 1628, "max": 2999, "folded": 2048, "stand": 2579},
        {"name": "head_roll", "min": 2046, "max": 2048, "home": 2047},
        {"name": "head_pitch", "min": 1864, "max": 2029, "home": 2014},
    ],
    "speed": 300.0, "acceleration": 1800.0, "force": 600, "heat_stop": 69, "stands": True,
}
STANDING = {
    "name": ["base_yaw", "shoulder", "elbow", "head_roll", "head_pitch"],
    "position": [-0.0138, 0.7731, 0.6765, -0.0092, -0.2393],
    "velocity": [], "effort": [], "commanded": [],
}


def lamp_bridge(**options: Any) -> FakeBridge:
    """A fake bridge with some of a lamp's topics (two keeping a value) and services."""
    bridge = FakeBridge(**options)
    bridge.add_topic("room/presence", "lamp_msgs/RoomPresence", kept=PRESENCE, kind="latest")
    bridge.add_topic("body/joint_states", "lamp_msgs/JointState", kind="latest")
    bridge.add_topic("air/state", "lamp_msgs/AirState", kept={"co2_ppm": 612}, kind="latest")
    bridge.add_topic("voice/heard", "lamp_msgs/Speech", kind="event")
    bridge.add_topic("tasks/status", "lamp_msgs/TaskStatus", kept={"store_id": STORE, "run": 1, "tasks": []}, kind="latest")
    if "services" in bridge.capabilities:
        bridge.add_service("voice/say", lambda request: {"outcome": "spoken"})
        bridge.add_service("body/mood", lambda request: {"sent": True})
        bridge.add_service("think/fast", lambda request: {"text": "Time for a short walk."})
    return bridge


def expression(asleep: bool) -> dict[str, Any]:
    """expression/state as Expression says it (lamp_msgs/ExpressionState): ``asleep`` is what the
    body's night latch reads."""
    return {
        "stamp": {"clock_id": "boot-1203", "at_us": 5_000_000_000, "seq": 1}, "enabled": True,
        "behaviours": ["sleeping"] if asleep else ["breathing"],
        "missing": [], "warnings": [], "body": True, "light": True, "asleep": asleep,
    }


class FakeBody:
    """The body behind the bridge's body/mood (lampOS crates/body; DESIGN: "returns {"sent":true}
    (the result shows on body/gesture)"): a gesture ({"gesture": "nod"}) or a move ({"move":
    {"name", ...}}) is answered {"sent": true}, and the body's word on it follows on body/gesture,
    an event: began, then over; or dropped, as a lamp asleep drops it seconds later, with "why"
    only under the body's arbitration (lamp_msgs/BodyGesture). The body's own gestures come there
    too. Its limits, its joints and whether the lamp sleeps are kept values, as a lamp keeps them:
    body/limits, body/joint_states, expression/state and expression/sleep_claim (night-sleep on)."""

    def __init__(
        self,
        bridge: FakeBridge,
        *,
        drop: bool = False,
        why: str | None = None,
        asleep: bool = False,
        silent: bool = False,
        after: float = 0.05,
        stale: bool = False,
        flood: int = 0,
    ) -> None:
        self.bridge = bridge
        self.drop, self.why, self.silent, self.after = drop, why, silent, after
        self.stale = stale  # an earlier send of the same name is told of first: its over
        # Builder #3's #9429 case: this many events at once before the answer, the first this
        # one's drop (held by a hand), then others', then a began and an over of the same name.
        self.flood = flood
        self.told = threading.Event()  # it has said its word on the last request
        self.asked: list[Any] = []
        bridge.add_topic("body/gesture", "lamp_msgs/BodyGesture", kind="event")
        bridge.add_topic("body/limits", "lamp_msgs/BodyLimits", kept=LIMITS, kind="latest")
        bridge.kept["body/joint_states"] = STANDING
        bridge.add_topic("expression/state", "lamp_msgs/ExpressionState", kept=expression(asleep), kind="latest")
        bridge.add_topic("expression/sleep_claim", "lamp_msgs/ExpressionSleepClaim", kept={"skill": "night-sleep", "on": True}, kind="latest")
        bridge.remove_service("body/mood")
        self.mood_id = bridge.add_service("body/mood", self._mood)

    def known_to(self, conn: lamp.Lamp) -> FakeBody:
        """Wait until a connection made before the body came sees it: its body/mood and topics."""
        deadline = time.monotonic() + 3
        while not (
            conn._service_of.get("body/mood") == self.mood_id
            and all(topic in conn._channel_of for topic in ("body/gesture", "body/limits", "expression/sleep_claim"))
        ):
            assert time.monotonic() < deadline, "the connection never saw the body"
            time.sleep(0.005)
        return self

    def sleeps(self, asleep: bool) -> None:
        self.bridge.kept["expression/state"] = expression(asleep)

    def _mood(self, request: dict[str, Any]) -> dict[str, Any]:
        self.asked.append(request)
        move = request.get("move")
        name = request.get("gesture") or (move.get("name") if isinstance(move, dict) else None)
        if name and self.flood:
            self.bridge.emit("body/gesture", {"name": name, "state": "dropped", "why": "dropped: held by a hand"})
            for _ in range(self.flood - 3):
                self.bridge.emit("body/gesture", {"name": "idle", "state": "began"})
            self.bridge.emit("body/gesture", {"name": name, "state": "began"})
            self.bridge.emit("body/gesture", {"name": name, "state": "over"})
        elif name and not self.silent:
            threading.Thread(target=self._play, args=(name,), daemon=True).start()
        return {"sent": True}

    def _play(self, name: str) -> None:
        if self.stale:
            self.bridge.emit("body/gesture", {"name": name, "state": "over"})
        time.sleep(self.after)
        self.bridge.emit("body/gesture", {"name": "idle", "state": "began"})  # the body's own
        if self.drop:
            self.bridge.emit("body/gesture", {"name": name, "state": "dropped", **({"why": self.why} if self.why else {})})
            self.told.set()
            return
        self.bridge.emit("body/gesture", {"name": name, "state": "began"})
        time.sleep(self.after)
        self.bridge.emit("body/gesture", {"name": name, "state": "over"})
        self.told.set()


class FakeAgent:
    """think/slow as the bridge gives it (Builder #4's #9433, lampOS/dev/bridge/src/slow.rs at
    0cd5ab1110; the shape accepted on #9419): the request is exactly {"task"}, the answer
    {"task_id": "42", "store": <32-hex>} once lamp-tasks confirmed it, and then the task's events
    on the bridge-made think/slow/events, which keeps none: each
    {"task_id", "store", "state", "completion": "unverified"}, a working one with the step (the
    lamp's own tasks/step message, without words), a finished one with its "answer" and
    "untrusted": true; failed and stopped may say an "error", needs_input none, and unknown ends
    the watch only with an "error"."""

    def __init__(
        self,
        bridge: FakeBridge,
        *,
        end: str = "finished",
        error: str | None = None,
        answer: str = ANSWER,
        ends: bool = True,
        delay: float = 0.0,
        other_store_first: bool = False,
        uncertain: bool = False,
    ) -> None:
        self.bridge = bridge
        self.end = end  # the final state: finished, failed, stopped, needs_input or unknown
        self.error = error
        self.answer = answer
        self.ends = ends  # False: the task never ends here
        self.delay = delay  # how long the agent works before its end
        self.other_store_first = other_store_first  # a store made again has its own task 42 too
        self.uncertain = uncertain  # lamp-tasks' confirmation outcome is unknown
        self.requests: list[Any] = []
        bridge.add_topic(EVENTS, "json", kind="event")  # advertised at the bridge's start
        bridge.add_service("think/slow", self._start)

    def _start(self, request: Any) -> dict[str, Any]:
        self.requests.append(request)
        if not isinstance(request, dict) or set(request) != {"task"}:
            raise RuntimeError("expected {task: string}")
        if EVENTS not in self.bridge.subscribed():
            self.bridge.violations.append(f"think/slow called before subscribing to {EVENTS}")
        threading.Thread(target=self._work, daemon=True).start()
        if self.uncertain:
            raise RuntimeError(f"confirmation outcome unknown for {STORE}:42; listen for its events before resubmitting")
        return {"task_id": "42", "store": STORE}

    def _event(self, state: str, *, store: str = STORE, task_id: str = "42", **more: Any) -> dict[str, Any]:
        return {"task_id": task_id, "store": store, "state": state, "completion": "unverified", **more}

    def _step(self, n: int, kind: str, tool: str = "", **more: Any) -> dict[str, Any]:
        # A tasks/step message as the bus carries it (#9231): its args and result without words.
        return {
            "task": 42,
            "engine": "openclaw",
            "n": n,
            "at_unix_ms": int(time.time() * 1000),
            "kind": kind,
            "tool": tool,
            "args": "",
            "result": "",
            "store_id": STORE,
            **more,
        }

    def _work(self) -> None:
        def emit(event: dict[str, Any]) -> None:
            self.bridge.emit(EVENTS, event)

        time.sleep(0.01)  # the bridge says queued once it has answered
        if self.uncertain:
            emit(self._event("unknown", error="agent handoff outcome is uncertain; do not blindly resubmit"))
            return
        emit(self._event("queued"))
        emit(self._event("queued", task_id="41"))  # another task's
        if self.other_store_first:  # the same number in another store: never this task's
            other = "f" * 32
            emit(self._event("finished", store=other, answer="Another store's task 42: not this answer.", untrusted=True))
        emit(self._event("unknown"))  # prepared, not yet handed over: no error, so not an end
        emit(self._event("starting"))
        emit(self._event("working", step=self._step(1, "call", "web_search", ok=True)))
        emit(self._event("working", step=self._step(2, "reply")))
        if not self.ends:
            return
        time.sleep(self.delay)
        if self.end == "finished":
            emit(self._event("finished", answer=self.answer, untrusted=True))
        elif self.error:
            emit(self._event(self.end, error=self.error))
        else:
            emit(self._event(self.end))


class FakeApps:
    """The bridge's apps/* services as lamp-bridge gives them (DESIGN, "Deploy"; dev/bridge/src/
    apps.rs on first/kit-deploy at a23573c398): apps/deploy {name, entry, files: {path: base64}}
    keeps a program (a-z, 0-9 and - for its name, paths inside its folder, 5 MiB at most) and
    starts it; apps/start, apps/stop and apps/list answer with each one's {name, state, pid,
    started, restarts, last_exit} (started and each exit's "at" in seconds since 1970), apps/remove
    with {name, removed}, apps/logs with its last 200 lines. A program's output comes on the
    bridge-made event channel apps/<name>/log, a line a message: {"stream": "stdout", "stderr" or
    "bridge", "line", "ts"}, and the bridge says its own lines there (started, exited)."""

    def __init__(self, bridge: FakeBridge, *, keeps_lines: bool = True, starts: str = "runs") -> None:
        self.bridge = bridge
        self.starts = starts  # "runs"; "exits", as one ending with code 3 at once; "fails", as a spawn that failed
        self.apps: dict[str, dict[str, Any]] = {}
        self.files: dict[str, dict[str, bytes]] = {}
        self.kept: dict[str, list[dict[str, Any]]] = {}
        for verb in ("deploy", "start", "stop", "remove", "list", *(("logs",) if keeps_lines else ())):
            bridge.add_service(f"apps/{verb}", getattr(self, f"_{verb}"))

    def _app(self, request: dict[str, Any]) -> dict[str, Any]:
        name = request.get("name")
        if not isinstance(name, str) or not re.fullmatch(r"[a-z0-9-]{1,32}", name):
            raise RuntimeError("name is 1 to 32 of a-z, 0-9 and -")
        if name not in self.apps:
            raise RuntimeError(f"no app {name} is deployed")
        return self.apps[name]

    def _deploy(self, request: dict[str, Any]) -> dict[str, Any]:
        name, entry, files = request["name"], request["entry"], request["files"]
        if not re.fullmatch(r"[a-z0-9-]{1,32}", name):
            raise RuntimeError("name is 1 to 32 of a-z, 0-9 and -")
        if any(path.startswith("/") or ".." in path.split("/") for path in files):
            raise RuntimeError("a path leaves the app's folder")
        decoded = {path: base64.b64decode(data) for path, data in files.items()}
        if sum(len(data) for data in decoded.values()) > 5 * 1024 * 1024:
            raise RuntimeError(f"the files are over {5 * 1024 * 1024} bytes")
        if entry not in decoded:
            raise RuntimeError(f"the entry {entry} is not among the files")
        if name not in self.apps:  # the bridge makes the program's log channel
            self.bridge.add_topic(f"apps/{name}/log", "json", kind="event")
        self.files[name] = decoded
        self.kept[name] = []  # a program deployed again begins its lines again
        self.apps[name] = {"name": name, "state": "stopped", "pid": None, "started": None, "restarts": 0, "last_exit": None}
        self._run(self.apps[name])
        return dict(self.apps[name])

    def _run(self, app: dict[str, Any]) -> None:
        """Start it, as the bridge's supervisor does, and answer once it has a process, or has
        ended, or failed to start (apps.rs, settled): what the native bridge answers then."""
        if app["state"] == "running":
            return
        if self.starts == "fails":
            error = "No such file or directory (os error 2)"
            self.say(app["name"], f"could not start: {error}", "bridge")
            self.say(app["name"], "restarting in 1 s", "bridge")
            app.update(state="restarting", pid=None, started=None, last_exit={"error": error, "at": time.time()})
            return
        app.update(state="running", pid=4242, started=time.time())
        self.say(app["name"], "started, pid 4242", "bridge")
        if self.starts == "exits":
            self.say(app["name"], "ending with code 3", "stderr")
            self.say(app["name"], "exited with code 3", "bridge")
            self.say(app["name"], "restarting in 1 s", "bridge")
            app.update(state="restarting", pid=None, restarts=app["restarts"] + 1, last_exit={"code": 3, "signal": None, "at": time.time()})

    def _start(self, request: dict[str, Any]) -> dict[str, Any]:
        app = self._app(request)
        self._run(app)
        return dict(app)

    def say(self, name: str, line: str, stream: str = "stdout") -> None:
        """A line from the running program (or the bridge's own about it), kept and sent on its
        log channel."""
        said = {"line": line, "stream": stream, "ts": time.time()}
        self.kept.setdefault(name, []).append(said)
        del self.kept[name][:-200]
        self.bridge.emit(f"apps/{name}/log", said)

    def _stop(self, request: dict[str, Any]) -> dict[str, Any]:
        app = self._app(request)
        if app["state"] == "running":
            self.say(app["name"], "ended by signal 15", "bridge")
            app.update(state="stopped", pid=None, last_exit={"code": None, "signal": 15, "at": time.time()})
        return dict(app)

    def _remove(self, request: dict[str, Any]) -> dict[str, Any]:
        app = self._app(request)
        del self.apps[app["name"]], self.files[app["name"]], self.kept[app["name"]]
        self.bridge.remove_topic(f"apps/{app['name']}/log")
        return {"name": app["name"], "removed": True}

    def _list(self, request: dict[str, Any]) -> list[dict[str, Any]]:
        return [dict(app) for app in self.apps.values()]

    def _logs(self, request: dict[str, Any]) -> dict[str, Any]:
        app = self._app(request)
        return {"lines": list(self.kept[app["name"]])}


@pytest.fixture(autouse=True)
def no_default_lamp(monkeypatch):
    """Each test begins as a fresh program does: no default connection, no moves sent, no light
    asked for, and no file of its own (whatever ran pytest), so its moves are named "move"."""
    lamp._default = None
    monkeypatch.setattr(lamp.client, "_move_names", set())
    monkeypatch.setattr(lamp.client, "_glow_numbers", itertools.count(1))
    monkeypatch.setattr(sys, "argv", ["", *sys.argv[1:]])
    monkeypatch.delenv("LAMP_APP", raising=False)  # not a program deployed on the lamp
    yield
    lamp.close()
    lamp._default = None


@pytest.fixture
def bridge():
    bridge = lamp_bridge()
    yield bridge
    bridge.close()
    assert bridge.violations == []


@pytest.fixture
def conn(bridge):
    """A connection to the fake bridge; the first one open, so the module's default too."""
    with lamp.connect("127.0.0.1", bridge.port, timeout=3) as conn:
        yield conn
