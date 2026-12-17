"""Exercise the same scene services as Mirror and the CLI, on loopback and with a controlled clock."""

from contextlib import closing
import json
import math
import shutil

import pytest

import pai
from pai import cli, sim_background, sim_scenes, sim_senses, testing


@pytest.fixture
def room(monkeypatch):
    monkeypatch.setattr(sim_scenes.Player, "run", lambda self: None)
    with closing(testing.lamp_bridge(fast=True)) as bridge:
        testing.seed_catalog(bridge)
        player = sim_senses.room(bridge)
        player.clock = lambda: 100
        yield bridge, player


def test_every_file_plays_to_the_end_and_can_be_restarted(room):
    bridge, player = room
    listing = player.listing({})
    assert {item["name"] for item in listing["scenes"]} >= {"home-morning", "home-night", "open-office", "meeting-room"}
    assert {item["name"] for item in listing["moments"]} >= {
        "focus-timer", "meeting-sidekick", "desk-greeter", "build-light", "do-not-disturb", "rubber-duck"}
    for item in listing["moments"]:
        for speed in (1, 4):
            state = player.select({"name": item["name"], "speed": speed}, play=True)
            assert state["playing"] and state["scene"] == item["scene"] and state["elapsed_s"] == 0
            end = player.advance(100 + item["duration_s"] / speed)
            assert not end["playing"] and end["elapsed_s"] == item["duration_s"]
            assert bridge.kept["sim/scene"] == end and player.index == len(player.events)
            assert not any(person["speaking"] for person in end["people"])


def test_a_guest_is_seen_heard_and_leaves(room):
    bridge, player = room
    state = player.select({"name": "desk-greeter", "speed": 2}, play=True)
    assert state["people"] == [] and not bridge.kept["room/presence"]["someone"]
    with pai.connect(f"127.0.0.1:{bridge.port}") as lamp, lamp.listen("voice/heard", timeout=3) as words, \
            lamp.listen("controls/pet", timeout=3) as touches, lamp.listen("room/stood_up", timeout=3) as stands, \
            lamp.listen("ears/sudden", timeout=3) as knocks:
        bridge.wait_for(lambda: {"ears/sudden", "voice/heard", "controls/pet", "room/stood_up"} <= set(bridge.subscribed()))
        walker, = player.advance(102)["people"]
        assert walker["pose"] == "walking" and walker["x"] == pytest.approx(0.39)
        assert bridge.kept["ears/classes"]["scores"]["footsteps"] == 1
        player.advance(102.5)
        assert next(knocks)["short"] and bridge.kept["ears/classes"]["scores"]["door"] == 1
        assert bridge.kept["room/presence"]["someone"]
        player.advance(105)
        face, = bridge.kept["humans/faces/tracked"]["faces"]
        assert face["speaking"]["state"] == "yes" and 0 <= face["xmin"] < face["xmax"] <= 1
        assert next(words)["text"] == "Good morning!"
        assert bridge.kept["ears/level"]["level_db"] == -26
        player.advance(110)
        assert next(touches)["ended"]
        seated, = bridge.kept["humans/faces/tracked"]["faces"]
        assert seated["id"] == face["id"] and seated["ymin"] > face["ymin"]
        assert seated["speaking"]["state"] == "no"
        assert bridge.kept["room/activity"]["sitting_s"] == 6
        player.advance(119)
        assert next(stands) == {"side": "left", "sitting_s": 11}
        assert bridge.kept["humans/faces/tracked"]["faces"] == []
        assert not bridge.kept["room/presence"]["someone"]


def test_switch_clears_speech_air_and_push_and_cancels_pending_work(room):
    bridge, player = room
    player.select({"name": "meeting-sidekick"}, play=True)
    player.advance(131)
    assert bridge.kept["air/state"]["feel"] == "stuffy"
    player.apply({"action": "push", "person": "alex"})
    assert bridge.kept["body/hand"]["pushed"]
    state = player.select({"name": "home-night"})
    assert not state["playing"] and not bridge.kept["body/hand"]["pushed"]
    assert bridge.kept["air/state"] == sim_senses.AIR
    assert bridge.kept["eyes/light"]["luma"] < 30
    assert player.advance(200) == state
    with pai.connect(f"127.0.0.1:{bridge.port}") as lamp, lamp.listen("sim/world", timeout=3) as events:
        bridge.wait_for(lambda: "sim/world" in bridge.subscribed())
        player.select({"name": "do-not-disturb"}, play=True)
        player.advance(105)
        assert next(events)["kind"] == "calendar" and bridge.kept["room/state"]["state"] == "busy"
        player.select({"name": "build-light"}, play=True)
        player.advance(200)
        assert bridge.kept["room/state"]["state"] == "quiet"
        assert [next(events)["text"] for _ in range(4)] == ["running", "failed", "running", "passed"]


def test_bad_input_keeps_the_current_moment(room, tmp_path):
    bridge, player = room
    state = player.select({"name": "focus-timer"}, play=True)
    for request in ({"name": "../file"}, {"name": None}, *({"name": "focus-timer", "speed": n}
                                                          for n in (0, 101, True, math.nan, math.inf))):
        with pytest.raises(ValueError):
            player.select(request, play=True)
        assert bridge.kept["sim/scene"] == state
    shutil.copy(sim_scenes.FILES / "home-morning.json", tmp_path)
    path = tmp_path / "bad.json"
    for events in ([{"at": 0, "action": "run", "person": "alex"}],
                   [{"at": 100, "action": "pat", "person": "alex"}],
                   [{"at": 1, "action": "leave", "person": "absent"}]):
        path.write_text(json.dumps(dict(scene="home-morning", title="Invalid", duration_s=30, events=events)))
        with pytest.raises(ValueError, match="bad"):
            sim_scenes.catalog(tmp_path)


def test_cli_and_mirror_share_the_same_live_simulator(monkeypatch, capsys, tmp_path):
    monkeypatch.setenv("ROBOT", "not-a-simulator.invalid")
    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path))
    with closing(testing.lamp_bridge(fast=True)) as bridge:
        testing.seed_catalog(bridge)
        sim_senses.room(bridge)
        address = f"127.0.0.1:{bridge.port}"
        with sim_background.foreground(address), pai.connect(address) as mirror:
            assert cli.main(["sim", "scene", "--json"]) == 0
            assert json.loads(capsys.readouterr().out) == mirror.call("sim/scenes", {})
            assert cli.main(["sim", "scene", "home-night"]) == 0
            assert "Switching to home-night... done" in capsys.readouterr().out
            assert mirror.latest("sim/scene")["scene"] == "home-night"
            assert cli.main(["sim", "play", "build-light", "--speed", "100", "--json"]) == 0
            assert json.loads(capsys.readouterr().out)["playing"]
            bridge.wait_for(lambda: not bridge.kept["sim/scene"]["playing"], timeout=5)
            assert mirror.latest("sim/scene")["elapsed_s"] == 35
            assert mirror.call("sim/scene", {"name": "meeting-room"})["moment"] is None
            assert len(mirror.latest("humans/faces/tracked")["faces"]) == 2
            assert cli.main(["sim", "play", "build-light", "--speed", "nan"]) == 2
            assert cli.main(["sim", "scene", "home-night", "--robot", address]) == 2
            assert cli.main(["sim", "play", "unknown"]) != 0
            assert mirror.latest("sim/scene")["scene"] == "meeting-room"
            assert "Try:\n  pai sim play" in capsys.readouterr().err
            assert cli.main(["sim", "people", "0"]) == 0
            assert mirror.latest("sim/scene")["people"] == []
            assert mirror.latest("humans/faces/tracked")["faces"] == []
