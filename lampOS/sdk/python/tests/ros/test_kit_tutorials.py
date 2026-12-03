"""The kit's tutorial programs (kit_tutorials/NN-name.py, the kit's own "Save as" blocks, nothing changed but
`import lamp` -> `import lampos.ros as lamp`), each run as a subprocess against the fake door
(lampos.testing.FakeLamp(ros=True)) with a pairing in its own LAMPOS_HOME: the proof that a kit program runs
over our door as it ran over the kit's bridge. No network."""

from __future__ import annotations

import asyncio
import base64
import os
import subprocess
import sys
import threading
import time
from pathlib import Path

import pytest

from lampos import Keyring
from lampos.client import Lamp as DoorLamp
import lampos.testing as door_testing
from lampos.ros.testing import FakeAgent, FakeBody, lamp_bridge
from lampos.testing import FakeLamp

PROGRAMS = Path(__file__).parent / "kit_tutorials"
GRANTS = ["bus", "look", "body", "light", "speak", "camera", "microphone", "hear", "air", "agent"]


def kit_bridge(fake=None):
    """The bridge behind the fake door, as the kit's tutorials need it (`fake`, unused here: only `lampos.testing`'s
    own `_ros_fake_bridge` needs it, for light/request's private/asleep check; this monkeypatch replaces that
    whole function with a plain kit bridge, which has no such concept). lampos.testing's own `_ros_fake_bridge` is
    quick (`fast=True`), and a quick FakeBody says body/joint_states never, so tutorial 02's three samples time out,
    and it has no think/slow (FakeAgent), so tutorial 09 cannot follow its task. Here: the kit's own, in a lamp's
    time (a say about 1 s, a move its frames, think slow a few seconds)."""
    bridge = lamp_bridge()
    FakeBody(bridge)
    FakeAgent(bridge)
    # Tutorial 07's senses, which the fake only lists as stubs or not at all: a picture and a block of sound, said
    # about five times a second as the lamp's camera and microphone do (a JPEG's first bytes are all it reads).
    bridge.add_topic("camera/jpeg", "json", kind="latest")
    bridge.add_topic("mic1/audio", "json", kind="event")
    picture = {"format": "jpeg", "data": base64.b64encode(b"\xff\xd8\xff\xe0" + bytes(60) + b"\xff\xd9").decode()}
    sound = {"audio": {"sample_format": "S16LE", "sample_rate": 16000, "channels": 1}, "pcm_b64": base64.b64encode(bytes(640)).decode()}

    def senses() -> None:
        while not bridge._closed.wait(0.2):
            bridge.emit("camera/jpeg", picture, keep=True)
            bridge.emit("mic1/audio", sound)

    threading.Thread(target=senses, name="simulated senses", daemon=True).start()
    return bridge


@pytest.fixture
def paired(tmp_path, monkeypatch):
    """A fake door with the ROS layer on, and a folder (LAMPOS_HOME) holding this computer's pairing with it."""
    loop = asyncio.new_event_loop()
    threading.Thread(target=loop.run_forever, daemon=True).start()

    def on_loop(coroutine):
        return asyncio.run_coroutine_threadsafe(coroutine, loop).result(30)

    monkeypatch.setattr(door_testing, "_ros_fake_bridge", kit_bridge)
    fake = FakeLamp(ros=True, grants=GRANTS)
    on_loop(fake.__aenter__())
    home = tmp_path / "lampos-home"
    home.mkdir()
    on_loop(DoorLamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, name="tutorial", keyring=Keyring(str(home))))
    yield fake, home
    on_loop(fake.__aexit__(None, None, None))
    loop.call_soon_threadsafe(loop.stop)


def run_program(name: str, home: Path, tmp_path: Path, timeout: float = 60.0, rename: tuple[str, str] | None = None) -> subprocess.CompletedProcess:
    source = (PROGRAMS / f"{name}.py").read_text()
    assert source.count("import lamp\n") == 1, f"{name}: the kit's one import line"
    path = tmp_path / f"{name}.py"
    source = source.replace("import lamp\n", "import lampos.ros as lamp\n", 1)
    if rename is not None:  # a second string the door's rules need changed, and said where it is used
        assert source.count(rename[0]) == 1
        source = source.replace(*rename)
    path.write_text(source)
    env = {key: value for key, value in os.environ.items() if key != "LAMP"}
    env.update(LAMPOS_HOME=str(home), PYTHONUNBUFFERED="1")
    return subprocess.run([sys.executable, str(path)], env=env, capture_output=True, text=True, timeout=timeout)


