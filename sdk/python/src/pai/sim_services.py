"""The rest of the bridge's services on the simulated robot (pai sim), beside those pai.testing's
other parts serve: with them, every service in sdk/reference/services.md answers.

Each answers in the shape of its reference example, and refuses what the bridge itself refuses, in
the bridge's words (sdk/bridge/src/services.rs, skills.rs). It is not the robot: no timer is set,
no face is read, no skill runs, and what it cannot stand in for it says (``NOT_SIMULATED``).
A service the bridge already has keeps its own handler.

    from pai.testing import FakeRing, lamp_bridge
    from pai.sim_services import SimServices

    bridge = lamp_bridge()
    FakeRing(bridge)      # actions/call and actions/tools
    SimServices(bridge)   # after the other parts
"""

from __future__ import annotations

import base64
import binascii
import hashlib
import re
import threading
import time
from collections.abc import Callable
from typing import Any

from ._catalog import catalog
from .testing import STORE, FakeBridge

NOT_SIMULATED = "not_simulated"

SKILL_NAME = re.compile(r"[a-z0-9-]{1,64}")
SKILL_NAME_SAID = "name is the skill's: 1 to 64 lowercase letters, digits and hyphens"
SKILL_MOST_FILES = 512
SKILL_MOST_BYTES = 1024 * 1024

NEW_RUN, OLD_RUN = "/run/pai-", "/run/lampos-"  # the sockets' folder, and its name before the rename
SOCKETS = {  # what robot/socket reaches (services.rs Sockets::streams), each the service it carries
    "/run/pai-say/say.sock": "voice/say",
    "/run/pai-actions/call.sock": "actions/call",
    "/run/pai-skills/call.sock": "skills/call",
    "/run/pai-schedule/call.sock": "schedule/call",
    "/run/pai-eyes/who.sock": "eyes/who",
    "/run/pai-tasks/request.sock": "tasks/call",
    "/run/pai-tasks/think.sock": "think/fast",
}

DANCE = {
    "name": "dance",
    "description": "Dance for a moment.",
    "parameters": {"type": "object", "properties": {"style": {"type": "string"}}},
}


def _skill_folder(request: Any) -> tuple[str, dict[str, bytes]]:
    """The request's skill, its name and each file's bytes, refused as the bridge refuses it."""
    name = request.get("name") if isinstance(request, dict) else None
    if not isinstance(name, str) or not SKILL_NAME.fullmatch(name):
        raise RuntimeError(SKILL_NAME_SAID)
    given = request.get("files")
    if not isinstance(given, dict):
        raise RuntimeError("files is an object of relative path to base64")
    if len(given) > SKILL_MOST_FILES:
        raise RuntimeError(f"a skill is at most {SKILL_MOST_FILES} files")
    files: dict[str, bytes] = {}
    total = 0
    for path, data in given.items():
        parts = [part for part in path.split("/") if part not in ("", ".")]
        if (
            not parts
            or len(path.encode()) > 512
            or path.startswith("/")
            or "\0" in path
            or "\\" in path
            or any(part.startswith(".") for part in parts)
        ):
            raise RuntimeError(f'"{path}" is not a relative path of plain, visible parts')
        if not isinstance(data, str):
            raise RuntimeError(f"{path}: base64, please")
        try:
            files[path] = base64.b64decode(data, validate=True)
        except (binascii.Error, ValueError):
            raise RuntimeError(f"{path}: not base64") from None
        total += len(files[path])
        if total > SKILL_MOST_BYTES:
            raise RuntimeError(f"the files are over {SKILL_MOST_BYTES} bytes")
    for needed in ("skill.toml", "SKILL.md"):
        if needed not in files:
            raise RuntimeError(f"a skill's folder holds {needed}: this one has none")
    return name, files


def _version(files: dict[str, bytes]) -> str:
    said = re.search(rb'^\s*version\s*=\s*"([^"]*)"', files["skill.toml"], re.MULTILINE)
    return said.group(1).decode(errors="replace") if said else "0.0.0"


def _refusing(why: str) -> Callable[[Any], Any]:
    def refuse(request: Any) -> Any:
        raise RuntimeError(why)

    return refuse


def _gaze(bridge: FakeBridge, request: Any) -> dict[str, Any]:
    """body/gaze as crates/body's gaze.rs reads it ({"face": {x, y, size, turned} or null}). A robot
    answers {"sent": true} to anything and drops what it cannot read; this refuses that instead."""
    face = request.get("face") if isinstance(request, dict) else None
    fields = ("x", "y", "size", "turned")
    if not (isinstance(request, dict) and set(request) <= {"face"} and (
        face is None or isinstance(face, dict) and set(face) == set(fields)
        and all(type(face[field]) in (int, float) for field in fields)
    )):
        raise ValueError('a robot would take this and do nothing: body/gaze takes {"face": {x, y, size, turned}} '
                         'numbers, or {"face": null}')
    body = getattr(bridge, "body", None)
    if body is not None:
        body.looks(face)
    return {"sent": True}


