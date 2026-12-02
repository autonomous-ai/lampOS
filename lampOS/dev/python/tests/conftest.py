"""Fixtures: a fake bridge with some of a lamp's topics and services, and a connection to it."""

from __future__ import annotations

import threading
import time
from typing import Any

import pytest
from fake_bridge import FakeBridge

import lamp

PRESENCE = {"someone": True, "nobody_s": 0, "by": "face"}
JOINTS = {
    "name": ["base_yaw", "base_pitch", "elbow_pitch", "wrist_pitch", "wrist_roll"],
    "position": [0.1, -0.2, 0.3, 0.0, 0.05],
    "velocity": [],
    "effort": [],
    "commanded": [],
}
STORE = "0123456789abcdef0123456789abcdef"
ANSWER = "Sunny tomorrow, 24 C."


def lamp_bridge(**options: Any) -> FakeBridge:
    """A fake bridge with some of a lamp's topics (two keeping a value) and services."""
    bridge = FakeBridge(**options)
    bridge.add_topic("room/presence", "lamp_msgs/RoomPresence", kept=PRESENCE)
    bridge.add_topic("body/joint_states", "lamp_msgs/JointState")
    bridge.add_topic("air/state", "lamp_msgs/AirState", kept={"co2_ppm": 612})
    bridge.add_topic("voice/heard")
    bridge.add_topic("tasks/status", "lamp_msgs/TaskStatus", kept={"store_id": STORE, "run": 1, "tasks": []})
    if "services" in bridge.capabilities:
        bridge.add_service("voice/say", lambda request: {"outcome": "spoken"})
        bridge.add_service("body/mood", lambda request: {"sent": True})
        bridge.add_service("think/fast", lambda request: {"text": "Time for a short walk."})
    return bridge


class FakeAgent:
    """think/slow and tasks/call on a fake bridge, as lamp-tasks and the lamp's agent would answer:
    task 7 takes a step, replies and settles, on the lamp's own tasks/step and tasks/status."""

    def __init__(
        self,
        bridge: FakeBridge,
        *,
        words_on_bus: bool = True,
        state: str = "idle",
        settles: bool = True,
        step_topic_later: bool = False,
    ) -> None:
        self.bridge = bridge
        self.words_on_bus = words_on_bus
        self.state = state
        self.settles = settles
        self.step_topic_later = step_topic_later
        self.task: str | None = None
        if not step_topic_later:
            bridge.add_topic("tasks/step", "lamp_msgs/TaskStep")
        bridge.add_service("think/slow", self._start)
        bridge.add_service("tasks/call", self._tasks_call)

    def _start(self, request: dict[str, Any]) -> dict[str, Any]:
        self.task = request["task"]
        threading.Thread(target=self._work, daemon=True).start()
        return {"task_id": 7}

    def _step(self, n: int, kind: str, tool: str = "", result: str = "", **more: Any) -> dict[str, Any]:
        return {
            "task": 7,
            "engine": "openclaw",
            "n": n,
            "at_unix_ms": int(time.time() * 1000),
            "kind": kind,
            "tool": tool,
            "args": "",
            "result": result,
            "store_id": STORE,
            **more,
        }

    def _work(self) -> None:
        bridge = self.bridge
        if self.step_topic_later:  # lamp-tasks makes tasks/step at the lamp's first step
            bridge.add_topic("tasks/step", "lamp_msgs/TaskStep")
            bridge.wait_for(lambda: "tasks/step" in bridge.subscribed())
        bridge.emit("tasks/step", self._step(0, "prompt", result=self.task or ""))
        bridge.emit("tasks/step", dict(self._step(1, "call", "web_search"), task=6))  # another task's
        bridge.emit("tasks/step", self._step(1, "call", "web_search", ok=True))
        bridge.emit("tasks/step", self._step(2, "reply", result=ANSWER if self.words_on_bus else ""))
        if self.settles:
            settled = {"task": 7, "engine": "openclaw", "state": self.state, "settled": True, "at_unix_ms": 1}
            status = {"store_id": STORE, "run": 1, "tasks": [], "settled": [settled]}
            bridge.emit("tasks/status", status, keep=True)

    def _tasks_call(self, request: dict[str, Any]) -> dict[str, Any]:
        # lamp-tasks' get_task and get_observation, as #9400's test stand-in answers them.
        if request.get("op") == "get_task" and request.get("id") == 7:
            return {"ok": True, "observations": [{"id": 1, "state": "working"}, {"id": 2, "state": "idle"}]}
        if request.get("op") == "get_observation" and request.get("observation_id") == 2:
            return {"ok": True, "data": {"state": "idle", "answer": f"  {ANSWER}  "}}
        return {"ok": False, "error": "no_such_task"}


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
