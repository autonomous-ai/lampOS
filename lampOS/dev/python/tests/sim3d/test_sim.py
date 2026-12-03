import base64
import io
import json
import os
import signal
import socket
import subprocess
import sys
import time
from contextlib import contextmanager
from urllib.request import urlopen

import numpy as np
import pytest
from PIL import Image, ImageStat
from websockets.sync.client import connect

import lamp
from lamp.sim3d.protocol import SUBPROTOCOL
from lamp.sim3d.world import RAD, STAND, Desk


@contextmanager
def running_sim(directory, extra_env=None, stderr=None, extra_args=()):
    (directory / "index.html").write_text("Mirror fixture")
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    env = os.environ.copy()
    env.pop("LAMP_SIM_OPENAI_KEY", None)
    env.update(extra_env or {})
    process = subprocess.Popen(
        [
            sys.executable,
            "-c",
            "from lamp.sim3d.server import main; main()",
            "--port",
            str(port),
            "--silent",
            "--fast",  # say and think slow answer at once; the body keeps its time
            "--mirror-dir",
            str(directory),
            *extra_args,
        ],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=stderr,
        text=True,
        env=env,
    )
    address = f"localhost:{port}"
    try:
        deadline = time.monotonic() + 20
        while time.monotonic() < deadline:
            if process.poll() is not None:
                pytest.fail("simulator exited during startup")
            try:
                with urlopen(f"http://{address}/", timeout=0.5) as response:
                    assert response.read() == b"Mirror fixture"
                break
            except OSError:
                time.sleep(0.1)
        else:
            pytest.fail("simulator did not start")
        yield address, process
    finally:
        process.send_signal(signal.SIGINT)
        try:
            process.wait(timeout=8)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
        process.stdin.close()
        process.stdout.close()


@pytest.fixture(scope="module")
def sim(tmp_path_factory):
    with running_sim(tmp_path_factory.mktemp("mirror")) as instance:
        yield instance


def test_advertisements_and_kinds(sim):
    with connect(f"ws://{sim[0]}", subprotocols=[SUBPROTOCOL], proxy=None) as ws:
        info, topics, services = (json.loads(ws.recv(timeout=3)) for _ in range(3))
        assert ws.subprotocol == SUBPROTOCOL and info["capabilities"] == [
            "clientPublish",
            "services",
        ]
        channels = {c["topic"]: c for c in topics["channels"]}
        assert channels["body/joint_states"]["schemaName"] == "lamp_msgs/JointState"
        assert channels["light/state"]["lamp_kind"] == "latest"
        assert channels["voice/heard"]["lamp_kind"] == channels["camera/jpeg"]["lamp_kind"] == "event"
        assert channels["think/slow/events"]["schemaName"] == "json"
        assert channels["think/slow/events"]["lamp_kind"] == "event"
        assert channels["air/state"]["schemaName"] == "lamp_msgs/AirState"
        assert (
            json.loads(channels["camera/jpeg"]["schema"])["properties"]["data"]["contentEncoding"] == "base64"
        )
        assert [s["id"] for s in services["services"]] == list(range(1, 21))


def test_client_camera_services_and_custom_publish(sim):
    with lamp.connect(sim[0]) as c, lamp.connect(sim[0]) as other:
        with c.listen("camera/jpeg", timeout=8) as images:
            msg = next(images)
        assert msg["frame_id"] == "camera" and msg["format"] == "jpeg"
        with Image.open(io.BytesIO(base64.b64decode(msg["data"], validate=True))) as image:
            assert image.format == "JPEG" and image.size == (320, 240)
            assert max(high - low for low, high in image.getextrema()) > 50
        assert c.latest("air/state")["co2_ppm"] == 540
        assert c.think_fast("Hello")
        assert c.call("body/gaze", {"face": None}) == {"sent": True}
        steps = []
        assert c.think_slow("a demo", on_step=steps.append, timeout=5) == "Sunny tomorrow, 24 C."
        assert [step["about"] for step in steps] == ["Reading the request", "Looking it up", "Writing the answer"]
        served = {"body/gaze", "body/mood", "voice/say", "think/fast", "think/slow", "actions/call", "actions/tools"}
        for service in c.services():
            if not service.startswith("apps/") and service not in served:
                with pytest.raises(lamp.ServiceError, match="not in the sim"):
                    c.call(service, {})
        c.publish("demo/replay", {"n": 0})
        with other.listen("demo/replay", timeout=3) as events:
            other.call("think/fast", {"prompt": "subscription fence"})
            c.publish("demo/replay", {"n": 1})
            assert next(events) == {"n": 1}
        c.publish("light/command", {"on": True, "colour": "blue", "level": 3})
        with other.listen("light/state", timeout=3) as states:
            assert any(s == {"on": True, "colour": "blue", "level": 3} for s in states)


