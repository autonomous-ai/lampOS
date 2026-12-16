"""What the room does while a program runs, the same on the virtual lamp and a real one.

A scenario owns some sensed topics: the relay drops the lamp's own messages on them and sends the
scenario's to the program only. Its clock starts when the program first subscribes to one of them.
`say(topic, payload)` sends a message; `wait(seconds)` is False once the run has ended.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Callable


@dataclass(frozen=True)
class Scenario:
    owns: dict[str, str]  # topic -> schema name
    run: Callable


SCENARIOS: dict[str, Scenario] = {}


def scenario(name: str, owns: dict[str, str]) -> Callable:
    def add(run: Callable) -> Callable:
        SCENARIOS[name] = Scenario(owns, run)
        return run

    return add


PRESENCE = {"room/presence": "lamp_msgs/RoomPresence"}
DESK = {**PRESENCE, "room/activity": "lamp_msgs/RoomActivity"}


@scenario("arrive", owns=PRESENCE)
def arrive(say: Callable, wait: Callable) -> None:
    """An empty desk, then somebody sits down after 3 s and stays."""
    second = 0
    while True:
        here = second >= 3
        say("room/presence", {"someone": here, "nobody_s": 0 if here else 600 + second,
                              **({"by": "face"} if here else {})})
        if not wait(1):
            return
        second += 1


def here(someone, nobody_s=0):
    return {"someone": someone, "nobody_s": 0 if someone else nobody_s, **({"by": "face"} if someone else {})}


@scenario("present", owns=PRESENCE)                     # sitting_nudge: someone all along (a 3 s gap would reset it)
def present(say, wait):
    while wait(1):
        say("room/presence", here(True))


@scenario("empty-room", owns=PRESENCE)                  # cli 02: the value the page prints
def empty_room(say, wait):
    while wait(1):
        say("room/presence", here(False, 4410))


@scenario("stood-up", owns={"room/stood_up": "lamp_msgs/StoodUp"})   # see-you
def stood_up(say, wait):
    if wait(3):
        say("room/stood_up", {"sitting_s": 3000, "side": "left"})
    while wait(1):
        pass


def level(db, floor=-55.0):
    return {"level_db": db, "floor_db": floor, "own_voice": False}


@scenario("claps", owns={"ears/level": "lamp_msgs/RoomSound", "ears/sudden": "lamp_msgs/SuddenSound"})
def claps(say, wait):                                   # clap-light: one pair at 3 s, one at 8 s (on, then off)
    t = 0.0
    while wait(0.1):
        t = round(t + 0.1, 1)
        say("ears/level", level(-35.0 if t in (3.0, 3.5, 8.0, 8.5) else -55.0))


@scenario("room-noise", owns={"ears/level": "lamp_msgs/RoomSound"})  # sound_light: quiet, loud 4 to 8 s, quiet
def room_noise(say, wait):
    t = 0.0
    while wait(0.1):
        t += 0.1
        say("ears/level", level(-31.0 if 4 <= t < 8 else -55.0))


@scenario("music", owns={"ears/level": "lamp_msgs/RoomSound", "ears/classes": "lamp_msgs/SoundClasses",
                         "voice/state": "lamp_msgs/VoiceState"})
def music(say, wait):                                   # little-dance: a 0.6 s beat, music heard, nobody talking
    n = 0
    while wait(0.1):
        say("ears/level", level(-35.0 if n % 6 == 0 else -45.0))
        if n % 5 == 0:
            say("ears/classes", {"scores": {"music": 0.9, "speech": 0.0, "laughter": 0.0, "door": 0.0, "footsteps": 0.0}})
            say("voice/state", {"state": "resting"})
        n += 1


@scenario("face-right", owns={"humans/faces/tracked": "lamp_msgs/Faces"})
def face_right(say, wait):                              # turn_to_face: off to one side 2 to 5 s, centred, then gone
    t = 0.0
    while wait(0.1):
        t += 0.1
        x = 0.62 if 2 <= t < 5 else 0.40
        face = {"id": "f1", "xmin": x, "xmax": x + 0.2, "ymin": 0.38, "ymax": 0.62, "confidence": 0.9}
        say("humans/faces/tracked", {"faces": [] if t >= 8 else [face]})


@scenario("round", owns={**DESK, "focus/start": "json"})  # focus-buddy: a 12 s round at 5 s, gone 20 to 150 s
def round_(say, wait):
    t = 0
    while wait(1):
        t += 1
        if t == 5:
            say("focus/start", {"minutes": 0.2})
        away = 20 <= t < 150
        say("room/presence", here(not away, t - 20))
        say("room/activity", {"state": "away" if away else "at_desk", "for_s": t, "sitting_s": 0 if away else t,
                              "baseline": False})
