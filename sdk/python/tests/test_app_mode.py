"""pai's app mode against the fake pai-control (DRAFT, sdk/docs/one-library.md, #11396)."""
from __future__ import annotations

import pytest

import pai
from pai import app_mode
from pai.fake_control import FakeControl, matches

MANIFEST = {
    "name": "desk-watch", "version": "1.0.0", "grants": ["speak", "light"],
    "topics": {"read": ["room/presence", "camera/*"], "publish": ["demo/*", "body/gaze_command"]},
}


@pytest.fixture
def control(monkeypatch):
    with FakeControl(MANIFEST) as fake:
        monkeypatch.setenv("PAI_APP_SOCKET", fake.path)
        monkeypatch.setattr(pai, "_default", None)
        yield fake
    pai.close()


def test_a_topic_grant_is_a_name_or_a_group():
    assert matches("room/presence", ["room/presence"])
    assert matches("camera/jpeg", ["camera/*"]) and matches("camera/a/b", ["camera/*"])
    assert not matches("camera", ["camera/*"]) and not matches("cameras/x", ["camera/*"])
    assert not matches("room/state", ["room/presence"])


def test_connect_in_an_app_opens_the_app_socket_with_the_manifests_grants(control):
    lamp = pai.connect()
    assert isinstance(lamp, app_mode.AppLamp)
    assert lamp.app == "desk-watch"
    assert lamp.topics_granted == MANIFEST["topics"]


def test_an_app_reads_a_granted_topic_raw_ones_included(control):
    pai.connect()
    with pai.listen("camera/jpeg", timeout=2) as frames:
        control.emit("camera/jpeg", {"frame_id": "camera", "data": "/9j/"})
        assert next(frames) == {"frame_id": "camera", "data": "/9j/"}


def test_a_topic_not_granted_to_read_is_refused(control):
    pai.connect()
    with pytest.raises(app_mode.NoGrant, match="no_grant"):
        pai.listen("mic1/audio", timeout=1)


def test_an_app_publishes_a_granted_topic_command_topics_included_as_it_is(control):
    pai.connect()
    pai.publish("demo/team", {"ready": True})
    pai.publish("body/gaze_command", {"yaw": 10})
    assert control.published == [("demo/team", {"ready": True}), ("body/gaze_command", {"yaw": 10})]


def test_a_topic_not_granted_to_publish_is_refused_and_nothing_goes_out(control):
    pai.connect()
    with pytest.raises(app_mode.NoGrant):
        pai.publish("light/request", {"claim": {"priority": "person"}})
    assert control.published == []


def test_the_ops_work_with_their_grants_and_not_without(control):
    pai.connect()
    pai.say("Hello")
    pai.light("blue", 2, 3)
    assert control.said == ["Hello"] and control.lights == [{"colour": "blue", "level": 2, "for_ms": 3000}]
    with pytest.raises(app_mode.NoGrant, match="body"):
        pai.gesture("nod")


def test_what_an_app_cannot_do_says_so(control):
    pai.connect()
    with pytest.raises(app_mode.AppModeError, match="only as a program"):
        pai.call("voice/say", {"text": "x"})
    with pytest.raises(app_mode.AppModeError, match="think fast"):
        pai.think_fast("hi")


def test_a_published_message_carries_the_app_outside_its_payload(control):
    from websockets.sync.client import unix_connect
    import json

    control.read = [*control.read, "demo/*"]  # a second app connection that may read what this one publishes
    with unix_connect(control.path) as reader:
        json.loads(reader.recv())  # welcome
        reader.send(json.dumps({"id": 0, "op": "hello", "client": "c_0", "sig": "A" * 86 + "=="}))
        json.loads(reader.recv())
        reader.send(json.dumps({"id": 1, "op": "topic.subscribe", "topics": ["demo/team"]}))
        json.loads(reader.recv())
        pai.connect()
        pai.publish("demo/team", {"ready": True, "by": "someone else"})
        event = json.loads(reader.recv(timeout=5))
    assert event == {"ev": "topic.message", "topic": "demo/team", "msg": {"ready": True, "by": "someone else"},
                     "by": {"app": control.manifest["name"]}}
