"""Light requests at skill priority. A session may release only its own claims."""

import logging
import math
import re
import secrets
import time
from threading import Lock, Timer

# lamp_msgs::Light::TINTS. Readers without pixel support see the nearest named colour.
TINTS = {
    "yellow": (1, 0.8, 0),
    "red": (1, 0, 0),
    "green": (0, 1, 0.12),
    "blue": (0, 0.22, 1),
    "cyan": (0, 0.9, 1),
    "purple": (0.62, 0, 1),
    "orange": (1, 0.34, 0),
    "pink": (1, 0.22, 0.42),
    "white": (1, 0.88, 0.72),
    "warm": (1, 0.55, 0),
}
PERIOD = {"breathe": 6000, "pulse": 4000, "candle": 1500}


def pixels_request(values, brightness, fade_ms):
    if len(values) != 32 or any(not re.fullmatch("#[0-9a-fA-F]{6}", v) for v in values):
        raise ValueError("use 32 #rrggbb colours")
    if not 0 <= brightness <= 100:
        raise ValueError("brightness must be 0 to 100")
    pixels = [[(n * brightness + 50) // 100 for n in bytes.fromhex(v[1:])] for v in values]
    peak = max(map(max, pixels))
    sums = list(map(sum, zip(*pixels)))
    tint = [n / max(1, max(sums)) for n in sums]
    colour = min(TINTS, key=lambda name: math.dist(TINTS[name], tint)) if peak else "warm"
    light = {"on": bool(peak), "colour": colour, "level": max(1, round(peak * 5 / 255))}
    request = {"pixels": pixels, "light": light}
    if fade_ms is not None:
        if not 1000 <= fade_ms <= 60000:
            raise ValueError("fade_ms must be 1000 to 60000")
        request["fade_ms"] = fade_ms
    return request


class Lights:
    def __init__(self, lamp):
        self.lamp = lamp
        self.lock = Lock()
        self.glow = self.timer = self.custom = None
        self.source = "skill:lamp-mcp#" + secrets.token_hex(8)

    def _publish(self, request, duration):
        state = self.lamp.latest("expression/state")
        stamp = state.get("stamp") if isinstance(state, dict) else None
        if not isinstance(stamp, dict) or not stamp.get("clock_id") or type(stamp.get("at_us")) is not int:
            raise ValueError("light/request needs the robot clock from expression/state")
        claim = {
            "source": self.source,
            "priority": "skill",
            "clock_id": stamp["clock_id"],
            "until_us": stamp["at_us"] + int(min(30, duration) * 1_000_000),
        }
        self.lamp.publish("light/request", {**request, "claim": claim})
        self.lamp.flush()

    def _renew(self, request, end):
        with self.lock:
            if self.custom is request and end > time.monotonic():
                try:
                    self._hold(request, end)
                except Exception:
                    logging.getLogger(__name__).exception(
                        "Could not renew light. Its last claim will expire."
                    )

    def _hold(self, request, end):
        remaining = max(0, end - time.monotonic())
        self._publish(request, remaining)
        self.custom = request
        if remaining > 30:
            self.timer = Timer(20, self._renew, (request, end))
            self.timer.daemon = True
            self.timer.start()

    def _release(self):
        if self.timer:
            self.timer.cancel()
            self.timer = None
        if self.glow:
            self.glow.release()
            self.glow = None
        if self.custom:
            self._publish(self.custom, 0)
            self.custom = None

    def release(self):
        with self.lock:
            self._release()

    def show(self, colour, level, for_ms, pattern=None, keep_for_s=None, request=None):
        if colour not in TINTS or not 1 <= level <= 5 or not 1 <= for_ms <= 30000:
            raise ValueError("choose a named colour, level 1 to 5 and for_ms 1 to 30000")
        seconds = for_ms / 1000 if keep_for_s is None else keep_for_s
        if keep_for_s is not None and not 1 <= seconds <= 600:
            raise ValueError("keep_for_s must be 1 to 600")
        if pattern:
            if pattern not in PERIOD or level < (3 if pattern == "candle" else 2):
                raise ValueError("candle needs level 3 or higher, breathe and pulse need 2 or higher")
            request = {
                "light": {"on": True, "level": level, "colour": colour},
                "pattern": {"kind": pattern, "low": 1, "period_ms": PERIOD[pattern]},
            }
        with self.lock:
            self._release()
            if request:
                self._hold(request, time.monotonic() + seconds)
                return {"requested": True, "shown": None, "seconds": seconds}
            self.glow = self.lamp.light(colour, level, seconds, source=self.source)
            return {"requested": True, "shown": self.glow.shown, "seconds": seconds}
