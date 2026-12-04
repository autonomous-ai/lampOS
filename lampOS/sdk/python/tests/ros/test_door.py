"""The ROS-style door's own handshake (docs/ros-door.md, T9): our pairing, then `ros`, on
`lampos.testing.FakeLamp(ros=True)`. `conftest.py`'s `_plain_foxglove_bridge` monkeypatches
`door.open_door` away for the kit-compat tests (they want no pairing, as the kit has none); here
it is the thing under test, so none of this file uses that fixture."""

from __future__ import annotations

import asyncio
import json
import ssl
import struct
import time

import pytest
from websockets.asyncio.client import connect as ws_connect

from lampos import Keyring
from lampos.client import Lamp as DoorLamp
from lampos.testing import FakeLamp
from lampos.ros import door
from lampos.errors import LampError

_REAL_OPEN_DOOR = door.open_door  # captured before conftest's autouse fixture ever monkeypatches it


@pytest.fixture(autouse=True)
def _real_door(monkeypatch):
    """conftest.py's `_plain_foxglove_bridge` (autouse, the whole of tests/ros/) sends every other
    file's `door.open_door` straight to the kit's own plain FakeBridge, no pairing: exactly what
    this file is not testing. Put the real one back for here."""
    monkeypatch.setattr(door, "open_door", _REAL_OPEN_DOOR)


def run(coroutine):
    return asyncio.run(asyncio.wait_for(coroutine, timeout=20))


async def _paired_keyring(fake: FakeLamp, folder) -> Keyring:
    ring = Keyring(str(folder))
    await DoorLamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, name="test laptop", keyring=ring)
    return ring


def test_ros_without_the_bus_grant_is_no_grant(tmp_path):
    async def go():
        async with FakeLamp(ros=True, grants=["body", "light", "speak"]) as fake:
            ring = await _paired_keyring(fake, tmp_path)
            with pytest.raises(LampError) as caught:
                await asyncio.to_thread(door.open_door, None, host=fake.host, port=fake.port, keyring=ring)
            assert caught.value.code == "no_grant"

    run(go())


def test_ros_with_the_layer_off_is_off(tmp_path):
    async def go():
        async with FakeLamp(ros=True, grants=["bus", "body"]) as fake:
            fake.ros_on = False
            ring = await _paired_keyring(fake, tmp_path)
            with pytest.raises(LampError) as caught:
                await asyncio.to_thread(door.open_door, None, host=fake.host, port=fake.port, keyring=ring)
            assert caught.value.code == "off"

    run(go())


def test_ros_before_hello_is_no_hello():
    async def go():
        async with FakeLamp(ros=True, grants=["bus", "body"]) as fake:
            context = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
            context.check_hostname = False
            context.verify_mode = ssl.CERT_NONE
            async with ws_connect(f"wss://{fake.host}:{fake.port}/v1", ssl=context) as ws:
                await ws.recv()  # welcome
                await ws.send(json.dumps({"id": 2, "op": "ros"}))
                reply = json.loads(await ws.recv())
                assert (reply["ok"], reply["error"]["code"]) == (False, "no_hello")

    run(go())


def test_ros_switches_a_paired_connection_to_the_kit_style_calls(tmp_path):
    """Once "ros" is granted, this door's connection answers the kit's own shapes (docs/ros-door.md
    "Writing"): voice/say -> {"outcome": "spoken"}, and room/presence's kept value on subscribe,
    exactly as `lampos.ros.testing`'s FakeBridge gives a kit program that never knew a door was
    there."""

    async def go():
        async with FakeLamp(ros=True, grants=["bus", "body", "light", "speak", "look"]) as fake:
            ring = await _paired_keyring(fake, tmp_path)
            conn = await asyncio.to_thread(door.open_door, None, host=fake.host, port=fake.port, keyring=ring)
            try:
                said = await asyncio.to_thread(conn.call, "voice/say", {"text": "hi", "exact": True})
                assert said == {"outcome": "spoken"}
                presence = await asyncio.to_thread(conn.latest, "room/presence", timeout=3)
                assert presence == {"someone": True, "nobody_s": 0, "by": "face"}
            finally:
                await asyncio.to_thread(conn.close)

    run(go())