class SimServices:
    def __init__(self, bridge: FakeBridge) -> None:
        self.bridge = bridge
        self._lock = threading.Lock()
        self._pushed: dict[str, dict[str, Any]] = {}  # the skills pushed, by name
        self._faces: list[str] = []
        if "services" not in bridge.capabilities:
            return
        have = {service["name"] for service in bridge.services.values()}
        for name, handler in (
            ("body/gaze", lambda request: _gaze(bridge, request)),
            ("skills/call", self._skill_call),
            ("skills/tools", self._skill_tools),
            ("schedule/call", self._schedule),
            ("eyes/who", self._who),
            ("tasks/call", self._tasks),
            ("robot/socket", self._socket),
            ("skills/check", self._check),
            ("skills/push", self._push),
            ("skills/list", self._list),
            ("skills/remove", self._remove),
        ):
            if name not in have:
                bridge.add_service(name, handler)
        for name, service in catalog()["services"].items():  # what the reference says is refused
            if "refused" in service and name not in have:
                bridge.add_service(name, _refusing(service["refused"]))

    def _skill_tools(self, request: Any) -> dict[str, Any]:
        return {"tools": [dict(DANCE)]}

    def _skill_call(self, request: Any) -> dict[str, Any]:
        if request.get("name") != DANCE["name"]:
            return {"ok": False, "error": "pai sim cannot run pushed skills. Use the full virtual lamp or a robot."}
        return {"ok": True, "result": {"next": "Say one short line."}}

    def _schedule(self, request: Any) -> dict[str, Any]:
        """The reads, of an empty schedule; a change is not stood in for."""
        op = request.get("op")
        empty = {"ok": True, "store_id": STORE, "revision": 1}
        if op == "status":
            return {**empty, "pending": 0}
        if op in ("list", "list_set"):
            return {**empty, "items": []}
        return {"ok": False, "error": NOT_SIMULATED}

    def _who(self, request: Any) -> dict[str, Any]:
        """No camera: nobody is there to remember, and only names already forgotten are known."""
        if "remember" in request:
            return {"error": "no_face"}
        if isinstance(request.get("forget"), str):
            return {"forgot": False, "name_id_free": True}
        if request.get("list") is True:
            return {"names": list(self._faces)}
        return {"error": NOT_SIMULATED}

    def _tasks(self, request: Any) -> dict[str, Any]:
        op = request.get("op")
        if op == "targets":
            return {"ok": True, "targets": [{"alias": "lamp", "engine": "hermes"}]}
        if op in ("list", "work_list"):
            return {"ok": True, "tasks": []}
        return {"ok": False, "error": NOT_SIMULATED}

    def _socket(self, request: Any) -> dict[str, Any]:
        path = request.get("path")
        if not isinstance(path, str) or not path.startswith("/"):
            raise RuntimeError("path is the socket's absolute path")
        if path.startswith(OLD_RUN):  # a program written for a lamp that has not migrated
            path = NEW_RUN + path.removeprefix(OLD_RUN)
        if path not in SOCKETS:
            raise RuntimeError(f"{path}: robot/socket reaches only the kit's sockets: {', '.join(SOCKETS)}")
        if "line" not in request:
            raise RuntimeError("line is what to send: JSON, or a string sent as it is")
        line = request["line"]
        if not isinstance(line, dict):
            return {"lines": [{"error": NOT_SIMULATED}]}
        line = {key: value for key, value in line.items() if not (key == "op" and value == "call")}
        handler = next(
            (s["handler"] for s in list(self.bridge.services.values()) if s["name"] == SOCKETS[path]), None
        )
        if handler is None:
            raise RuntimeError("no such socket")
        return {"lines": [handler(line)]}

    def _check(self, request: Any) -> dict[str, Any]:
        name, files = _skill_folder(request)
        return {"ok": True, "said": f"{name} {_version(files)}: ready to push."}

    def _push(self, request: Any) -> dict[str, Any]:
        name, files = _skill_folder(request)
        digest = hashlib.sha256()
        for path in sorted(files):
            digest.update(path.encode() + b"\0" + files[path] + b"\0")
        now = time.time()
        skill = {"name": name, "version": _version(files), "sha256": digest.hexdigest()}
        with self._lock:
            self._pushed[name] = {
                **skill, "tool": None, "on": True, "loads": None,
                "pushed_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(now)),
                "pushed_at_unix_ms": int(now * 1000),
            }
        return {
            "ok": True,
            "skill": {**skill, "on": True, "held": None, "asks": [], "shown": []},
            "said": "pai sim stores this skill but cannot run it. Use the full virtual lamp or a robot.",
        }

    def _list(self, request: Any) -> dict[str, Any]:
        with self._lock:
            return {"ok": True, "skills": [dict(self._pushed[name]) for name in sorted(self._pushed)]}

    def _remove(self, request: Any) -> dict[str, Any]:
        name = request.get("name")
        if not isinstance(name, str) or not SKILL_NAME.fullmatch(name):
            return {"ok": False, "error": SKILL_NAME_SAID}
        with self._lock:
            if self._pushed.pop(name, None) is None:
                return {"ok": False, "error": f"no skill {name} was pushed from the developer kit"}
        return {"ok": True, "said": f"removed {name}: a running pai-skills lets it go within 2 s"}
