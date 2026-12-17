"""pai: develop for your robot from your laptop.

    import pai

    pai.connect("lamp-xxxx.local")              # or set ROBOT=lamp-xxxx.local and call pai.connect()
    pai.topics()                                # [{"topic": ..., "type": ...}, ...]
    pai.services()                              # ["voice/say", ...]
    for presence in pai.listen("room/presence"):  # a blocking iterator of payload dicts
        ...
    pai.subscribe("body/joint_states", print)   # or a function called with each message
    pai.latest("air/state")                     # the kept value, or None
    pai.publish("my/topic", {"x": 1})            # queued: pai.flush() waits until it has gone out
    pai.call("voice/say", {"text": "Hello"})    # {"outcome": "spoken"}
    pai.say("Hello")                            # the same, word for word, tried again if not made in time
    with pai.light("warm", 3):                  # the ring warm at level 3, given back at the block's end
        ...
    pai.thumbnail(frame)                        # a camera frame as 30 rows of 40 greys, pure Python
    pai.deployed()                              # this app's name, when it runs on the robot; else None
    pai.__version__                             # this library's version, as pai --version says it
    pai.think_fast("A warm one-line hello")     # answers as the robot, about 1 s (persona=False: a plain model call)
    pai.think_slow("Check tomorrow's weather", on_step=print)  # the robot's agent
    task = pai.think_slow("Plan my evening", wait=False)  # at once: task.status(), task.answer()
    pai.features()                              # what the robot's bridge says it does; None from an older one
    pai.move([[0, 0, 0, 0, 0], [3, 0, 15, 0, 0], [0, 0, 0, 0, 0], [3, 0, -15, 0, 0], [0, 0, 0, 0, 0]])
                                                 # degrees from standing: a look right, then left; played
    pai.gesture("nod")                          # one of the body's own (GESTURES), waited for as a move
    other = pai.connect("lamp-yyyy.local")      # a second lamp: a Lamp with the same methods
    pai.close()

    pai.run(main)                               # a program's main(): exits as it returns, 130 on Ctrl-C, quietly

The first connection open is the default one, which the module's functions use; a connection is
also a Lamp object with the same methods. The robot's bridge speaks Foxglove's WebSocket protocol v1
with JSON payloads, on port 8765.
"""

from __future__ import annotations

import os
import sys
import time
from collections.abc import Callable, Iterable, Mapping
from typing import Any, NoReturn

from . import client
from ._version import __version__
from .client import (
    COLOURS,
    DEFAULT_PORT,
    GESTURES,
    MOVE_JOINTS,
    Glow,
    Lamp,
    Listener,
    SlowAnswer,
    SlowTask,
    Subscription,
    deployed,
    move_counts,
)
from .errors import LampError, LampWarning, NotConnected, ServiceError, Timeout, UnknownService, UnknownTopic
from .jpeg import thumbnail

__all__ = [
    "now",
    "sleep",
    "COLOURS",
    "DEFAULT_PORT",
    "GESTURES",
    "Glow",
    "MOVE_JOINTS",
    "Lamp",
    "LampError",
    "LampWarning",
    "Listener",
    "NotConnected",
    "ServiceError",
    "SlowAnswer",
    "SlowTask",
    "Subscription",
    "Timeout",
    "UnknownService",
    "UnknownTopic",
    "__version__",
    "apps",
    "call",
    "close",
    "connect",
    "deploy",
    "deployed",
    "features",
    "flush",
    "gesture",
    "latest",
    "light",
    "listen",
    "logs",
    "move",
    "move_counts",
    "publish",
    "remove_app",
    "run",
    "say",
    "services",
    "start_app",
    "stop_app",
    "subscribe",
    "think_fast",
    "think_slow",
    "thumbnail",
    "topics",
]

_default: Lamp | None = None


def connect(host: str | None = None, port: int = DEFAULT_PORT, *, timeout: float = 5.0) -> Lamp:
    """Connect to the bridge on the robot at ``host`` (ws://host:8765), or use ROBOT,
    the saved robot, then the only running local pai sim, in that order.

    The first connection open becomes the default one, which robot.listen(), pai.call() and the
    module's other functions use; connect again for a second lamp, and use the Lamp it returns.
    In a process forked from one that had a default, the first connect() there makes that
    process's own: the parent's stays the parent's, and using it there fails, saying so.
    Raises NotConnected when the robot can't be reached or doesn't answer as a bridge.
    """
    global _default
    if host is None:
        from . import app_mode

        if app_mode.in_app():  # a Store app on the lamp: its app socket, never the bridge (#11396, DRAFT)
            app = app_mode.AppLamp(timeout=timeout)
            with client._this_process().default_lock:
                if _default is None or _default.closed:
                    _default = app  # type: ignore[assignment]
            return app  # type: ignore[return-value]
        from .robots import default

        try:
            host, _ = default()
        except ValueError as error:
            raise NotConnected(str(error)) from error
        if not host:
            raise NotConnected('which robot? pai.connect("lamp-xxxx.local"), or set ROBOT=lamp-xxxx.local')
    connection = client.connect(host, port, timeout=timeout)
    with client._this_process().default_lock:  # this process's own: never one a parent held as it forked
        if _default is None or _default.closed:  # a parent's is closed here, untouched
            _default = connection
    return connection


def _the_lamp() -> Lamp:
    connection = _default
    if connection is None:
        robot = os.environ.get("ROBOT")
        if robot:
            raise NotConnected(f"no robot connected: call pai.connect() first (it takes {robot} from ROBOT)")
        raise NotConnected('no robot connected: call pai.connect("lamp-xxxx.local") first')
    return connection


def topics() -> list[dict[str, str]]:
    return _the_lamp().topics()


def services() -> list[str]:
    return _the_lamp().services()


