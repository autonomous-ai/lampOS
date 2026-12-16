"""``pai sim``'s lines of what the simulated robot does, since nothing moves (and it may be silent): a gesture or
move it plays or drops, what it says, and its light as it changes. Devx round 3 (8 Dec): three
developers could not see it nod."""

from __future__ import annotations

import contextlib
import queue
import threading
import time
from typing import Any, TextIO

from .client import _MOVE_WAY
from .testing import GESTURE_SECONDS, FakeBridge

GESTURES = {
    "nod": "nods", "headshake": "shakes its head", "greeting": "greets",
    "laugh": "laughs", "shy": "turns shy", "stretching": "stretches",
}
# A move frame's joints in order, as words for a positive and a negative offset.
JOINT_WORDS = (("looks up", "looks down"), ("tilts", "tilts back"), ("turns right", "turns left"),
               ("shoulder +", "shoulder -"), ("elbow +", "elbow -"))
LINES = 100  # waiting to be written; more are lost, so a reader who stopped never stops the robot


def _plain(value: Any) -> str:
    """A program's own words on one line: no control characters reach the terminal."""
    text = "".join(char if char.isprintable() else " " for char in str(value))
    return text if len(text) <= 200 else text[:197] + "..."


def _light(light: Any) -> str:
    if not light.get("on"):
        return "light off"
    return _plain(f"light {light.get('colour')}, level {light.get('level')}")


def _moves(move: Any) -> str:
    """How long a move sent whole takes and how far it takes each joint, in degrees from standing
    (its frames are in encoder counts, 4096 a turn, with the
    body's own signs); nothing when it is not that shape."""
    try:
        frames, step_ms = move["frames"], move["step_ms"]
        seconds = (len(frames) - 1) * step_ms / 1000
        said = []
        for joint, (more, less) in enumerate(JOINT_WORDS):
            degrees = [_MOVE_WAY[joint] * frame[joint] * 360 / 4096 for frame in frames]  # as pai move's
            most = ((more, round(max(degrees))), (less, round(-min(degrees))))
            ways = [f"{words}{'' if words[-1] in '+-' else ' '}{far}°" for words, far in most if far > 0]
            if ways:
                said.append(" and ".join(ways))
        return f" ({seconds:.1f} s)" + (": " + ", ".join(said) if said else "")
    except (KeyError, TypeError, ValueError, IndexError):
        return ""


def show(bridge: FakeBridge, out: TextIO) -> None:
    """Writes a line to ``out`` for each thing the robot on ``bridge`` does from now on. Call once
    its body and ring are there."""
    waiting: queue.Queue[str] = queue.Queue(LINES)

    def write() -> None:
        while True:
            line = waiting.get()
            with contextlib.suppress(OSError, ValueError):  # closed: nobody reads
                print(f"sim: {line}", file=out, flush=True)

    threading.Thread(target=write, name="simulated robot's lines", daemon=True).start()

    def say(line: str) -> None:
        with contextlib.suppress(queue.Full):
            waiting.put_nowait(line)

    drawn = [_light(bridge.kept.get("light/drawn") or bridge.kept.get("light/state") or {})]
    emit = bridge.emit
    sent: dict[str, str] = {}  # each move's words, by its name, for when it begins

    def emitted(topic: str, payload: Any, *args: Any, **kwargs: Any) -> Any:
        if topic == "light/drawn" and isinstance(payload, dict):
            now = _light(payload)
            if now != drawn[0]:  # said again about every second: only a change
                drawn[0] = now
                say(now)
        elif topic == "body/gesture" and isinstance(payload, dict) and payload.get("name") != "idle":
            name, state = payload.get("name"), payload.get("state")
            does = GESTURES.get(name) if isinstance(name, str) else None
            if state == "began" and does:
                say(f"{does} ({GESTURE_SECONDS[name]:.1f} s)")
            elif state == "began":
                say(f'plays the move "{_plain(name)}"{sent.get(str(name), "")}')
            elif state == "dropped":
                why = payload.get("reason") or str(payload.get("why") or "").removeprefix("dropped: ")
                say(_plain(f'does not play "{name}"' + (f": {why}" if why else "")))
        return emit(topic, payload, *args, **kwargs)

    bridge.emit = emitted  # type: ignore[method-assign]
    for service in bridge.services.values():
        if service["name"] == "voice/say":
            service["handler"] = _saying(service["handler"], say)
        elif service["name"] == "body/mood":
            service["handler"] = _feeling(_noting(service["handler"], sent), say)
        elif service["name"] == "body/gaze":
            service["handler"] = _gazing(service["handler"], bridge, say)


def _noting(answer: Any, sent: dict[str, str]) -> Any:
    def noted(request: Any) -> Any:
        move = request.get("move") if isinstance(request, dict) else None
        if isinstance(move, dict) and isinstance(move.get("name"), str):
            if len(sent) >= LINES:
                sent.clear()
            sent[move["name"]] = _moves(move)
        return answer(request)

    return noted


MOODS = {"listening": "listens: head up and tilted", "thinking": "thinks: looks away and up",
         "speaking": "speaks: back to the person", "reading": "reads: head down", "resting": "rests"}


def _feeling(answer: Any, say: Any) -> Any:
    last = ["resting", 0.0]  # a mood is said over and over: a line when it changes or comes back

    def felt(request: Any) -> Any:
        answered = answer(request)  # a mood the body cannot read is refused, and not written
        mood = request.get("mood") if isinstance(request, dict) else None
        if mood in MOODS:
            now = time.monotonic()
            if mood != last[0] or (now - last[1] > 1.5 and mood != "resting"):
                say(MOODS[mood])
            last[:] = mood, now
        return answered

    return felt


def _gazing(answer: Any, bridge: FakeBridge, say: Any) -> Any:
    last = [""]

    def gazed(request: Any) -> Any:
        answered = answer(request)
        body, face = getattr(bridge, "body", None), request.get("face")
        if body is not None:
            if face is None:
                line = "lets the face go"
            elif body.mood_now(time.monotonic()) in ("listening", "speaking") and not body.folded:
                line = "looks at the face"
            else:
                line = "does not look: it follows a face only while listening or speaking"
            if line != last[0]:
                say(line)
                last[0] = line
        return answered

    return gazed


def _saying(answer: Any, say: Any) -> Any:
    def said(request: Any) -> Any:
        if isinstance(request, dict):
            for field in ("note", "text", "from", "sound", "clip", "recording", "cue"):
                words = request.get(field)
                if words is None:
                    continue
                if field in ("note", "text") and isinstance(words, str):
                    # As it starts, not once said: a robot's time later reads as nothing happening.
                    if words.strip() and len(words.encode()) <= 900:
                        say(f"says: {_plain(words)}")
                else:
                    say(f"plays the {field} {_plain(words)}")
                break
        return answer(request)

    return said
