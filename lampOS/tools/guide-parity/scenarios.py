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
