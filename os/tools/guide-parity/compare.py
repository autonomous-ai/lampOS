"""Do two recordings of one program say the same thing? A list of differences, empty when they match.

Same actions in the same order; numbers in a pose within 3 degrees; words a model made compared by
shape (spoke, length band, script), fixed words exactly; gaps between actions within max(0.5 s,
20 %); a move's step within 20 ms or 2 %; the same exit; joints within 3 degrees and the same light at the end.
"""

from __future__ import annotations

import math
import re
from typing import Any

DEGREES = 3.0
VOLATILE = {"id", "stamp", "stamp_ns", "time", "time_ns", "at_ns", "at_us", "until_us",
            "clock_id"}  # the lamp's boot id  # differ by run, say nothing
# A run's own ids, in a name or a value; a light claim's source ends `#<6 hex>-<n>`, the kit's per-run mark.
RANDOM = re.compile(r"(?<![0-9a-f])[0-9a-f]{8,}(?![0-9a-f])|(?<=#)[0-9a-f]{6}-\d+")
CLOCK = re.compile(r"\b(?:[01]\d|2[0-3]):[0-5]\d\b")  # the time of day a program puts in a prompt
POSE_KEYS = {"base_yaw", "shoulder", "elbow", "head_roll", "head_pitch", "pitch", "roll", "yaw"}


LINK_S = 0.15  # seconds one `pai` command costs more to a real lamp than to a container (runs/link-cost/README.md)


def normal(value: Any) -> Any:
    """A recording without what is new on every run: random ids, and keys that only say when."""
    if isinstance(value, dict):
        return {k: normal(v) for k, v in value.items() if k not in VOLATILE}
    if isinstance(value, list):
        return [normal(v) for v in value]
    if isinstance(value, str):
        return CLOCK.sub("HH:MM", RANDOM.sub("#", value))
    return value


def shape(text: str) -> dict[str, str]:
    """A model's words, as compared: how long, and in what script."""
    words = len(text.split())
    band = "none" if words == 0 else "short" if words <= 12 else "medium" if words <= 40 else "long"
    letters = [c for c in text if c.isalpha()]
    latin = sum(1 for c in letters if ord(c) < 0x250 or 0x1E00 <= ord(c) <= 0x1EFF)
    return {"model_words": band, "script": "latin" if latin * 2 >= len(letters) else "other"}


def _same(a: Any, b: Any, key: str, path: str, found: list[str]) -> None:
    if isinstance(a, dict) and isinstance(b, dict):
        for k in sorted((set(a) | set(b)) - VOLATILE):
            if k not in a or k not in b:
                found.append(f"{path}.{k}: only on the {'virtual' if k in a else 'real'} side")
            else:
                _same(a[k], b[k], k, f"{path}.{k}", found)
    elif isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            found.append(f"{path}: {len(a)} items virtual, {len(b)} real")
        for i, (x, y) in enumerate(zip(a, b)):
            _same(x, y, key, f"{path}[{i}]", found)
    elif (key in POSE_KEYS and isinstance(a, (int, float)) and isinstance(b, (int, float))):
        if abs(a - b) > DEGREES:
            found.append(f"{path}: {a} virtual, {b} real (more than {DEGREES} degrees)")
    elif key == "step_ms" and isinstance(a, (int, float)) and isinstance(b, (int, float)):
        if abs(a - b) > max(20, 0.02 * max(a, b)):  # a beat a program measured, or its own fixed one
            found.append(f"{path}: {a} virtual, {b} real (more than 20 ms and 2 %)")
    elif a != b:
        found.append(f"{path}: {a!r} virtual, {b!r} real")


def _one_repeat_less(a: list, b: list, edge: str) -> tuple[list, list]:
    """``a`` and ``b``, one longer than the other by one: without that one when it is ``edge`` said again, the same
    as the action before it, and the two then say the same actions; else as they were."""
    said = lambda x: (x["kind"], x["name"], x["payload"])  # noqa: E731
    longer, shorter = (a, b) if len(a) > len(b) else (b, a)
    i = next((i for i, (x, y) in enumerate(zip(longer, shorter)) if said(x) != said(y)), len(shorter))
    cut = longer[:i] + longer[i + 1:]
    if (i and f"{longer[i]['kind']} {longer[i]['name']}" == edge and said(longer[i]) == said(longer[i - 1])
            and [said(x) for x in cut] == [said(x) for x in shorter]):
        return (cut, b) if longer is a else (a, cut)
    return a, b


def compare(virtual: dict[str, Any], real: dict[str, Any], tick: float = 0.0,
            link: float = 0.0, commands: tuple[int, ...] = (), edge: str = "") -> list[str]:
    """``tick``: how often the program looks at the world, so a gap may be one look longer or shorter.
    ``link`` and ``commands``: a program that is a list of `pai` commands pays, for each command, what it costs to
    reach a real lamp over a network and does not on a container on the same computer: ``commands[i]`` pai commands
    run in the gap before action ``i``, and the real gap may be longer than the virtual one by ``link`` seconds each
    (never the other way: a real gap shorter than the virtual one gets no allowance).
    ``edge``: an action the program repeats while something lasts, so one side may have said it once more in a row."""
    found: list[str] = []
    a, b = virtual["actions"], real["actions"]
    names = lambda actions: [f"{x['kind']} {x['name']}" for x in actions]  # noqa: E731
    if edge and abs(len(a) - len(b)) == 1:
        a, b = _one_repeat_less(a, b, edge)
    if names(a) != names(b):
        i = next((i for i, (x, y) in enumerate(zip(names(a), names(b))) if x != y), min(len(a), len(b)))
        one = lambda side: names(side)[i] if i < len(side) else "nothing"  # noqa: E731
        return [f"actions: {len(a)} virtual, {len(b)} real; first differ at [{i}]: {one(a)} virtual, {one(b)} real"]
    for i, (x, y) in enumerate(zip(a, b)):
        _same(x["payload"], y["payload"], "", f"actions[{i}] {x['name']}", found)
        if i:
            gap_a, gap_b = x["t"] - a[i - 1]["t"], y["t"] - b[i - 1]["t"]
            allowed = max(0.5, 0.2 * max(gap_a, gap_b), tick + 0.1 if tick else 0.0)
            if gap_b > gap_a and i - 1 < len(commands):
                allowed += link * commands[i - 1]  # the real lamp's longer gap, by what its link costs a command
            if abs(gap_a - gap_b) > allowed:
                found.append(f"actions[{i}] {x['name']}: after {gap_a:.2f} s virtual, {gap_b:.2f} s real"
                             f" (allowed {allowed:.2f} s)")
    if virtual["exit"] != real["exit"]:
        found.append(f"exit: {virtual['exit']!r} virtual, {real['exit']!r} real")
    end_a, end_b = virtual["end"], real["end"]
    ja, jb = end_a.get("joints"), end_b.get("joints")
    if (ja is None) != (jb is None):
        found.append(f"joints: said only by the {'virtual' if jb is None else 'real'} lamp")
    elif ja is not None:
        for name in sorted(set(ja) | set(jb)):
            if name not in ja or name not in jb or abs(math.degrees(ja[name] - jb[name])) > DEGREES:
                found.append(f"joint {name} at the end: {ja.get(name)} virtual, {jb.get(name)} real radians"
                             f" (allowed {DEGREES} degrees)")
    seen = lambda light: light and {k: light.get(k) for k in ("on", "colour")}  # noqa: E731 (level is the person's)
    _same(seen(end_a.get("light")), seen(end_b.get("light")), "light", "light at the end", found)
    return found