def listen(
    topic: str, *, seconds: float | None = None, timeout: float | None = None, queue_size: int = 100
) -> Listener:
    return _the_lamp().listen(topic, seconds=seconds, timeout=timeout, queue_size=queue_size)


def subscribe(
    topic: str, fn: Callable[[Any], Any], *, queue_size: int = 100, timeout: float | None = None
) -> Subscription:
    return _the_lamp().subscribe(topic, fn, queue_size=queue_size, timeout=timeout)


def latest(topic: str, *, timeout: float = 1.0) -> Any:
    return _the_lamp().latest(topic, timeout=timeout)


def publish(topic: str, msg: Any, *, latest: bool = False) -> None:
    _the_lamp().publish(topic, msg, latest=latest)


def flush(*, timeout: float | None = 10.0) -> None:
    _the_lamp().flush(timeout=timeout)


def call(service: str, request: Mapping[str, Any] | None = None, *, timeout: float | None = 30.0) -> Any:
    return _the_lamp().call(service, request, timeout=timeout)


def light(
    colour: str,
    level: int,
    seconds: float | None = None,
    *,
    source: str | None = None,
    priority: str = "skill",
    wait: bool = True,
) -> Glow:
    return _the_lamp().light(colour, level, seconds, source=source, priority=priority, wait=wait)


def say(text: str, *, retries: int = 1, timeout: float | None = client._SAY_WITHIN) -> Any:
    return _the_lamp().say(text, retries=retries, timeout=timeout)


def think_fast(
    prompt: str, system: str | None = None, *, persona: bool = True, say: bool = False, timeout: float | None = 30.0
) -> str:
    return _the_lamp().think_fast(prompt, system, persona=persona, say=say, timeout=timeout)


def think_slow(
    task: str,
    on_step: Callable[[dict[str, Any]], Any] | None = None,
    timeout: float | None = 600.0,
    on_state: Callable[[str, float], Any] | None = None,
    *,
    wait: bool = True,
    say: bool = False,
) -> Any:
    return _the_lamp().think_slow(task, on_step, timeout, on_state, wait=wait, say=say)


def features() -> frozenset[str] | None:
    return _the_lamp().features()


def run(main: Callable[[], Any]) -> NoReturn:
    """Run a program's ``main()``, as `if __name__ == "__main__": pai.run(main)`, and exit as a
    command does: with what it returns (None: 0), and quietly with 130 on Ctrl-C, without a
    traceback. The module's connection is closed either way."""
    try:
        try:
            code = main()
        finally:
            close()
    except KeyboardInterrupt:
        sys.exit(130)
    sys.exit(code)


def move(
    frames: Iterable[Iterable[float]],
    step_ms: int = 600,
    name: str | None = None,
    *,
    wait: bool = True,
    timeout: float | None = 30.0,
    priority: str | None = None,
    source: str | None = None,
) -> Any:
    return _the_lamp().move(frames, step_ms, name, wait=wait, timeout=timeout, priority=priority, source=source)


def gesture(
    name: str, *, wait: bool = True, timeout: float | None = 30.0, priority: str | None = None, source: str | None = None
) -> Any:
    return _the_lamp().gesture(name, wait=wait, timeout=timeout, priority=priority, source=source)


def deploy(
    path: str | os.PathLike[str],
    name: str | None = None,
    entry: str | None = None,
    *,
    timeout: float | None = 60.0,
    always: bool = False,
) -> dict[str, Any]:
    return _the_lamp().deploy(path, name, entry, timeout=timeout, always=always)


def apps(*, timeout: float | None = 30.0) -> Any:
    return _the_lamp().apps(timeout=timeout)


def logs(name: str, *, follow: bool = False, timeout: float | None = None) -> Listener:
    return _the_lamp().logs(name, follow=follow, timeout=timeout)


def start_app(name: str, *, timeout: float | None = 30.0) -> Any:
    return _the_lamp().start_app(name, timeout=timeout)


def stop_app(name: str, *, timeout: float | None = 30.0) -> Any:
    return _the_lamp().stop_app(name, timeout=timeout)


def remove_app(name: str, *, timeout: float | None = 30.0) -> Any:
    return _the_lamp().remove_app(name, timeout=timeout)


def close() -> None:
    """Close the default connection, if there is one; the next connect() makes a new default."""
    connection = _default
    if connection is not None:
        connection.close()


# The module's functions say what the Lamp's methods say.
for _name in (
    "topics", "services", "listen", "subscribe", "latest", "publish", "flush", "call", "light", "say", "think_fast", "think_slow",
    "move", "gesture", "deploy", "apps", "logs", "start_app", "stop_app", "remove_app", "features",
):
    globals()[_name].__doc__ = getattr(Lamp, _name).__doc__
del _name

def _room_clock() -> Lamp | None:
    lamp = _default
    if lamp is not None and not lamp.closed and lamp.server_info.get("name") == client.SIMULATED_BRIDGE:
        if any(t["topic"] == "sim/clock" for t in lamp.topics()):
            return lamp
    return None


def now() -> float:
    """Seconds on the connected simulator's room clock, or Unix time elsewhere."""
    lamp = _room_clock()
    return lamp.latest("sim/clock")["s"] if lamp else time.time()


def sleep(seconds: float) -> None:
    """Wait in room seconds, following pauses and rate changes during playback."""
    import math

    if not math.isfinite(seconds) or seconds < 0:
        raise ValueError("Expected a finite, nonnegative duration.")
    lamp = _room_clock()
    if lamp is None:
        time.sleep(seconds)
        return
    with lamp.listen("sim/clock") as ticks:
        deadline = next(ticks)["s"] + seconds
        if seconds:
            for tick in ticks:
                if tick["s"] >= deadline:
                    return
