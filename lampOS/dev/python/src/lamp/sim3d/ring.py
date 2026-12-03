"""Arbitrate temporary requests over the person's lasting light, on the simulator's clock."""

from dataclasses import dataclass

from .world import checked_light

PRIORITIES = ("idle", "skill", "conversation", "safety", "person")
PATTERN_MS = {"breathe": (4000, 12000), "candle": (1000, 4000), "pulse": (3000, 6000)}


def integer_in(value, low, high):
    return type(value) is int and low <= value <= high


def check_effects(request, light):
    # Like a native ring without pixel/pattern output, display their representative steady light.
    fade = request.get("fade_ms")
    if fade is not None and not integer_in(fade, 1000, 60000):
        raise ValueError("invalid fade_ms")
    pattern, pixels = request.get("pattern"), request.get("pixels")
    if pixels is not None and (
        pattern is not None
        or not isinstance(pixels, list)
        or len(pixels) != 32
        or any(
            not isinstance(rgb, list) or len(rgb) != 3 or any(not integer_in(v, 0, 255) for v in rgb)
            for rgb in pixels
        )
    ):
        raise ValueError("invalid light pixels")
    if pattern is not None:
        kind = pattern.get("kind") if isinstance(pattern, dict) else None
        if not isinstance(kind, str) or kind not in PATTERN_MS or not light["on"]:
            raise ValueError("invalid light pattern")
        low = pattern.get("low")
        if (
            not integer_in(pattern.get("period_ms"), *PATTERN_MS[kind])
            or not integer_in(low, 1, 5)
            or (kind == "breathe" and low >= light["level"])
            or (kind == "candle" and light["level"] < 3)
            or (kind == "pulse" and light["level"] < 2)
        ):
            raise ValueError("invalid light pattern bounds")


@dataclass
class Held:
    priority: int
    order: int
    until: int
    light: dict


class Ring:
    def __init__(self, clock_id, initial):
        self.clock_id = clock_id
        self.person = initial.copy()
        self.held = {}
        self.order = 0
        self.person_order = 0

    def command(self, value):
        self.person = checked_light(value)
        self.order += 1
        self.person_order = self.order

    def request(self, value, now):
        claim = value.get("claim")
        if not isinstance(claim, dict):
            raise TypeError("expected a light claim")
        source, priority, until = claim.get("source"), claim.get("priority"), claim.get("until_us")
        if (
            not isinstance(source, str)
            or not 1 <= len(source.encode()) <= 64
            or not source.isprintable()
            or priority not in PRIORITIES
            or not integer_in(until, 0, 2**64 - 1)
        ):
            raise ValueError("invalid light claim")
        light = checked_light(value.get("light"))
        check_effects(value, light)
        if claim.get("clock_id") != self.clock_id:
            return
        self.expire(now)
        old = self.held.pop(source, None)
        if not 0 < until - now <= 30_000_000 or len(self.held) >= 16:
            return
        self.order += 1
        self.held[source] = Held(PRIORITIES.index(priority), old.order if old else self.order, until, light)

    def expire(self, now):
        for source in [source for source, held in self.held.items() if held.until <= now]:
            del self.held[source]

    def shown(self, now):
        """The request the ring shows, as (source, light), or None for the person's own light."""
        self.expire(now)
        eligible = ((s, h) for s, h in self.held.items() if h.priority == 4 or h.order > self.person_order)
        winner = max(eligible, key=lambda each: (each[1].priority, each[1].order), default=None)
        return (winner[0], winner[1].light) if winner else None

    def drawn(self, now):
        shown = self.shown(now)
        return shown[1] if shown else self.person
