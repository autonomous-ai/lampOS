"""hello.mjs, the program without the library, against the kit's loopback bridge."""
import json
from pathlib import Path
import shutil
import subprocess
import threading
import time

import pytest

HELLO = Path(__file__).resolve().parents[1] / "hello.mjs"
node = shutil.which("node")


def node_major():
    return int(subprocess.run([node, "-p", "process.versions.node"], capture_output=True, text=True).stdout.split(".")[0])


@pytest.mark.skipif(not node or node_major() < 22, reason="needs Node 22 or newer")
def test_hello_lists_listens_calls_and_publishes(bridge):
    said = []
    bridge.add_service("voice/say", lambda request: said.append(request) or {"outcome": "spoken"})

    def mood(request):
        bridge.emit("body/gesture", {"name": "idle", "state": "began"})  # the body's own: not printed
        for state in ("began", "over"):
            bridge.emit("body/gesture", {"name": request["gesture"], "state": state})
        return {"sent": True}

    bridge.add_service("body/mood", mood)
    run = subprocess.run(
        [node, str(HELLO)], env={"ROBOT": f"127.0.0.1:{bridge.port}"}, capture_output=True, text=True, timeout=20
    )
    assert run.returncode == 0, run.stderr
    assert run.stderr == ""
    lines = run.stdout.splitlines()
    assert lines[0].startswith("topics: ") and "room/presence" in lines[0].split()
    assert lines[1].startswith("services: ") and "voice/say" in lines[1].split()
    assert lines[2:] == [
        'room/presence: {"someone":false,"nobody_s":30}',
        'voice/say: {"outcome":"spoken"}',
        'body/gesture: {"name":"nod","state":"began"}',
        'body/gesture: {"name":"nod","state":"over"}',
        'body/mood: {"sent":true}',
        'demo/hello: {"text":"hi","from":"node"}',
    ]
    assert said == [{"text": "Hello from Node"}]
    assert not bridge.violations


@pytest.mark.skipif(not node or node_major() < 22, reason="needs Node 22 or newer")
def test_hello_says_so_when_no_lamp_answers():
    run = subprocess.run([node, str(HELLO)], env={"ROBOT": "127.0.0.1:1"}, capture_output=True, text=True, timeout=20)
    assert run.returncode == 1
    assert run.stderr == "no robot at ws://127.0.0.1:1: run pai doctor\n"


@pytest.mark.skipif(not node or node_major() < 22, reason="needs Node 22 or newer")
def test_hello_fails_when_the_lamp_closes_before_answering():
    # Tests' HOLD on #9519 (3 Dec): a bridge that took the say and closed, normally, before its
    # answer left hello.mjs exiting 0, its say, publish and readback never done.
    from websockets.sync.server import serve

    def peer(ws):
        ws.send(json.dumps({"op": "serverInfo", "name": "closing", "capabilities": ["services", "clientPublish"],
                            "supportedEncodings": ["json"]}))
        ws.send(json.dumps({"op": "advertise", "channels": [
            {"id": 1, "topic": "room/presence", "encoding": "json", "schemaName": "json"}]}))
        ws.send(json.dumps({"op": "advertiseServices", "services": [{"id": 1, "name": "voice/say", "type": "voice/say"}]}))
        for message in ws:
            if isinstance(message, bytes):  # the say's call: closed before any answer
                ws.close(1000, "bridge restarting before reply")
                return

    with serve(peer, "127.0.0.1", 0, subprotocols=["foxglove.websocket.v1"]) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        port = server.socket.getsockname()[1]
        run = subprocess.run([node, str(HELLO)], env={"ROBOT": f"127.0.0.1:{port}"}, capture_output=True, text=True, timeout=20)
    assert run.returncode == 1, run
    assert run.stdout.splitlines() == ["topics: room/presence", "services: voice/say"]
    assert run.stderr == "the connection closed before the program was done: bridge restarting before reply\n"


@pytest.mark.skipif(not node or node_major() < 22, reason="needs Node 22 or newer")
def test_hello_fails_when_the_nod_is_dropped(bridge):
    # Tests' HOLD on #9574 (3 Dec): a dropped nod took the success path and exited 0.
    bridge.add_service("voice/say", lambda request: {"outcome": "spoken"})

    def mood(request):
        bridge.emit("body/gesture", {"name": "nod", "state": "began"})
        bridge.emit("body/gesture", {"name": "nod", "state": "dropped", "why": "a hand holds it"})
        return {"sent": True}

    bridge.add_service("body/mood", mood)
    run = subprocess.run([node, str(HELLO)], env={"ROBOT": f"127.0.0.1:{bridge.port}"}, capture_output=True, text=True, timeout=20)
    assert run.returncode == 1, run
    assert run.stderr == "the nod was not played: dropped, a hand holds it\n"
    assert "demo/hello" not in run.stdout


@pytest.mark.skipif(not node or node_major() < 22, reason="needs Node 22 or newer")
def test_hello_asks_no_nod_of_a_lamp_without_body_gesture(bridge):
    # Tests' HOLD on #9574 (3 Dec): with body/gesture missing, the nod was still asked.
    bridge.add_service("voice/say", lambda request: {"outcome": "spoken"})
    asked = []
    bridge.add_service("body/mood", lambda request: asked.append(request) or {"sent": True})
    bridge.remove_topic("body/gesture")
    run = subprocess.run([node, str(HELLO)], env={"ROBOT": f"127.0.0.1:{bridge.port}"}, capture_output=True, text=True, timeout=20)
    assert run.returncode == 1, run
    assert run.stderr == "no topic body/gesture on this robot\n"
    assert asked == []


@pytest.mark.skipif(not node or node_major() < 22, reason="needs Node 22 or newer")
def test_hello_takes_no_earlier_nods_end_for_its_own(bridge):
    # Reviewer-three's HOLD on #9574 (3 Dec): an earlier nod's "over" resolved this nod, so a drop exited 0.
    bridge.add_service("voice/say", lambda request: {"outcome": "spoken"})

    def mood(request):
        bridge.emit("body/gesture", {"name": "nod", "state": "over"})  # the end of a nod already playing
        bridge.emit("body/gesture", {"name": "nod", "state": "dropped", "why": "a hand holds it"})
        time.sleep(0.3)  # the drop is told before the call is answered, as it can be (macOS CI, 7 Dec)
        return {"sent": True}

    bridge.add_service("body/mood", mood)
    run = subprocess.run([node, str(HELLO)], env={"ROBOT": f"127.0.0.1:{bridge.port}"}, capture_output=True, text=True, timeout=20)
    assert run.returncode == 1, run
    assert run.stderr == "the nod was not played: dropped, a hand holds it\n"
    assert "demo/hello" not in run.stdout
