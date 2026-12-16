"""``pai sim``'s voice: what voice/say is told is said on voice/said, as a robot's voice says it (so
Mirror shows the words), and spoken with this computer's own speech. The rule and the engines are
pai-sim's (os/crates/sim/src/voice.rs): PAI_SIM_SPEAKER=silent is silent, and so is a computer with
none of the engines, a CI job and a run with nobody at a terminal. pai.testing's bridge on its own,
which programs' tests use, never speaks."""

from __future__ import annotations

import contextlib
import itertools
import os
import subprocess
import sys
import threading
import time
from collections.abc import Callable, Mapping, Sequence
from types import SimpleNamespace
from typing import Any

from . import testing

# In pai-sim's order. Each reads the words on its standard input, never as an argument, so words
# that start with "-" are words; spd-say is told to wait until it has spoken.
ENGINES: tuple[tuple[str, ...], ...] = (
    ("say", "-f", "-"),
    ("espeak-ng", "--stdin"),
    ("espeak", "--stdin"),
    ("spd-say", "--wait", "--pipe-mode"),
)
MOST_SECONDS = 120.0  # an engine still going after this is ended

Speaker = Callable[[str], bool]


def silent(environ: Mapping[str, str]) -> bool:
    return environ.get("PAI_SIM_SPEAKER", environ.get("LAMP_SIM_SPEAKER")) == "silent"


def unattended(environ: Mapping[str, str], terminal: bool) -> bool:
    return environ.get("CI", "").lower() not in ("", "0", "false") or not terminal


def at_a_terminal() -> bool:
    for stream in (sys.stdin, sys.stderr):
        with contextlib.suppress(AttributeError, ValueError):
            if stream.isatty():
                return True
    return False


def child_environ(environ: Mapping[str, str], terminal: bool) -> dict[str, str]:
    """A background sim has no terminal of its own, so whether anyone is there is decided by the
    command that starts it, and passed on in the setting there already is."""
    return {**environ, "PAI_SIM_SPEAKER": "silent"} if unattended(environ, terminal) else dict(environ)


def speaker(environ: Mapping[str, str], terminal: bool) -> Speaker | None:
    """What speaks a line here, or None when this run is to stay silent."""
    background = bool(environ.get("LAMP_SIM_BACKGROUND"))  # its starter decided: child_environ
    if silent(environ) or unattended(environ, terminal or background):
        return None
    return speak


def speak(text: str, engines: Sequence[Sequence[str]] = ENGINES) -> bool:
    """Says ``text`` and returns once it is said, with the first engine that is here and does not
    fail; False if none said it."""
    for command in engines:
        try:
            child = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.DEVNULL,
                                     stderr=subprocess.DEVNULL)
        except OSError:
            continue
        try:
            child.communicate(text.encode(), timeout=MOST_SECONDS)
        except subprocess.TimeoutExpired:
            child.kill()
            child.wait()
            if os.path.basename(command[0]) == "spd-say":  # it goes on speaking without its client
                with contextlib.suppress(OSError, subprocess.TimeoutExpired):
                    subprocess.run([command[0], "--cancel"], timeout=5, check=False,
                                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            return True
        if child.returncode == 0:
            return True
    return False


def attach(bridge: testing.FakeBridge, speaks: Speaker | None) -> None:
    """Makes ``bridge``'s voice/say say its words on voice/said, and aloud with ``speaks``. One line
    at a time. A line nothing speaks takes a robot's time, as before."""
    with bridge.lock:
        have = any(channel["topic"] == "voice/said" for channel in bridge.channels.values())
    if not have:
        bridge.add_topic("voice/said", "pai_msgs/Speech", kind="event")
    turn, requests = threading.Lock(), itertools.count(1)

    def said(request: dict[str, Any]) -> dict[str, Any]:
        answer = testing._say(SimpleNamespace(fast=True), request)  # its checks, without its wait
        text = request.get("text")
        if answer.get("outcome") != "spoken" or not isinstance(text, str):
            return testing._say(bridge, request)
        with turn:
            line = {"text": text, "locale": "", "request": next(requests)}
            bridge.emit("voice/said", {**line, "finished": False})
            aloud = speaks is not None and speaks(text)
            if not aloud and not bridge.fast:
                time.sleep(testing.SAY_SECONDS + testing.SAY_SECONDS_A_CHARACTER * len(text))
            bridge.emit("voice/said", {**line, "finished": True})
        return answer

    with bridge.lock:
        for service in bridge.services.values():
            if service["name"] == "voice/say":
                service["handler"] = said
