"""``pai sim app FOLDER``: run a Store app's folder against the running pai sim, with its grants.

DRAFT (sdk/docs/one-library.md, #11396). The app's ``app.json`` names its entry (``runtime.entry``,
a module under ``src/``), its ``grants`` and its ``topics`` (``{"read": [...], "publish": [...]}``).
This serves the app socket as pai-control will (pai.fake_control's contract) and runs the entry
with ``PAI_APP_SOCKET`` set, so the app's ``pai.connect()`` is in app mode. Behind the socket is
the running pai sim: granted topics come from it and go to it (Mirror shows them), and ``say``,
``light`` and ``gesture`` are carried out by it. Anything not granted is refused ``no_grant``.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import threading
from pathlib import Path
from typing import Any

from .fake_control import FakeControl


class SimControl(FakeControl):
    """The app socket, backed by a connection to the running pai sim."""

    def __init__(self, manifest: dict[str, Any], lamp: Any):
        self.lamp = lamp
        self._listening: list[Any] = []
        super().__init__(manifest)

    def on_subscribe(self, topic: str) -> None:
        listener = self.lamp.listen(topic)
        self._listening.append(listener)

        def relay() -> None:
            try:
                for msg in listener:
                    self.emit(topic, msg)
            except Exception:  # closed with the app's run
                pass

        threading.Thread(target=relay, name=f"pai-sim-app {topic}", daemon=True).start()

    def on_publish(self, topic: str, msg: Any, latest: bool) -> None:
        self.lamp.publish(topic, msg, latest=latest)

    def on_op(self, op: str, request: dict[str, Any]) -> None:
        if op == "say":
            self.lamp.say(request.get("text", ""))
        elif op == "light":
            for_ms = request.get("for_ms") or 10_000
            self.lamp.light(request.get("colour", "warm"), request.get("level", 3), for_ms / 1000, wait=False)
        elif op == "gesture":
            self.lamp.gesture(request.get("name", "nod"))

    def close(self) -> None:
        for listener in self._listening:
            try:
                listener.close()
            except Exception:
                pass
        super().close()


def manifest_of(folder: Path) -> dict[str, Any]:
    path = folder / "app.json"
    if not path.is_file():
        raise ValueError(f"{folder} has no app.json")
    manifest = json.loads(path.read_text())
    entry = (manifest.get("runtime") or {}).get("entry")
    if not isinstance(entry, str) or not entry:
        raise ValueError("app.json has no runtime.entry (a module under src/, such as main)")
    return manifest


def run(folder: Path, lamp: Any, out: Any = None) -> int:
    """Run the app in ``folder`` against ``lamp`` (a connection to the running pai sim) until it ends."""
    manifest = manifest_of(folder)
    entry = manifest["runtime"]["entry"]
    with SimControl(manifest, lamp) as control:
        env = dict(os.environ, PAI_APP_SOCKET=control.path, PAI_APP=str(manifest.get("name", folder.name)))
        env.pop("ROBOT", None)  # an app has no bridge: only its socket
        src = folder / "src"
        env["PYTHONPATH"] = os.pathsep.join(p for p in (str(src if src.is_dir() else folder), env.get("PYTHONPATH")) if p)
        process = subprocess.run([sys.executable, "-u", "-m", entry], cwd=folder, env=env, stdout=out, stderr=out)
        return process.returncode