def test_terminal_speech_and_motion(sim):
    with lamp.connect(sim[0]) as c, c.listen("voice/heard", timeout=3) as heard:
        c.call("think/fast", {"prompt": "subscription fence"})
        sim[1].stdin.write("Hello from the desk\n")
        sim[1].stdin.flush()
        assert next(heard) == {"text": "Hello from the desk", "finished": True}
        with c.listen("voice/said", timeout=3) as said:
            assert c.call("voice/say", {"text": "Hello back"})["outcome"] == "spoken"
            assert next(said)["text"] == "Hello back"
        with c.listen("body/gesture", timeout=4) as events:
            assert c.move([[0] * 5, [4, 0, -3, 0, 0], [2, 0, 3, 0, 0], [0] * 5], name="test-look", wait=False)["sent"]
            assert [next(events)["state"], next(events)["state"]] == ["began", "over"]


def test_physics_uses_encoder_offsets_and_head_camera():
    d = Desk()
    try:
        assert d.joints()["commanded"] == pytest.approx((STAND - 2048) * RAD)
        d.mood(
            {
                "move": {
                    "name": "axes",
                    "frames": [[0] * 5, [50, 20, 35, 5, 10], [0] * 5],
                    "step_ms": 800,
                }
            }
        )
        for _ in range(8):
            d.advance(0.1)
        expected = STAND + [35, 5, 10, 0, 50]
        assert d.joints()["commanded"] == pytest.approx((expected - 2048) * RAD, abs=RAD/2)
        assert d.joints()["position"] == pytest.approx((expected - 2048) * RAD, abs=0.025)
        for _ in range(52):
            d.advance(0.1)
        assert d.present and d.faces()["faces"]
        for _ in range(210):
            d.advance(0.1)
        assert not d.present and not d.faces()["faces"]
    finally:
        d.close()


ZERO = [0] * 5


@pytest.mark.parametrize(
    ("name", "step", "frames"),
    [
        ("bad name", 750, [ZERO] * 3),
        ("short", 100, [ZERO] * 2),
        ("step", 1, [ZERO] * 2),
        ("nod", 750, [ZERO] * 3),
        ("start", 750, [[1, 0, 0, 0, 0], ZERO, ZERO]),
        ("end", 750, [ZERO, ZERO, [1, 0, 0, 0, 0]]),
        ("reach", 750, [ZERO, [201, 0, 0, 0, 0], ZERO]),
        ("speed", 100, [ZERO, [93, 0, 0, 0, 0]] + [ZERO] * 15),
    ],
)
def test_native_move_refusals(sim, name, step, frames):
    with lamp.connect(sim[0]) as c, c.listen("body/gesture", timeout=4) as events:
        c.call("think/fast", {"prompt": "subscription fence"})
        assert c.call("body/mood", {"move": {"name": name, "step_ms": step, "frames": frames}}) == {
            "sent": True
        }
        result = next(event for event in events if event["name"] == name)
        assert result["state"] == "dropped" and result["reason"]
        assert result["why"] == "dropped: " + result["reason"]


def test_client_cannot_feed_bridge_generated_streams(sim):
    with lamp.connect(sim[0]) as c, lamp.connect(sim[0]) as other:
        with other.listen("think/slow/events", timeout=2) as events:
            other.think_fast("subscription fence")
            c.publish("think/slow/events", {"injected": True})
            c.think_fast("publication fence")
            with pytest.raises(lamp.Timeout):
                next(events)
        with other.listen("camera/jpeg", timeout=5) as images:
            other.think_fast("subscription fence")
            c.publish("camera/jpeg", {"injected": True})
            assert all("injected" not in next(images) for _ in range(3))


def test_light_changes_illumination_in_stationary_camera():
    d = Desk()
    try:
        pictures = []
        for colour, level, on in [
            ("red", 1, True),
            ("red", 5, True),
            ("green", 5, True),
            ("green", 5, False),
        ]:
            d.set_light({"on": on, "colour": colour, "level": level})
            raw = base64.b64decode(d.camera()["data"])
            with Image.open(io.BytesIO(raw)) as picture:
                pictures.append(picture.convert("RGB"))

        dim, bright, green, off = [ImageStat.Stat(p).mean for p in pictures]
        assert bright[0] > dim[0]
        assert bright[0] > green[0] and green[1] > bright[1]
        assert green[1] > off[1]
    finally:
        d.close()


