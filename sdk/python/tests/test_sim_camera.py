"""Two Mirror pages and an SDK listener on the same simulator, using synthetic frames."""

import json
import struct
from contextlib import ExitStack

import pytest
from websockets.sync.client import connect

from pai.sim_senses import Camera
from pai.testing import SUBPROTOCOL, FakeBridge


def publish(ws, channel, **message):
    ws.send(struct.pack("<BI", 1, channel) + json.dumps(message).encode())


def read(ws):
    while isinstance(data := ws.recv(timeout=3), str):
        assert json.loads(data)["op"] != "status", data
    return json.loads(data[13:])


@pytest.mark.parametrize("card", [True, False])
@pytest.mark.parametrize(("claim", "source_name"), [
    ({}, "webcam"), ({"source": "head"}, "head"), ({"source": "off"}, "webcam"),
])
def test_camera_follows_the_last_page_to_turn_it_on(card, claim, source_name):
    with ExitStack() as stack:
        bridge = FakeBridge()
        stack.callback(bridge.close)
        jpeg = bridge.add_topic("camera/jpeg", kind="latest", kept={"data": "old"})
        camera = bridge.camera = Camera(bridge, card)
        source = next(i for i, c in bridge.channels.items() if c["topic"] == "sim/camera/source")

        def join(origin="http://localhost:8000"):
            ws = stack.enter_context(connect(f"ws://127.0.0.1:{bridge.port}", origin=origin, subprotocols=[SUBPROTOCOL]))
            ws.send(json.dumps({"op": "advertise", "channels": [
                {"id": i, "topic": topic, "encoding": "json", "schemaName": "json"}
                for i, topic in enumerate(["sim/camera", "camera/jpeg", "sim/camera/source"])
            ]}))
            ws.send(json.dumps({"op": "subscribe", "subscriptions": [
                {"id": 1, "channelId": jpeg}, {"id": 2, "channelId": source}
            ]}))
            return ws

        a, program = join(), join(None)
        idle = {"source": "test-card" if card else "off", "id": ""}
        assert read(a) == read(program) == idle
        camera.tick()
        if card:
            assert read(a)["frame_id"] == read(program)["frame_id"] == "camera"
        else:
            publish(program, 1, heard="camera/jpeg")
            assert read(program) == read(a) == {"heard": "camera/jpeg"}
        publish(a, 0, on=True, id="a", **claim)
        assert read(a) == read(program) == {"source": source_name, "id": "a"}
        camera.tick()
        publish(program, 1, data="competing SDK frame")
        publish(a, 1, data="first")
        assert read(a) == read(program) == {"data": "first"}
        b = join()
        assert read(b) == {"source": source_name, "id": "a"}
        publish(a, 1, data="private")
        assert read(a) == read(program) == {"data": "private"}
        publish(b, 2, source="off")
        publish(b, 0, on=True, id="b")
        assert read(b) == read(a) == read(program) == {"source": "webcam", "id": "b"}
        publish(a, 1, data="late")
        publish(a, 0, on=False)
        publish(b, 1, data="second")
        assert read(b) == read(program) == {"data": "second"}
        b.close()
        assert read(a) == read(program) == idle
        publish(a, 0, on=True, id="again")
        assert read(a)["id"] == "again"
        publish(a, 0, on=False)
        assert read(a) == idle
        publish(a, 0, on=True, id="stalled")
        assert read(a)["id"] == "stalled"
        camera.deadline = 0
        camera.tick()
        assert read(a) == idle
        if card:
            assert read(a)["frame_id"] == "camera"
        else:
            publish(a, 1, data="late browser frame")
            publish(a, 0, on=True, id="last")
            assert read(a) == {"source": "webcam", "id": "last"}
        assert "camera/jpeg" not in bridge.kept
        assert not bridge.published
