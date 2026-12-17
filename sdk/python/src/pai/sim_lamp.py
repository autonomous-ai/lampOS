"""The simulated lamp's name and skin, kept on disk in the kit's config folder (beside ``pai use``'s
robot), so a new browser shows the same lamp and a program can read its name. ``sim/lamp``:
``{}`` reads them; ``{"name": ..., "skin": ...}`` saves them, and with ``"introduce": true`` the lamp
says its name, the first time they are saved. ``"hears": true`` says the page has the microphone:
the lamp then says that it can hear, once ever."""

from __future__ import annotations

import json
import os
import re
import tempfile
import threading
from pathlib import Path
from typing import Any

from .testing import FakeBridge

MOST_NAME = 28  # Mirror's own limit (customize/preferences.ts)
_UNSEEN = re.compile("[\x00-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]")
_lock = threading.Lock()


def file() -> Path:
    home = os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config"
    return Path(home) / "pai" / "sim-lamp.json"


def _kept() -> dict[str, Any] | None:
    try:
        kept = json.loads(file().read_text(encoding="utf-8"))
        name, skin = kept["name"], kept["skin"]
    except (OSError, ValueError, KeyError, TypeError):
        return None
    if not isinstance(name, str) or not isinstance(skin, str):
        return None
    return {"name": name, "skin": skin, "heard": kept.get("heard") is True}


def read() -> dict[str, Any]:
    kept = _kept()
    if kept is None:
        return {"saved": False, "name": None, "skin": None}
    return {"saved": True, "name": kept["name"], "skin": kept["skin"]}


def _write(kept: dict[str, Any]) -> None:
    path = file()
    temporary = None
    try:
        path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        handle, temporary = tempfile.mkstemp(dir=path.parent, prefix=".sim-lamp-")
        with os.fdopen(handle, "w", encoding="utf-8") as out:
            json.dump(kept, out)
        os.replace(temporary, path)
    except OSError as error:
        raise ValueError(f"could not save it: {error.strerror or error}") from None
    finally:
        if temporary and os.path.exists(temporary):
            os.unlink(temporary)


def serve(bridge: FakeBridge, request: Any) -> dict[str, Any]:
    if not request:
        return read()
    if not isinstance(request, dict):
        raise ValueError('a request is {} or {"name": ..., "skin": ...}')
    say: list[str] = []
    with _lock:
        kept = _kept()
        if "name" in request or "skin" in request:
            name, skin = request.get("name"), request.get("skin")
            name = " ".join(_UNSEEN.sub(" ", name).split())[:MOST_NAME].strip() if isinstance(name, str) else ""
            if not name:
                raise ValueError(f"name is 1 to {MOST_NAME} characters")
            if not isinstance(skin, str) or not re.fullmatch("[a-z0-9-]{1,40}", skin):
                raise ValueError('skin is a skin\'s id, such as "walnut", or "original"')
            if kept is None and request.get("introduce") is True:
                say.append(f"hello there, my name is {name}")
            kept = {"name": name, "skin": skin, "heard": bool(kept and kept["heard"])}
            changed = True
        else:
            changed = False
        if request.get("hears") is True and kept is not None and not kept["heard"]:
            say.append("I can hear you, loud and clear")
            kept["heard"] = changed = True
        if changed and kept is not None:
            _write(kept)
    for words in say:
        bridge.emit("voice/said", {"text": words, "finished": True})
    return read()
