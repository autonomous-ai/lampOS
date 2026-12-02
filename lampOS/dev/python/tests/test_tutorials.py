"""Every tutorial's Python session runs, statement by statement, against a fake bridge that acts
like a lamp: presence said once a second (here faster), the joints, the room's sound, a camera and
a microphone streaming, the body telling its gestures. Pages that speak, move or publish must
print exactly what the page shows; read-only pages show a real lamp's values, so they only run."""

from __future__ import annotations

import base64
import threading
import time

import pytest
import tutorial_runner
from conftest import FakeAgent, lamp_bridge
from fake_bridge import FakeBridge

# A real lamp's values (lamp-bridge, 2 Dec), so the read-only pages run on the same shapes.
AIR = {"pm1_0": 83.2, "pm2_5": 86.6, "pm4_0": 86.6, "pm10": 86.6, "humidity": 27.87, "temperature": 33.18, "co2_ppm": 1435, "feel": "stuffy"}
NAMES = ["base_yaw", "shoulder", "elbow", "head_roll", "head_pitch"]
TINY_JPEG = bytes.fromhex("ffd8ffe000104a46494600010100000100010000ffd9")


def tutorial_bridge() -> tuple[FakeBridge, threading.Event]:
    bridge = lamp_bridge()
    bridge.kept["room/presence"] = {"someone": False, "nobody_s": 3300}
    bridge.kept["air/state"] = AIR
    for topic, schema, kind in [
        ("ears/level", "lamp_msgs/RoomSound", "latest"),
        ("camera/jpeg", "foxglove.CompressedImage", "latest"),
        ("mic2/audio", "lamp_msgs/Audio", "event"),
        ("body/gesture", "lamp_msgs/BodyGesture", "event"),
    ]:
        bridge.add_topic(topic, schema, kind=kind)
    bridge.remove_service("body/mood")
    bridge.add_service("body/mood", lambda request: _gesture(bridge, request))
    bridge.remove_service("think/fast")
    bridge.add_service("think/fast", lambda request: {"text": "Welcome back! Your desk missed you."})
    FakeAgent(bridge, words_on_bus=False)  # as a lamp's bus carries its steps (#9231)
    stop = threading.Event()
    threading.Thread(target=_alive, args=(bridge, stop), daemon=True).start()
    return bridge, stop


def _gesture(bridge: FakeBridge, request: dict) -> dict:
    """The body takes a gesture or a move and says it began and is over on body/gesture: here
    before its answer, so a gesture's news never reaches a listener that comes after it."""
    name = request.get("gesture") or (request.get("move") or {}).get("name")
    if name:
        for state in ("began", "over"):
            bridge.emit("body/gesture", {"name": name, "state": state})
    return {"sent": True}


def _alive(bridge: FakeBridge, stop: threading.Event) -> None:
    nobody = 3300
    tick = 0
    while not stop.wait(0.02):
        tick += 1
        mic = {"audio": {"channels": 1, "sample_format": "S16LE", "sample_rate": 16000, "sequence": tick}, "pcm_b64": base64.b64encode(bytes(640)).decode()}
        bridge.emit("mic2/audio", mic)
        if tick % 4 == 0:
            bridge.emit("body/joint_states", {"name": NAMES, "position": [-0.006, 0.003, -0.002, -0.009, -0.202], "velocity": [0.0] * 5, "effort": [0.0] * 5, "commanded": [0.0] * 5})
        if tick % 5 == 0:
            nobody += 1
            bridge.emit("room/presence", {"someone": False, "nobody_s": nobody}, keep=True)
            bridge.emit("ears/level", {"level_db": -52.1, "floor_db": -52.8, "own_voice": False}, keep=True)
        if tick % 10 == 0:
            frame = {"timestamp": {"sec": int(time.time()), "nsec": 0}, "frame_id": "camera", "data": base64.b64encode(TINY_JPEG).decode(), "format": "jpeg"}
            bridge.emit("camera/jpeg", frame, keep=True)


def test_the_guides_first_program_listens_5_s_says_hello_and_ends(capsys):
    source = tutorial_runner.first_program(tutorial_runner.TUTORIALS.parent / "README.md")
    bridge, stop = tutorial_bridge()
    try:
        started = time.monotonic()
        with tutorial_runner.pointed_at("127.0.0.1", bridge.port):
            exec(compile(source, "README.md", "exec"), {"__name__": "__main__"})
        took = time.monotonic() - started
    finally:
        stop.set()
        bridge.close()
    lines = capsys.readouterr().out.splitlines()
    assert lines[0].startswith("{'someone': False, 'nobody_s': ")
    assert lines[-1] == "{'outcome': 'spoken'}"
    assert 5 <= took < 7
    assert bridge.calls == [("voice/say", {"text": "Hello from my laptop!"})]
    assert bridge.violations == []


def test_every_page_begins_with_how_it_is_checked():
    assert [page.name for page in tutorial_runner.pages()][:2] == ["01-connect.md", "02-topics.md"]
    for page in tutorial_runner.pages():
        assert tutorial_runner.checked(page) in ("fake", "read-only")
        assert tutorial_runner.parse(page), f"{page.name} has no Python session"


@pytest.mark.parametrize("page", tutorial_runner.pages(), ids=lambda page: page.name)
def test_each_tutorial_runs_as_its_page_shows(page, tmp_path, monkeypatch):
    monkeypatch.chdir(tmp_path)  # a page that saves a file saves it here
    bridge, stop = tutorial_bridge()
    try:
        compare = tutorial_runner.checked(page) == "fake"
        tutorial_runner.run(page, "127.0.0.1", bridge.port, bridge=bridge, compare=compare)
    finally:
        stop.set()
        bridge.close()
    assert bridge.violations == []
