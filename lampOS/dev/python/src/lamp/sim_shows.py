"""``lm sim``'s lines of what the simulated lamp does, since nothing moves or speaks: a gesture or
move it plays or drops, what it says, and its light as it changes. Devx round 3 (8 Dec): three
developers could not see it nod."""

from __future__ import annotations

import contextlib
import queue
import threading
from typing import Any, TextIO

from .testing import FakeBridge

GESTURES = {
    "nod": "nods", "headshake": "shakes its head", "greeting": "greets",
    "laugh": "laughs", "shy": "turns shy", "stretching": "stretches",
}
LINES = 100  # waiting to be written; more are lost, so a reader who stopped never stops the lamp


def _plain(value: Any) -> str:
    """A program's own words on one line: no control characters reach the terminal."""
    text = "".join(char if char.isprintable() else " " for char in str(value))
    return text if len(text) <= 200 else text[:197] + "..."


def _light(light: Any) -> str:
    if not light.get("on"):
        return "light off"
    return _plain(f"light {light.get('colour')}, level {light.get('level')}")


def show(bridge: FakeBridge, out: TextIO) -> None:
    """Writes a line to ``out`` for each thing the lamp on ``bridge`` does from now on. Call once
    its body and ring are there."""
    waiting: queue.Queue[str] = queue.Queue(LINES)

    def write() -> None:
        while True:
            line = waiting.get()
            with contextlib.suppress(OSError, ValueError):  # closed: nobody reads
                print(f"sim: {line}", file=out, flush=True)

    threading.Thread(target=write, name="simulated lamp's lines", daemon=True).start()

    def say(line: str) -> None:
        with contextlib.suppress(queue.Full):
            waiting.put_nowait(line)

    drawn = [_light(bridge.kept["light/drawn"] if "light/drawn" in bridge.kept else bridge.kept["light/state"])]
    emit = bridge.emit

    def emitted(topic: str, payload: Any, *args: Any, **kwargs: Any) -> Any:
        if topic == "light/drawn" and isinstance(payload, dict):
            now = _light(payload)
            if now != drawn[0]:  # said again about every second: only a change
                drawn[0] = now
                say(now)
        elif topic == "body/gesture" and isinstance(payload, dict) and payload.get("name") != "idle":
            name, state = payload.get("name"), payload.get("state")
            does = GESTURES.get(name) if isinstance(name, str) else None
            if state == "began":
                say(does or f'plays the move "{_plain(name)}"')
            elif state == "dropped":
                why = payload.get("reason") or str(payload.get("why") or "").removeprefix("dropped: ")
                say(_plain(f'does not play "{name}"' + (f": {why}" if why else "")))
        return emit(topic, payload, *args, **kwargs)

    bridge.emit = emitted  # type: ignore[method-assign]
    for service in bridge.services.values():
        if service["name"] == "voice/say":
            service["handler"] = _saying(service["handler"], say)


def _saying(answer: Any, say: Any) -> Any:
    def said(request: Any) -> Any:
        if isinstance(request, dict):
            for field in ("note", "text", "from", "sound", "clip", "recording", "cue"):
                words = request.get(field)
                if words is None:
                    continue
                if field in ("note", "text") and isinstance(words, str):
                    # As it starts, not once said: a lamp's time later reads as nothing happening.
                    if words.strip() and len(words.encode()) <= 900:
                        say(f"says: {_plain(words)}")
                else:
                    say(f"plays the {field} {_plain(words)}")
                break
        return answer(request)

    return said
