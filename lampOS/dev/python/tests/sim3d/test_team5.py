"""TEAM-5 contract checks against the real localhost simulator and its lamp clock."""

import json
import time

import pytest
from test_sim import running_sim
from websockets.sync.client import connect

import lamp
from lamp.sim3d.protocol import SUBPROTOCOL
from lamp.sim3d.ring import Ring
from lamp.sim3d.scene import activity, sound_classes
from lamp.sim3d.world import Desk


@pytest.fixture(scope="module")
def team_sim(tmp_path_factory):
    with running_sim(tmp_path_factory.mktemp("team5-mirror")) as instance:
        yield instance


BASE = {"on": True, "colour": "warm", "level": 4}
BLUE = {"on": True, "colour": "blue", "level": 2}
GREEN = {"on": True, "colour": "green", "level": 3}


def request(source="skill:test", priority="skill", until=2_000_000, light=None, clock="sim"):
    return {"claim": {"source": source, "priority": priority, "clock_id": clock, "until_us": until},
            "light": light or BLUE}


def test_claim_expires_to_latest_person_setting():
    ring = Ring("sim", BASE)
    ring.request(request(), 1_000_000)
    assert ring.drawn(1_999_999) == BLUE
    assert ring.person == BASE
    assert ring.drawn(2_000_000) == BASE
    assert not ring.held


def test_renewal_keeps_order_and_person_command_suppresses_old_skill():
    ring = Ring("sim", BASE)
    ring.request(request("skill:one"), 1_000_000)
    ring.request(request("skill:two", light=GREEN), 1_000_000)
    ring.request(request("skill:one", until=3_000_000), 1_000_000)
    assert ring.drawn(1_000_000) == GREEN
    ring.command({**BASE, "level": 1})
    ring.request(request("skill:one", until=4_000_000), 1_000_000)
    assert ring.drawn(1_000_000) == {**BASE, "level": 1}
    ring.request(request("skill:new"), 1_000_000)
    assert ring.drawn(1_000_000) == BLUE


def test_priority_and_clock_boundaries():
    ring = Ring("sim", BASE)
    ring.request(request(priority="safety"), 1_000_000)
    ring.request(request("skill:new", light=GREEN), 1_000_000)
    assert ring.drawn(1_000_000) == BLUE
    ring.request(request(priority="person", clock="another", light=GREEN), 1_000_000)
    assert ring.drawn(1_000_000) == BLUE
    ring.request(request("skill:too-far", until=31_000_001), 1_000_000)
    assert "skill:too-far" not in ring.held
    ring.request(request("skill:edge", until=31_000_000), 1_000_000)
    assert "skill:edge" in ring.held


def test_claim_store_is_bounded_and_renewable():
    ring = Ring("sim", BASE)
    for i in range(17):
        ring.request(request(f"skill:{i}"), 1_000_000)
    assert len(ring.held) == 16 and "skill:16" not in ring.held
    ring.request(request("skill:0", until=3_000_000), 1_000_000)
    assert len(ring.held) == 16 and ring.held["skill:0"].until == 3_000_000


@pytest.mark.parametrize("t,state", [(0, "away"), (4, "at_desk"), (16, "at_desk"),
                                    (22, "at_desk"), (25, "away"), (40, "at_desk")])
def test_scripted_activity_shape(t, state):
    value = activity(t)
    assert value["state"] == state
    assert type(value["baseline"]) is bool
    assert value["for_s"] >= 0 and value["sitting_s"] >= 0
    if state == "away":
        assert value["sitting_s"] == 0


def test_classes_have_real_window_and_own_voice_shapes():
    value = sound_classes(8, 10_000_000, False)
    assert value["status"] == "scored" and value["own_voice"] == "clear"
    assert value["window"] == {"start_us": 9_500_000, "end_us": 10_000_000,
                               "completed_us": 10_000_000, "capture_epoch": 1}
    assert value["scores"]["music"] > 0.8
    assert sound_classes(24, 10_000_000, False)["scores"]["music"] < 0.1
    assert sound_classes(8, 10_000_000, True) == {"status": "unavailable", "reason": "own_voice"}
    json.dumps(value, allow_nan=False)


def test_wire_topics_clock_and_unsupported_services(team_sim):
    with connect(f"ws://{team_sim[0]}", subprotocols=[SUBPROTOCOL], proxy=None) as ws:
        ws.recv(timeout=2)
        topics = {row["topic"]: row for row in json.loads(ws.recv(timeout=2))["channels"]}
    with lamp.connect(team_sim[0]) as client:
        for name, typename in (("ears/classes", "SoundClasses"), ("room/activity", "RoomActivity"),
                               ("voice/state", "VoiceState"), ("expression/state", "ExpressionState")):
            assert topics[name]["schemaName"] == f"lamp_msgs/{typename}"
            assert topics[name]["lamp_kind"] == "latest"
            assert isinstance(client.latest(name, timeout=2), dict)
        assert topics["light/request"]["lamp_kind"] == "event"
        first = client.latest("expression/state")["stamp"]
        with client.listen("expression/state", timeout=2) as states:
            later = next(m["stamp"] for m in states if m["stamp"]["sequence"] > first["sequence"])
        assert later["clock_id"] == first["clock_id"]
        assert later["at_us"] > first["at_us"]
        assert client.apps() == []
        for service in ("think/slow",):
            assert service in client.services()
            with pytest.raises(lamp.ServiceError, match="expected {task: string}"):
                client.call(service, {}, timeout=2)


def test_wire_light_request_lapses_without_changing_person_setting(team_sim):
    with lamp.connect(team_sim[0]) as client, client.listen("light/drawn", timeout=3) as drawn:
        client.publish("light/command", BASE)
        clock = client.latest("expression/state")["stamp"]
        client.publish("light/request", request(until=clock["at_us"] + 1_000_000, clock=clock["clock_id"]))
        start = time.monotonic()
        assert next(value for value in drawn if value == BLUE) == BLUE
        assert client.latest("light/state") == BASE
        assert next(value for value in drawn if value == BASE) == BASE
        assert time.monotonic() - start < 2


def test_unknown_gesture_never_becomes_a_nod_or_replaces_motion():
    desk = Desk()
    try:
        desk.mood({"gesture": "nod"})
        active = desk.motion
        desk.events.clear()
        desk.mood({"gesture": "not-a-gesture"})
        assert desk.motion is active
        assert desk.events == [{"name": "not-a-gesture", "state": "dropped", "why": "dropped: not a gesture this body has", "reason": "not a gesture this body has"}]
    finally:
        desk.close()


def test_short_sitting_never_claims_a_posture_baseline():
    for second in range(108):
        value = activity(second)
        assert value["baseline"] is False
        assert value["state"] in ("away", "at_desk")
