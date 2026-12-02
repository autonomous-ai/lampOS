"""Fixtures: a fake bridge with some of a lamp's topics and services, and a connection to it."""

from __future__ import annotations

import base64
import re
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

    def __init__(self, bridge: FakeBridge, *, keeps_lines: bool = True) -> None:
        self.bridge = bridge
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
        if app["state"] != "running":
            app.update(state="running", pid=4242, started=time.time())
            self.say(app["name"], "started, pid 4242", "bridge")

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
def no_default_lamp():
    """Each test begins with no default connection, as a fresh script does."""
    lamp._default = None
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
