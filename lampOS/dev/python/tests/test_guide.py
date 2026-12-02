"""The guide's first program (lampOS/dev/README.md), run as a newcomer runs it, against a fake
bridge that says presence as a lamp does: it listens for 5 seconds, says hello, and ends."""

from __future__ import annotations

import re
import threading
import time
from pathlib import Path

from conftest import lamp_bridge

import lamp

GUIDE = Path(__file__).resolve().parents[2] / "README.md"
NAME = re.compile(r"lamp-[0-9a-z]{4}\.local")  # the guide's lamp, whatever its example name


def first_program() -> str:
    found = re.search(r"^```python\n(.*?)^```$", GUIDE.read_text(), re.S | re.M)
    assert found, "the guide has no Python program"
    return found.group(1)


def test_the_guides_first_program_listens_5_s_says_hello_and_ends(capsys, monkeypatch):
    bridge = lamp_bridge()
    bridge.kept["room/presence"] = {"someone": False, "nobody_s": 4410}
    stop = threading.Event()

    def presence() -> None:  # once a second on a lamp; four times here
        nobody = 4410
        while not stop.wait(0.25):
            nobody += 1
            bridge.emit("room/presence", {"someone": False, "nobody_s": nobody}, keep=True)

    threading.Thread(target=presence, daemon=True).start()
    real = lamp.client.connect

    def connect(name: str, port: int = lamp.DEFAULT_PORT, *, timeout: float = 5.0) -> lamp.Lamp:
        return real("127.0.0.1", bridge.port, timeout=timeout) if NAME.fullmatch(name) else real(name, port, timeout=timeout)

    monkeypatch.setattr(lamp.client, "connect", connect)
    try:
        started = time.monotonic()
        exec(compile(first_program(), str(GUIDE), "exec"), {"__name__": "__main__"})
        took = time.monotonic() - started
    finally:
        stop.set()
        bridge.close()
    lines = capsys.readouterr().out.splitlines()
    assert lines[0] == "{'someone': False, 'nobody_s': 4410}"
    assert lines[-1] == "{'outcome': 'spoken'}"
    assert 5 <= took < 7
    assert bridge.calls == [("voice/say", {"text": "Hello from my laptop!"})]
    assert bridge.violations == []
