"""The three shipped feelings, matching the control choreography in os/crates/control/src/feelings.rs."""

import json
import math
from importlib.resources import files

from pai.errors import UnknownTopic

from .lights import TINTS
from .motion import degrees

FEELINGS = {
    "glad": ("glad-lift", 12000, 6000),
    "lively": ("perk", 8000, 4000),
    "low": ("low-droop", 20000, None),
}


def scaled(name, strength):
    if not 0 <= strength <= 1:
        raise ValueError("strength must be between 0 and 1")
    step = min(4, math.floor(strength * 8 + 0.5))
    if not step:
        return None
    move = json.loads(files(__package__).joinpath(f"{name}.json").read_bytes())
    if step == 4:
        return move
    if name == "low-droop":
        step = max(3, step)
    move["name"] += f"-{step * 25}"
    # Preserve the return past rest, including the lift out of a droop.
    for i, column in enumerate(zip(*move["frames"])):
        peak = max(reversed(column), key=abs)
        for frame in move["frames"]:
            if frame[i] * peak > 0:
                magnitude = (abs(frame[i]) * step + 2) // 4
                frame[i] = magnitude if peak > 0 else -magnitude
    return move


def express(lamp, lights, feeling, strength):
    name, duration, breath = FEELINGS[feeling]
    move = scaled(name, strength)
    try:
        now = lamp.latest("light/state")
    except UnknownTopic:
        now = None
    lights.release()
    answer = {"motion": None, "light": "light unknown or off"}
    if move:
        answer["motion"] = lamp.move(degrees(move["frames"]), move["step_ms"], name=move["name"], wait=False)
    if not isinstance(now, dict) or now.get("on") is not True:
        return answer
    level, colour = now.get("level"), now.get("colour")
    if colour not in TINTS or type(level) is not int or not 1 <= level <= 5:
        return answer
    if level == 1 and (not breath or colour != "white"):
        answer["light"] = "already dimmest"
        return answer
    if colour == "white":
        colour = "warm"
    low = max(1, level - 1)
    request = {"light": {"on": True, "colour": colour, "level": level if breath else low}}
    if breath and low < level:
        request["pattern"] = {"kind": "breathe", "period_ms": breath, "low": low}
    answer["light"] = lights.show(colour, level, duration, request=request)
    return answer