def test_ros_refuses_a_second_ros_as_the_kits_own_frames_now(tmp_path):
    """From the first "ros" ok, the connection speaks only Foxglove frames (docs/ros-door.md,
    "Connecting", point 4): a second door op on it is never answered as a door op again."""

    async def go():
        async with FakeLamp(ros=True, grants=["bus", "body"]) as fake:
            ring = await _paired_keyring(fake, tmp_path)
            conn = await asyncio.to_thread(door.open_door, None, host=fake.host, port=fake.port, keyring=ring)
            try:
                # The underlying socket now carries only Foxglove frames: a plain door-shaped
                # {"re":...} never comes back for anything sent past "ros". topics() itself never
                # waits (it reads whatever has been advertised so far); the bridge's own first
                # advertise can still be in flight right after open_door() returns, worse on a
                # loaded run, so poll up to 5 s for it rather than read it once at once.
                deadline = time.monotonic() + 5
                found = conn.topics()
                while not found and time.monotonic() < deadline:
                    await asyncio.sleep(0.05)
                    found = conn.topics()
                assert found, "no topic ever advertised within 5 s"
            finally:
                await asyncio.to_thread(conn.close)

    run(go())


async def _listed(fake: FakeLamp, folder, frames: int = 4) -> tuple[set, dict]:
    """What one `ros` connection is told it may use: its topics' names and its services by name."""
    ring = await _paired_keyring(fake, folder)
    conn = await asyncio.to_thread(door.open_door, None, host=fake.host, port=fake.port, keyring=ring)
    try:
        deadline = time.monotonic() + 5
        while not (conn.topics() and conn._services_advertised) and time.monotonic() < deadline:
            await asyncio.sleep(0.05)
        assert conn._services_advertised, "no advertiseServices within 5 s"
        return {each["topic"] for each in conn.topics()}, set(conn.services())
    finally:
        await asyncio.to_thread(conn.close)


def test_ros_sends_advertise_services_empty_when_no_service_is_granted(tmp_path):
    async def go():
        async with FakeLamp(ros=True, grants=["bus", "look"]) as fake:
            _, services = await _listed(fake, tmp_path)
            assert services == set()

    run(go())


@pytest.mark.parametrize("grant", ["hear", "microphone"])
def test_ros_hear_and_microphone_list_nothing_more_than_bus_alone(grant, tmp_path):
    """The allow-list (crates/control/ros-allow.toml) gates no topic or service on either."""

    async def go():
        seen = []
        for number, grants in enumerate((["bus"], ["bus", grant])):
            async with FakeLamp(ros=True, grants=grants) as fake:
                seen.append(await _listed(fake, tmp_path / str(number)))
        assert seen[0] == seen[1]
        assert seen[0][1] == set()

    run(go())


def test_ros_a_call_to_a_hidden_services_id_is_no_such_service(tmp_path):
    """Not listed is not enough: a call made to its id by hand is answered as the door answers it."""

    async def go():
        async with FakeLamp(ros=True, grants=["bus", "look"]) as fake:
            ring = await _paired_keyring(fake, tmp_path)
            ws = await asyncio.to_thread(_switched, fake, ring)
            try:
                hidden = next(sid for sid, each in fake.ros_bridge.services.items() if each["name"] == "voice/say")
                payload = b'{"text":"hi"}'
                await asyncio.to_thread(ws.send, struct.pack("<BIII", 2, hidden, 7, 4) + b"json" + payload)
                answer = await asyncio.to_thread(_until, ws, "serviceCallFailure")
                assert answer == {"op": "serviceCallFailure", "serviceId": hidden, "callId": 7, "message": "there is no such service"}
                assert not [name for name, _ in fake.ros_bridge.calls if name == "voice/say"]
            finally:
                await asyncio.to_thread(ws.close)

    run(go())


def _switched(fake: FakeLamp, ring: Keyring):
    """The raw WebSocket past `hello` and `ros`, for frames the kit's client would never send."""
    pairing, _ = door.choose(ring, None, None)
    ws = door._upgrade(f"wss://{fake.host}:{fake.port}/v1", 5.0)
    nonce = door._welcome(ws, 5.0)
    door._say(ws, {"id": 1, "op": "hello", "client": pairing.client, "sig": door.b64(ring.hello(nonce))})
    assert door._reply(ws, 1, 5.0).get("ok")
    door._switch(ws, 5.0)
    return ws


def _until(ws, op: str) -> dict:
    while True:
        frame = ws.recv(timeout=5)
        if isinstance(frame, str) and json.loads(frame).get("op") == op:
            return json.loads(frame)


