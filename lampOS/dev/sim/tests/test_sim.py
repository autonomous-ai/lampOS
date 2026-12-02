import base64
import io
import json
import os
import signal
import socket
import subprocess
import sys
import time
from urllib.request import urlopen

import lamp
import pytest
from lamp_kit_sim.protocol import SUBPROTOCOL
from lamp_kit_sim.world import RAD, STAND, Desk
from PIL import Image
from websockets.sync.client import connect


@pytest.fixture(scope="module")
def sim(tmp_path_factory):
    directory = tmp_path_factory.mktemp("mirror")
    (directory / "index.html").write_text("Mirror fixture")
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    env = os.environ.copy()
    env.pop("LAMP_SIM_OPENAI_KEY", None)
    process = subprocess.Popen(
        [
            sys.executable,
            "-c",
            "from lamp_kit_sim.server import main; main()",
            "--port",
            str(port),
            "--silent",
            "--mirror-dir",
            str(directory),
        ],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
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


def test_advertisements_and_kinds(sim):
    with connect(f"ws://{sim[0]}", subprotocols=[SUBPROTOCOL], proxy=None) as ws:
        info, topics, services = (json.loads(ws.recv(timeout=3)) for _ in range(3))
        assert ws.subprotocol == SUBPROTOCOL and info["capabilities"] == ["clientPublish", "services"]
        channels = {c["topic"]: c for c in topics["channels"]}
        assert channels["body/joint_states"]["schemaName"] == "lamp_msgs/JointState"
        assert channels["light/state"]["lamp_kind"] == "latest"
        assert channels["voice/heard"]["lamp_kind"] == channels["camera/jpeg"]["lamp_kind"] == "event"
        assert channels["think/slow/events"]["schemaName"] == "json"
        assert channels["think/slow/events"]["lamp_kind"] == "event"
        assert channels["air/state"]["schemaName"] == "lamp_msgs/AirState"
        assert (
            json.loads(channels["camera/jpeg"]["schema"])["properties"]["data"]["contentEncoding"]
            == "base64"
        )
        assert [s["id"] for s in services["services"]] == list(range(1, 15))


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
        with pytest.raises(lamp.ServiceError, match="not in the sim"):
            c.think_slow("a demo", timeout=3)
        for service in c.services():
            if service not in {"body/gaze", "body/mood", "voice/say", "think/fast"}:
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
            assert c.move([[0] * 5, [4, 0, -3, 0, 0], [2, 0, 3, 0, 0], [0] * 5], name="test-look")["sent"]
            assert [next(events)["state"], next(events)["state"]] == ["began", "over"]


def test_physics_uses_encoder_offsets_and_head_camera():
    d = Desk()
    try:
        assert d.joints()["position"] == pytest.approx((STAND - 2048) * RAD)
        d.mood(
            {"move": {"name": "axes", "frames": [[0] * 5, [-50, 20, 35, 5, 10], [0] * 5], "step_ms": 800}}
        )
        for _ in range(8):
            d.advance(0.1)
        expected = STAND + [35, 5, 10, 20, -50]
        assert d.joints()["commanded"] == pytest.approx((expected - 2048) * RAD, abs=0.002)
        assert d.joints()["position"] == pytest.approx((expected - 2048) * RAD, abs=0.025)
        for _ in range(52):
            d.advance(0.1)
        assert d.present and d.faces()["faces"]
        for _ in range(210):
            d.advance(0.1)
        assert not d.present and not d.faces()["faces"]
    finally:
        d.close()