def test_blocked_and_failed_camera_leave_live_joints_and_services(tmp_path):
    # A stalled graphics driver cannot answer until the client explicitly releases it.
    (tmp_path / "sitecustomize.py").write_text("""
import os, time
from pathlib import Path
from lamp.sim3d.world import Desk
def fail_camera(desk, *args):
    marker = Path(os.environ["CAMERA_MARKER"])
    marker.touch()
    deadline = time.monotonic() + 10
    while not marker.with_suffix(".release").exists() and time.monotonic() < deadline:
        time.sleep(.02)
    raise RuntimeError("injected renderer failure")
Desk.camera = fail_camera
""")
    marker = tmp_path / "rendering"
    env = {
        "PYTHONPATH": os.pathsep.join((str(tmp_path), os.environ.get("PYTHONPATH", ""))),
        "CAMERA_MARKER": str(marker),
    }
    with (
        running_sim(tmp_path, env) as (address, process),
        lamp.connect(address) as c,
        c.listen("camera/jpeg", timeout=2),
        c.listen("body/joint_states", timeout=2) as joints,
    ):
        deadline = time.monotonic() + 8
        while not marker.exists() and time.monotonic() < deadline:
            time.sleep(0.02)
        assert marker.exists()
        assert c.call("think/fast", {"prompt": "during render"}, timeout=1)["text"]
        assert next(joints)["position"]
        marker.with_suffix(".release").touch()
        # With a stalled synchronous camera this would have stopped the whole lamp.
        with c.listen("camera/jpeg", timeout=0.6) as lost_camera, pytest.raises(lamp.Timeout):
            next(lost_camera)
        assert process.poll() is None
        assert c.call("think/fast", {"prompt": "after render failure"}, timeout=1)["text"]
        assert next(joints)["position"]


def test_ft10_upward_move_at_held_pitch_has_zero_joint_span(tmp_path):
    with (
        running_sim(tmp_path) as (address, _),
        lamp.connect(address) as c,
        c.listen("body/gesture", timeout=4) as events,
        c.listen("body/joint_states", timeout=3) as samples,
    ):
        c.think_fast("subscription fence")
        profile = c.latest("body/limits")
        assert profile["joints"][4] == {"name": "head_pitch", "home": 2014, "min": 1864, "max": 2029,
                                        "reach": {"low": 200, "high": 200}}
        initial = next(samples)
        assert round(initial["commanded"][4] / RAD + 2048) == 1696
        assert c.move([[0] * 5, [12, 0, 0, 0, 0], [0] * 5], step_ms=750, name="ft-10", wait=False) == {"sent": True}
        assert [next(events)["state"], next(events)["state"]] == ["began", "over"]
        for _ in range(21):
            state = next(samples)
            for field in ("position", "commanded"):
                assert state[field] == initial[field]


def test_five_axis_command_windows_and_return_from_outside():
    d = Desk()
    try:

        def drive(goal):
            d.pose = d.bounded_goal(np.array(goal, dtype=float))
            d.goal = d.pose.copy()
            for _ in range(12):
                d.advance(0.1)
            return np.rint(np.array(d.joints()["commanded"]) / RAD + 2048).astype(int).tolist()

        assert drive([0] * 5) == [1564, 1628, 1628, 2046, 1696]
        # Returning toward the pitch window is legal even before reaching its edge.
        assert drive([2044, 2641, 2579, 2047, 1760])[-1] == 1760
        assert drive([0] * 5)[-1] == 1760
        assert drive([4095] * 5) == [2524, 3061, 2999, 2048, 2029]
        assert drive([0] * 5) == [1564, 1628, 1628, 2046, 1864]
    finally:
        d.close()


def test_move_cannot_extend_a_gaze_already_past_gesture_yaw_reach():
    d = Desk()
    try:
        for _ in range(2):
            d.gaze({"face": {"x": 1, "y": 0, "size": 0.2, "turned": 0}})
            d.advance(0.1)
        anchor = d.joints()["commanded"][0]
        d.mood({"move": {"name": "look-more", "step_ms": 750, "frames": [ZERO, [0, 0, 100, 0, 0], ZERO]}})
        for _ in range(8):
            d.advance(0.1)
            assert d.joints()["commanded"][0] == anchor
    finally:
        d.close()