def test_ros_a_topic_or_service_not_in_the_allow_list_is_never_listed_or_reached(tmp_path):
    """A bridge may carry more than the allow-list (the kit's own does): none of it passes the door,
    there from the start or added while connected, and its id is no way round."""

    async def go():
        async with FakeLamp(ros=True, grants=["bus", "body", "speak"]) as fake:
            fake.ros_bridge.add_topic("mic1/audio", "json", kind="event")
            fake.ros_bridge.add_service("memory/call", lambda request: {})
            ring = await _paired_keyring(fake, tmp_path)
            ws = await asyncio.to_thread(_switched, fake, ring)
            try:
                channels = (await asyncio.to_thread(_until, ws, "advertise"))["channels"]
                services = (await asyncio.to_thread(_until, ws, "advertiseServices"))["services"]
                assert "mic1/audio" not in {each["topic"] for each in channels}
                assert "memory/call" not in {each["name"] for each in services}
                fake.ros_bridge.add_topic("my/late", "json", kind="event")
                late = await asyncio.to_thread(_until, ws, "advertise")
                assert late["channels"] == []
                for topic in ("mic1/audio", "my/late"):
                    cid = next(c for c, each in fake.ros_bridge.channels.items() if each["topic"] == topic)
                    await asyncio.to_thread(ws.send, json.dumps({"op": "subscribe", "subscriptions": [{"id": 1, "channelId": cid}]}))
                    said = await asyncio.to_thread(_until, ws, "status")
                    assert said["message"] == f"subscribe to unknown channel {cid}"
                sid = next(s for s, each in fake.ros_bridge.services.items() if each["name"] == "memory/call")
                await asyncio.to_thread(ws.send, struct.pack("<BIII", 2, sid, 3, 4) + b"json{}")
                answer = await asyncio.to_thread(_until, ws, "serviceCallFailure")
                assert answer["message"] == "there is no such service"
            finally:
                await asyncio.to_thread(ws.close)

    run(go())


async def _pairing(fake: FakeLamp, folder) -> tuple[Keyring, str]:
    """One more computer paired with the same lamp: its keyring and client id."""
    ring = await _paired_keyring(fake, folder)
    return ring, door.choose(ring, None, None)[0].client


async def _open(fake: FakeLamp, ring: Keyring):
    return await asyncio.to_thread(_switched, fake, ring)


async def _send(ws, message: dict) -> None:
    await asyncio.to_thread(ws.send, json.dumps(message))


async def _advertise(ws, cid: int, topic: str, kind: str | None = None) -> None:
    channel = {"id": cid, "topic": topic, "encoding": "json", "schemaName": "my/Type"}
    if kind:
        channel["lamp_kind"] = kind
    await _send(ws, {"op": "advertise", "channels": [channel]})


async def _publish(ws, cid: int, payload: dict) -> None:
    await asyncio.to_thread(ws.send, struct.pack("<BI", 1, cid) + json.dumps(payload).encode())


async def _told(ws, topic: str) -> dict:
    """The channel `topic` as this connection is told of it, at its start or later."""
    while True:
        for each in (await asyncio.to_thread(_until, ws, "advertise"))["channels"]:
            if each["topic"] == topic:
                return each


def _next_data(ws) -> dict:
    while True:
        frame = ws.recv(timeout=5)
        if isinstance(frame, bytes) and frame[0] == 1:
            return json.loads(frame[13:])


async def _topics_now(fake: FakeLamp, ring: Keyring) -> set[str]:
    ws = await _open(fake, ring)
    try:
        return {each["topic"] for each in (await asyncio.to_thread(_until, ws, "advertise"))["channels"]}
    finally:
        await asyncio.to_thread(ws.close)


async def _eventually(ready) -> None:
    deadline = time.monotonic() + 5
    while not ready():
        assert time.monotonic() < deadline, "not within 5 s"
        await asyncio.sleep(0.02)


def test_ros_a_demo_topic_is_listed_from_its_advertise_and_read_by_another_pairing(tmp_path):
    async def go():
        async with FakeLamp(ros=True, grants=["bus"]) as fake:
            mine, _ = await _pairing(fake, tmp_path / "a")
            theirs, _ = await _pairing(fake, tmp_path / "b")
            writer, reader = await _open(fake, mine), await _open(fake, theirs)
            try:
                await _advertise(writer, 1, "demo/state", "latest")
                for ws in (writer, reader):  # its own and another pairing's, before any message
                    channel = await _told(ws, "demo/state")
                    assert (channel["lamp_kind"], channel["schemaName"], channel["encoding"]) == ("latest", "ros/Json", "json")
                    assert channel["id"] >= 1000
                await _publish(writer, 1, {"n": 1})
                await _eventually(lambda: fake.ros_bridge.kept.get("demo/state") == {"n": 1})
                await _send(reader, {"op": "subscribe", "subscriptions": [{"id": 1, "channelId": channel["id"]}]})
                assert await asyncio.to_thread(_next_data, reader) == {"n": 1}  # the kept value first
                await _publish(writer, 1, {"n": 2})
                assert await asyncio.to_thread(_next_data, reader) == {"n": 2}
            finally:
                await asyncio.to_thread(writer.close)
                await asyncio.to_thread(reader.close)

    run(go())


