"""Runs the tutorials' Python sessions (their ```pycon blocks) statement by statement, as a person
types them, against a lamp's bridge: the fake one in the tests, or a real lamp by hand.

A page's first line says how it is checked: `<!-- checked: fake -->` pages speak, move or publish,
so they run on the fake bridge only, and each statement's output must be the page's;
`<!-- checked: read-only -->` pages only read, so they also run on a real lamp, whose values are
its own. `<!-- fake: VERB ... -->` lines make the fake bridge do something right after the next
statement runs, as the lamp would: `emit TOPIC JSON`.

    python tests/tutorial_runner.py 127.0.0.1:18765 02-topics.md   # a transcript from a real lamp
"""

from __future__ import annotations

import contextlib
import doctest
import io
import json
import re
import sys
import threading
import time
from collections.abc import Iterator
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

import lamp

TUTORIALS = Path(__file__).resolve().parents[2] / "tutorials"
NAME = "lamp-xxxx.local"  # the lamp's name in the tutorials
_FLAGS = doctest.ELLIPSIS | doctest.NORMALIZE_WHITESPACE


@dataclass
class Step:
    line: int
    source: str
    want: str = ""
    then: list[str] = field(default_factory=list)  # the fake bridge's moves right after it runs


def pages() -> list[Path]:
    return sorted(TUTORIALS.glob("[0-9][0-9]-*.md"))


def checked(page: Path) -> str:
    first = page.read_text().splitlines()[0]
    found = re.fullmatch(r"<!-- checked: (fake|read-only) -->", first.strip())
    if not found:
        raise ValueError(f"{page.name} does not begin with <!-- checked: fake|read-only -->")
    return found.group(1)


def parse(page: Path) -> list[Step]:
    steps: list[Step] = []
    pending: list[str] = []
    in_block = False
    for number, line in enumerate(page.read_text().splitlines(), 1):
        stripped = line.strip()
        if not in_block:
            directive = re.fullmatch(r"<!-- fake: (.+) -->", stripped)
            if directive:
                pending.append(directive.group(1))
            elif stripped == "```pycon":
                in_block = True
            continue
        if stripped == "```":
            in_block = False
        elif line.startswith(">>> "):
            steps.append(Step(number, line[4:], then=pending))
            pending = []
        elif line.startswith("..."):
            steps[-1].source += "\n" + line[4:]
        elif steps:
            steps[-1].want += line + "\n"
    return steps


class _Capture(io.StringIO):
    """Everything printed, from any thread (a callback prints from its own)."""

    def __init__(self) -> None:
        super().__init__()
        self._lock = threading.Lock()

    def write(self, text: str) -> int:
        with self._lock:
            return super().write(text)

    def since(self, start: int) -> str:
        with self._lock:
            return self.getvalue()[start:]

    def end(self) -> int:
        with self._lock:
            return len(self.getvalue())


@contextlib.contextmanager
def pointed_at(host: str, port: int) -> Iterator[None]:
    """lamp.connect("lamp-xxxx.local") reaches host:port; the default connection ends after."""
    real_connect = lamp.client.connect

    def connect(name: str, port_: int = lamp.DEFAULT_PORT, *, timeout: float = 5.0) -> lamp.Lamp:
        if name == NAME:  # the tutorials' lamp is this one
            name, port_ = host, port
        return real_connect(name, port_, timeout=timeout)

    lamp.client.connect = connect
    try:
        yield
    finally:
        lamp.client.connect = real_connect
        lamp.close()
        lamp._default = None


def first_program(page: Path) -> str:
    """A page's first ```python block."""
    found = re.search(r"^```python\n(.*?)^```$", page.read_text(), re.S | re.M)
    if not found:
        raise ValueError(f"{page.name} has no ```python block")
    return found.group(1)


def run(page: Path, host: str, port: int, *, bridge: Any = None, compare: bool = False) -> list[tuple[Step, str]]:
    """Run ``page``'s session against the bridge at host:port; return each statement and what it
    printed. With ``compare``, each output must be the page's (``...`` matches anything)."""
    checker = doctest.OutputChecker()
    capture = _Capture()
    namespace: dict[str, Any] = {"__name__": "__main__"}
    results: list[tuple[Step, str]] = []
    stdout, sys.stdout = sys.stdout, capture
    try:
        with pointed_at(host, port):
            for step in parse(page):
                results.append(_step(page, step, namespace, capture, bridge, compare, checker, host, port))
    finally:
        sys.stdout = stdout
    return results


def _step(page: Path, step: Step, namespace: dict[str, Any], capture: _Capture, bridge: Any, compare: bool, checker: doctest.OutputChecker, host: str, port: int) -> tuple[Step, str]:
    """One statement, as typed: run it, apply the fake bridge's moves, and take what it printed."""
    start = capture.end()
    where = f"{page.name}:{step.line}"
    code = compile(step.source + "\n", where, "single")
    if step.want.startswith("Traceback (most recent call last):"):
        expected = step.want.strip().splitlines()[-1].split(":")[0]
        try:
            exec(code, namespace)
        except Exception as error:  # the page shows this error
            said = f"{type(error).__module__}.{type(error).__qualname__}"
            assert said == expected, f"{where}: raised {said}, the page shows {expected}"
            return step, f"{said}: {error}\n"
        raise AssertionError(f"{where}: {step.source!r} raised nothing; the page shows {expected}")
    exec(code, namespace)
    for directive in step.then:
        if bridge is not None:
            _apply(bridge, directive)
    got = _settled(capture, start, step.want if compare else None, checker, host, port)
    if compare:
        assert checker.check_output(step.want, got, _FLAGS), (
            f"{where}: {step.source!r}\n--- the page shows\n{step.want}--- it printed\n{got}"
        )
    return step, got


def _settled(capture: _Capture, start: int, want: str | None, checker: doctest.OutputChecker, host: str, port: int) -> str:
    """What a statement printed: at once, or what a callback prints a moment later (up to 3 s)."""
    deadline = time.monotonic() + (3.0 if want else 0.05)
    while True:
        got = capture.since(start).replace(f"ws://{host}:{port}", f"ws://{NAME}:{lamp.DEFAULT_PORT}")
        if want is None or checker.check_output(want, got, _FLAGS) or time.monotonic() > deadline:
            return got
        time.sleep(0.01)


def _apply(bridge: Any, directive: str) -> None:
    verb, _, rest = directive.partition(" ")
    if verb == "emit":
        topic, _, payload = rest.partition(" ")
        # A person comes back seconds later; here, as soon as the bridge has the subscription.
        bridge.wait_for(lambda: topic in bridge.subscribed())
        bridge.emit(topic, json.loads(payload))
    else:
        raise ValueError(f"no fake directive {verb!r}")


if __name__ == "__main__":  # a transcript of read-only pages from a real lamp
    import os
    import tempfile

    address, *names = sys.argv[1:]
    real_host, _, real_port = address.partition(":")
    # A page that saves a camera frame saves it in a folder removed at the end: never kept.
    with tempfile.TemporaryDirectory(prefix="lamp-tutorials-") as folder:
        os.chdir(folder)
        for page in pages():
            if names and page.name not in names:
                continue
            if checked(page) != "read-only":
                print(f"# {page.name}: speaks, moves or publishes; runs on the fake bridge only")
                continue
            print(f"# {page.name}")
            for step, got in run(page, real_host, int(real_port or lamp.DEFAULT_PORT)):
                print(">>> " + step.source.replace("\n", "\n... "))
                print(got, end="")
        os.chdir(os.path.dirname(folder))
