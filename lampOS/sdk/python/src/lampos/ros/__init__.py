"""lamp: develop for your lamp from your laptop.

    import lamp

    lamp.connect("lamp-xxxx.local")              # or set LAMP=lamp-xxxx.local and call lamp.connect()
    lamp.topics()                                # [{"topic": ..., "type": ...}, ...]
    lamp.services()                              # ["voice/say", ...]
    for presence in lamp.listen("room/presence"):  # a blocking iterator of payload dicts
        ...
    lamp.subscribe("body/joint_states", print)   # or a function called with each message
    lamp.latest("air/state")                     # the kept value, or None
    lamp.publish("my/topic", {"x": 1})            # queued: lamp.flush() waits until it has gone out
    lamp.call("voice/say", {"text": "Hello"})    # {"outcome": "spoken"}
    lamp.say("Hello")                            # the same, word for word, tried again if not made in time
    with lamp.light("warm", 3):                  # the ring warm at level 3, given back at the block's end
        ...
    lamp.thumbnail(frame)                        # a camera frame as 30 rows of 40 greys, pure Python
    lamp.deployed()                              # this app's name, when it runs on the lamp; else None
    lamp.__version__                             # this library's version, as lm --version says it
    lamp.think_fast("A warm one-line hello")     # answers as the lamp, about 1 s (persona=False: a plain model call)
    lamp.think_slow("Check tomorrow's weather", on_step=print)  # the lamp's agent
    task = lamp.think_slow("Plan my evening", wait=False)  # at once: task.status(), task.answer()
    lamp.features()                              # what the lamp's bridge says it does; None from an older one
    lamp.move([[0, 0, 0, 0, 0], [3, 0, 15, 0, 0], [0, 0, 0, 0, 0], [3, 0, -15, 0, 0], [0, 0, 0, 0, 0]])
                                                 # degrees from standing: a look right, then left; played
    lamp.gesture("nod")                          # one of the body's own (GESTURES), waited for as a move
    other = lamp.connect("lamp-yyyy.local")      # a second lamp: a Lamp with the same methods
    lamp.close()

    lamp.run(main)                               # a program's main(): exits as it returns, 130 on Ctrl-C, quietly

The first connection open is the default one, which the module's functions use; a connection is
also a Lamp object with the same methods. The lamp's bridge speaks Foxglove's WebSocket protocol v1
with JSON payloads, on port 8765.
"""

from __future__ import annotations

import os
import sys
import threading
from collections.abc import Callable, Iterable, Mapping
from typing import Any, NoReturn

from . import client
from .. import __version__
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
from .errors import LampError, NotConnected, ServiceError, Timeout, UnknownService, UnknownTopic
from .jpeg import thumbnail

__all__ = [
    "COLOURS",
    "DEFAULT_PORT",
    "GESTURES",
    "Glow",
    "MOVE_JOINTS",
    "Lamp",
    "LampError",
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
    "connect_app",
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
_default_lock = threading.Lock()


def connect(lamp: str | None = None, port: int | None = None, *, host: str | None = None, keyring=None, timeout: float = 5.0) -> Lamp:
    """Connect, as a paired computer, to a lamp's ROS-style door and return the connection.

    `lamp` is a paired lamp's id (or the only one paired); `host`/`port` override the kept address
    (the kit's `lamp.connect("lamp-xxxx.local")` works as `connect(host="lamp-xxxx.local")` once paired).
    The door checks the pairing (`lamp pair` once), then the `bus` grant, then switches the
    connection to the kit's frames (docs/ros-door.md). The first connection open becomes the default
    one, which lamp.listen(), lamp.call() and the module's other functions use.
    Raises NotConnected, or a LampError with the door's code (`not_paired`, `no_grant`, `off`, ...).
    """
    global _default
    from .door import open_door

    connection = open_door(lamp, host=host, port=port, keyring=keyring, timeout=timeout)
    with _default_lock:
        if _default is None or _default.closed:
            _default = connection
    return connection


def connect_app(path: str | None = None, *, timeout: float = 5.0) -> Lamp:
    """Connect, as an installed app, to the app socket (LAMP_APP_SOCKET) and switch it to the ROS-style door:
    the grants are the manifest's. No pairing."""
    global _default
    from .door import open_app

    connection = open_app(path, timeout=timeout)
    with _default_lock:
        if _default is None or _default.closed:
            _default = connection
    return connection


def _the_lamp() -> Lamp:
    connection = _default
    if connection is None:
        raise NotConnected('no lamp connected: call lamp.connect("lamp-xxxx.local") first')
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


def think_fast(prompt: str, system: str | None = None, *, persona: bool = True, timeout: float | None = 30.0) -> str:
    return _the_lamp().think_fast(prompt, system, persona=persona, timeout=timeout)


def think_slow(
    task: str,
    on_step: Callable[[dict[str, Any]], Any] | None = None,
    timeout: float | None = 600.0,
    on_state: Callable[[str, float], Any] | None = None,
    *,
    wait: bool = True,
) -> Any:
    return _the_lamp().think_slow(task, on_step, timeout, on_state, wait=wait)


def features() -> frozenset[str] | None:
    return _the_lamp().features()


def run(main: Callable[[], Any]) -> NoReturn:
    """Run a program's ``main()``, as `if __name__ == "__main__": lamp.run(main)`, and exit as a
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