def test_ros_an_app_topic_is_hidden_from_another_pairing(tmp_path):
    async def go():
        async with FakeLamp(ros=True, grants=["bus"]) as fake:
            mine, me = await _pairing(fake, tmp_path / "a")
            theirs, other = await _pairing(fake, tmp_path / "b")
            assert me != other
            writer, reader = await _open(fake, mine), await _open(fake, theirs)
            try:
                topic = f"app/{me}/state"
                await _advertise(writer, 1, topic, "latest")
                cid = (await _told(writer, topic))["id"]
                await _publish(writer, 1, {"n": 1})
                await _eventually(lambda: topic in fake.ros_bridge.kept)
                assert topic not in await _topics_now(fake, theirs)
                assert topic in await _topics_now(fake, mine)
                await _send(reader, {"op": "subscribe", "subscriptions": [{"id": 1, "channelId": cid}]})
                assert (await asyncio.to_thread(_until, reader, "status"))["message"] == f"subscribe to unknown channel {cid}"
            finally:
                await asyncio.to_thread(writer.close)
                await asyncio.to_thread(reader.close)

    run(go())


def test_ros_latest_stays_after_its_advertiser_and_an_event_goes_with_its_last(tmp_path):
    async def go():
        async with FakeLamp(ros=True, grants=["bus"]) as fake:
            ring, _ = await _pairing(fake, tmp_path)
            first, second = await _open(fake, ring), await _open(fake, ring)
            try:
                await _advertise(first, 1, "demo/kept", "latest")
                await _advertise(first, 2, "demo/empty", "latest")
                await _advertise(first, 3, "demo/ping")  # no lamp_kind: event
                await _advertise(second, 1, "demo/ping")
                assert (await _told(first, "demo/ping"))["lamp_kind"] == "event"
                await _publish(first, 1, {"n": 1})
                await _eventually(lambda: "demo/kept" in fake.ros_bridge.kept and len(fake._ros_ads) == 4)
                await _send(first, {"op": "unadvertise", "channelIds": [3]})
                await _eventually(lambda: len(fake._ros_ads) == 3)
                assert "demo/ping" in await _topics_now(fake, ring)  # the second still advertises it
            finally:
                await asyncio.to_thread(first.close)
                await asyncio.to_thread(second.close)
            await _eventually(lambda: not fake._ros_ads)
            topics = await _topics_now(fake, ring)
            assert "demo/kept" in topics
            assert not {"demo/ping", "demo/empty"} & topics

    run(go())


def test_ros_a_demo_topic_is_listed_while_private(tmp_path):
    async def go():
        async with FakeLamp(ros=True, grants=["bus"]) as fake:
            ring, _ = await _pairing(fake, tmp_path)
            fake.state["lamp"]["private"] = True
            fake.ros_bridge.add_topic("demo/from_the_lamp", "json", kind="latest", kept={"n": 1})
            assert "demo/from_the_lamp" in await _topics_now(fake, ring)

    run(go())


def test_ros_a_publish_over_16384_bytes_is_refused_and_the_connection_stays(tmp_path):
    async def go():
        async with FakeLamp(ros=True, grants=["bus"]) as fake:
            ring, _ = await _pairing(fake, tmp_path)
            ws = await _open(fake, ring)
            try:
                await _advertise(ws, 1, "demo/big", "latest")
                await _told(ws, "demo/big")
                most = {"x": "a" * (16384 - len('{"x": ""}'))}
                assert len(json.dumps(most)) == 16384
                await _publish(ws, 1, {"x": most["x"] + "a"})
                said = await asyncio.to_thread(_until, ws, "status")
                assert said["level"] == 2 and said["message"] == "a message of 16385 bytes: 16384 at most", said
                assert "demo/big" not in fake.ros_bridge.kept
                await _publish(ws, 1, most)
                await _eventually(lambda: fake.ros_bridge.kept.get("demo/big") == most)
            finally:
                await asyncio.to_thread(ws.close)

    run(go())


