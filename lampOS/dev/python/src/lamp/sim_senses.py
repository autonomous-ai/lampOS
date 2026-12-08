"""What ``lm sim`` says by itself, as often as a lamp does, so a program (or ROS) that reads it has
something to read. None of it is sensed: camera/jpeg is a still test picture twice a second,
ears/level a quiet room ten times a second, and light/state the kept light once a second."""

from __future__ import annotations

import threading
import time

from .testing import FakeBridge

EVERY = 0.5
# A 320 by 240 JPEG: colour bars and the words "simulated lamp, no camera here: a test picture".
CARD = (
    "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"
)


# A quiet room: 2 dB over its floor, never the lamp's own voice.
QUIET = {"level_db": -58.0, "floor_db": -60.0, "own_voice": False}
HEARS_EVERY, LIGHT_EVERY = 0.1, 1.0


def ears_and_light(bridge: FakeBridge) -> None:
    """ears/level and light/state, at a lamp's rates. Once someone publishes ears/level, the quiet
    room stops: theirs stays the kept value, for a program started after (models.md)."""
    played = threading.Event()
    bridge.on_publish.append(lambda topic, payload: played.set() if topic == "ears/level" else None)

    def hear() -> None:
        while not bridge._closed.wait(HEARS_EVERY) and not played.is_set():
            bridge.emit("ears/level", dict(QUIET), keep=True)

    def light() -> None:
        while not bridge._closed.wait(LIGHT_EVERY):
            with bridge.lock:
                kept = bridge.kept.get("light/state")
            if kept is not None:
                bridge.emit("light/state", kept)

    threading.Thread(target=hear, name="simulated ears", daemon=True).start()
    threading.Thread(target=light, name="simulated light's word", daemon=True).start()


def camera(bridge: FakeBridge) -> None:
    def send() -> None:
        while not bridge._closed.wait(EVERY):
            now = time.time()
            stamp = {"sec": int(now), "nsec": int(now % 1 * 1e9)}
            bridge.emit("camera/jpeg", {"timestamp": stamp, "frame_id": "camera", "data": CARD, "format": "jpeg"})

    threading.Thread(target=send, name="simulated camera", daemon=True).start()