# What each program prints when it has run as the kit's text says (a line each, in order).
EXPECTED = {
    "01-connect": ["Connected", "Closed"],
    "02-topics": ["Joint topic: True", "Sample 3 joints:", "Latest available: True"],
    "03-services": ["Speech outcome: spoken", "Nod datagram sent: True"],
    "06-move": ["Body reported tutorial-turn complete"],
    "08-think-fast": ["Answer:"],
    "09-think-slow": ["Final:"],
}


@pytest.mark.parametrize("name", sorted(EXPECTED))
def test_a_kit_tutorial_runs_over_our_door(name, paired, tmp_path):
    _, home = paired
    done = run_program(name, home, tmp_path)
    assert done.returncode == 0, done.stdout + done.stderr
    assert "Traceback" not in done.stderr
    printed = done.stdout.splitlines()
    for wanted in EXPECTED[name]:
        assert any(wanted in line for line in printed), f"{name} did not print {wanted!r}:\n{done.stdout}"


def test_the_reflex_nods_when_someone_comes_back(paired, tmp_path):
    """Tutorial 05 waits for the room to be empty and then occupied: this test is the room."""
    fake, home = paired
    source = (PROGRAMS / "05-reflex.py").read_text()
    path = tmp_path / "05-reflex.py"
    path.write_text(source.replace("import lamp\n", "import lampos.ros as lamp\n", 1))
    env = {key: value for key, value in os.environ.items() if key != "LAMP"}
    env.update(LAMPOS_HOME=str(home), PYTHONUNBUFFERED="1")
    process = subprocess.Popen([sys.executable, str(path)], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    try:
        bridge = fake.ros_bridge
        end = time.monotonic() + 15
        while "room/presence" not in bridge.subscribed() and time.monotonic() < end:
            time.sleep(0.05)
        assert "room/presence" in bridge.subscribed()
        time.sleep(0.5)
        bridge.emit("room/presence", {"someone": False, "nobody_s": 5, "by": "face"}, keep=True)
        time.sleep(0.3)
        bridge.emit("room/presence", {"someone": True, "nobody_s": 0, "by": "face"}, keep=True)
        out, err = process.communicate(timeout=30)
    finally:
        if process.poll() is None:
            process.terminate()
    assert process.returncode == 0, out + err
    assert "One nod requested" in out and "Traceback" not in err


# docs/ros-door.md, "Writing": a client publishes only under app/<its id>/ or demo/. The kit's tutorial 04 publishes
# under tutorial/hello/..., so on our door it is REFUSED (a status error naming the rule, and nothing comes back);
# with that one name changed to demo/hello/... it runs. This is the documented difference (docs/ros-app.md).
KIT_TOPIC = "tutorial/hello/run_"


def test_tutorial_04_as_the_kit_wrote_it_is_refused_by_the_namespace_rule(paired, tmp_path):
    _, home = paired
    done = run_program("04-publish", home, tmp_path, timeout=30)
    assert done.returncode != 0, done.stdout
    assert "tutorial/hello/run_" in done.stderr and "only under app/" in done.stderr and "demo/" in done.stderr, done.stderr


def test_tutorial_04_with_its_topic_in_demo_runs(paired, tmp_path):
    _, home = paired
    done = run_program("04-publish", home, tmp_path, rename=(KIT_TOPIC, "demo/hello/run_"))
    assert done.returncode == 0, done.stdout + done.stderr
    assert "Read back my fresh message" in done.stdout and "Topic: demo/hello/run_" in done.stdout


def test_tutorial_07_gets_its_picture_and_no_microphone_topic(paired, tmp_path):
    """The allow-list has camera/jpeg and no microphone topic (docs/ros-door.md): the bridge's mic1/audio
    does not pass the door, and the kit's program says so."""
    _, home = paired
    done = run_program("07-camera-and-mic", home, tmp_path)
    assert done.returncode != 0, done.stdout
    assert "JPEG bytes:" in done.stdout and "No microphone topic advertised" in done.stderr, done.stdout + done.stderr