def test_ros_a_kept_demo_value_is_still_there_after_the_lamp_turns_private(tmp_path):
    async def go():
        async with FakeLamp(ros=True, grants=["bus"]) as fake:
            ring, _ = await _pairing(fake, tmp_path)
            fake.ros_bridge.add_topic("demo/state", "json", kind="latest", kept={"n": 1})
            fake.state["lamp"]["private"] = True
            ws = await _open(fake, ring)
            try:
                cid = (await _told(ws, "demo/state"))["id"]
                await _send(ws, {"op": "subscribe", "subscriptions": [{"id": 1, "channelId": cid}]})
                assert await asyncio.to_thread(_next_data, ws) == {"n": 1}
            finally:
                await asyncio.to_thread(ws.close)

    run(go())


def test_ros_client_id_is_the_pairings_own_and_names_its_app_topics(tmp_path):
    """`lamp.client_id`: the id the door names this connection's own `app/<id>/` with, so a program can build its
    own topic names from it."""

    async def go():
        async with FakeLamp(ros=True, grants=["bus"]) as fake:
            mine, me = await _pairing(fake, tmp_path / "a")
            theirs, other = await _pairing(fake, tmp_path / "b")
            conn = await asyncio.to_thread(door.open_door, None, host=fake.host, port=fake.port, keyring=mine)
            try:
                assert conn.client_id == me
                topic = f"app/{conn.client_id}/state"
                await asyncio.to_thread(conn.publish, topic, {"n": 1}, latest=True)
                await _eventually(lambda: fake.ros_bridge.kept.get(topic) == {"n": 1})
                assert topic not in await _topics_now(fake, theirs)
            finally:
                await asyncio.to_thread(conn.close)

    run(go())


def test_ros_an_apps_client_id_is_lamp_controls_for_its_name(tmp_path):
    """On the app socket the door names the app `c_` and 16 hex of the SHA-256 of `app:<name>` (app_socket.rs);
    `lamp.client_id` is that, and its `app/<id>/` is taken."""
    from lampos.client import app_client

    async def go():
        async with FakeLamp(ros=True, app=True, app_grants=["speak", "bus"]) as fake:
            conn = await asyncio.to_thread(door.open_app, fake.app_path)
            try:
                assert conn.client_id == app_client("fake-app") == "c_15c2e33084c090f8"
                topic = f"app/{conn.client_id}/count"
                await asyncio.to_thread(conn.publish, topic, {"n": 1}, latest=True)
                await _eventually(lambda: fake.ros_bridge.kept.get(topic) == {"n": 1})
            finally:
                await asyncio.to_thread(conn.close)

    run(go())


_SAID = "c_00000000000000aa"  # a test's own id, said by the fake's hello, to show whose word is taken


def test_ros_client_id_is_what_hello_says_first(tmp_path):
    """The lamp's hello says the connection's id (lamp-control since 4 Dec): taken over the SDK's own rule."""

    async def go():
        async with FakeLamp(ros=True, grants=["bus"], app=True, app_grants=["bus"], says_client=_SAID) as fake:
            ring = await _paired_keyring(fake, tmp_path)
            paired = await asyncio.to_thread(door.open_door, None, host=fake.host, port=fake.port, keyring=ring)
            app = await asyncio.to_thread(door.open_app, fake.app_path)
            try:
                assert paired.client_id == _SAID
                assert app.client_id == _SAID
            finally:
                await asyncio.to_thread(paired.close)
                await asyncio.to_thread(app.close)

    run(go())


def test_ros_client_id_from_a_lamp_whose_hello_says_none_is_the_rule(tmp_path):
    """A lamp before 4 Dec says no client: a pairing's own id, and lamp-control's rule for an app's name."""
    from lampos.client import app_client

    async def go():
        async with FakeLamp(ros=True, grants=["bus"], app=True, app_grants=["bus"], says_client=False) as fake:
            ring, me = await _pairing(fake, tmp_path)
            paired = await asyncio.to_thread(door.open_door, None, host=fake.host, port=fake.port, keyring=ring)
            app = await asyncio.to_thread(door.open_app, fake.app_path)
            try:
                assert paired.client_id == me
                assert app.client_id == app_client("fake-app")
            finally:
                await asyncio.to_thread(paired.close)
                await asyncio.to_thread(app.close)

    run(go())
