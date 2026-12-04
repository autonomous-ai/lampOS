"""An agent's status lamp: the ring glows while the agent thinks, and the lamp turns to you
and holds a steady light when the agent needs an answer.

The agent (or a hook, or a shell script) says what it is doing by writing one word to a file:

    echo thinking  > status      # a slow blue glow
    echo needs-you > status      # one glance toward you, then a steady yellow light
    echo done      > status      # a green light for a few seconds, then the lamp's own again
    echo idle      > status      # the lamp's own light is back

    python status_lamp.py                    # watches ./status
    python status_lamp.py --file /tmp/agent  # watches another file
    python status_lamp.py --set needs-you    # writes the file (the same as the echo above)
    python status_lamp.py --demo             # walks through the four states, 3 s each

Grants: `light` for the glow, `body` and `look` for the one glance. Without them the glance is skipped
and the light still shows; a refused light (a conversation, privacy) is said in one line and
tried again at the next change. Nothing is sent to the lamp until the file changes, and the
lamp's own light returns at once when this program ends (it keeps no light of its own).
"""

from __future__ import annotations

import argparse
import asyncio
import sys
from pathlib import Path

from lampos import Lamp
from lampos.errors import LampError

POLL_S = 0.25  # how often the file is read: a change shows within about a quarter of a second
DONE_SHOWS_S = 4  # how long "done" stays green
STATES = ("thinking", "needs-you", "done", "idle")


class StatusLamp:
    """Turns a word into the lamp's light. One light at a time: a new word ends the old one."""

    def __init__(self, lamp: Lamp, say=print):
        self.lamp = lamp
        self.say = say
        self.holding = None
        self.state = "idle"

    def _refused(self, refusal) -> None:
        self.say(f"status lamp: the lamp said no ({refusal}); the next change tries again")

    async def apply(self, state: str) -> None:
        if state not in STATES:
            self.say(f"status lamp: '{state}' is not one of {', '.join(STATES)}")
            return
        self.stop_holding()
        self.state = state
        try:
            if state == "idle":
                await self.lamp.stop()  # the last light ask would otherwise stay up for its `for_ms`: give the light back to the lamp
            elif state == "thinking":
                # breathe needs level 2 or up; hold_light asks again before the lamp's 30 s run out
                self.holding = await self.lamp.hold_light("blue", 2, "breathe", on_error=self._refused)
            elif state == "needs-you":
                await self._glance()
                self.holding = await self.lamp.hold_light("yellow", 3, on_error=self._refused)
            elif state == "done":
                await self.lamp.light("green", 3, DONE_SHOWS_S * 1000)
        except LampError as refusal:
            self._refused(refusal)

    async def _glance(self) -> None:
        """One turn toward the person: their face when the lamp sees it, else straight ahead.
        Once per change, never repeated while the light holds. The body is held only for the turn."""
        try:
            async with self.lamp.lease("body", why="the agent needs an answer"):
                for target in ("face", "ahead"):
                    try:
                        ended = await self.lamp.look(target, wait=True)
                    except LampError:
                        continue
                    if ended.get("how") == "finished":
                        return
                    if ended.get("how") != "dropped":
                        return  # cut short (a hand on the head, the person talking): the lamp's own life wins
                    # dropped, e.g. "no face in view": the plainer look, then give up quietly
        except LampError:
            pass  # no `body` grant, or the lamp is busy with the person: the light alone says it

    def stop_holding(self) -> None:
        if self.holding is not None:
            self.holding.stop()
            self.holding = None


def read_state(path: Path) -> str:
    try:
        words = path.read_text().split()
    except FileNotFoundError:
        return "idle"
    return words[0].lower() if words else "idle"


async def watch(lamp: Lamp, path: Path, *, say=print, stop: asyncio.Event | None = None) -> None:
    status = StatusLamp(lamp, say)
    last = None
    try:
        while stop is None or not stop.is_set():
            state = read_state(path)
            if state != last:
                last = state
                await status.apply(state)
            await asyncio.sleep(POLL_S)
    finally:
        status.stop_holding()


def write_state(path: Path, state: str) -> None:
    temporary = path.with_name(path.name + ".tmp")
    temporary.write_text(state + "\n")
    temporary.replace(path)  # a watcher never reads half a word


async def demo(path: Path, seconds: float = 3) -> None:
    for state in ("thinking", "needs-you", "done", "idle"):
        print(f"-> {state}")
        write_state(path, state)
        await asyncio.sleep(seconds)


async def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--file", default="status", help="the file the agent writes its state to (default: ./status)")
    parser.add_argument("--set", choices=STATES, help="write the state to the file and exit")
    parser.add_argument("--demo", action="store_true", help="walk through the four states, 3 s each")
    args = parser.parse_args(argv)
    path = Path(args.file)
    if args.set:
        write_state(path, args.set)
        return 0
    async with await Lamp.connect() as lamp:
        print(f"watching {path} (thinking, needs-you, done, idle); Ctrl-C ends it")
        watching = asyncio.create_task(watch(lamp, path))
        try:
            if args.demo:
                await demo(path)
            else:
                await watching
        finally:
            watching.cancel()
            await asyncio.gather(watching, return_exceptions=True)
    return 0


if __name__ == "__main__":
    try:
        sys.exit(asyncio.run(main(sys.argv[1:])))
    except KeyboardInterrupt:
        pass
