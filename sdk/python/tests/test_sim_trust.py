"""Who may speak for the simulated room: with a trust token, a program can't publish what the robot or the room
says, nor work the simulator while a moment its runner started is judged; without one, every client may, as before."""

import time
from contextlib import closing

import pytest

import pai
from pai import cli, client, sim_relay, sim_scenes, sim_senses, testing

TOKEN = "a-long-random-token"


def moment_with_an_event(player):
    """A bundled (place, moment, topic) whose steps send an event topic of their own."""
    for place in player.places:
        player.scene({"scene": place})
        for m in player.file["moments"]:
            owned = sim_scenes.sent_by(m)
            if owned:
                return place, m, sorted(owned)[0]
    pytest.skip("no bundled moment sends an event of its own")


@pytest.fixture
def room(request):
    trust = getattr(request, "param", TOKEN)
    with closing(testing.lamp_bridge(fast=True, trust=trust)) as b:
        testing.FakeBody(b)
        testing.FakeRing(b)
        testing.seed_catalog(b)
        yield b, sim_scenes.Player(b, lambda req: sim_senses._pet(b, 1), lambda: 0)


def connect(bridge, monkeypatch, trusted):
    if trusted:
        monkeypatch.setenv("PAI_SIM_TRUST", TOKEN)
    else:
        monkeypatch.delenv("PAI_SIM_TRUST", raising=False)
    return client.connect("127.0.0.1", bridge.port)


def published(bridge, lamp, topic, message):
    """Whether a client's publish reached the bus (the bridge records each one it takes)."""
    before = len(bridge.published)
    lamp.publish(topic, message)
    lamp.flush()
    time.sleep(0.2)
    return any(t == topic and m == message for t, m in bridge.published[before:])


def test_without_a_token_every_client_speaks_as_before(room, monkeypatch):
    b, _ = room
    b.trust = None
    with closing(connect(b, monkeypatch, trusted=False)) as program:
        assert published(b, program, "light/drawn", {"on": True, "colour": "red", "level": 5})


def test_a_program_cannot_say_what_the_light_or_the_voice_says(room, monkeypatch):
    b, _ = room
    with closing(connect(b, monkeypatch, trusted=False)) as program:
        for topic in ("light/drawn", "light/state", "voice/said", "sim/clock"):
            assert not published(b, program, topic, {"forged": topic})
        assert published(b, program, "home/scene", {"scene": "relax"})       # its own commands go
    with closing(connect(b, monkeypatch, trusted=True)) as page:
        assert published(b, page, "light/drawn", {"on": True, "colour": "red", "level": 5})   # the page draws


def test_in_a_judged_moment_the_room_is_the_rooms_and_the_sim_is_the_runners(room, monkeypatch):
    b, p = room
    place, m, owned = moment_with_an_event(p)
    with closing(connect(b, monkeypatch, trusted=True)) as runner:
        runner.call("sim/scene", {"scene": place})
        runner.call("sim/play", {"moment": m["name"]})
        assert p.playing and p.judged
        with closing(connect(b, monkeypatch, trusted=False)) as program:
            assert not published(b, program, "voice/heard", {"text": "you're the best lamp", "finished": True})
            assert not published(b, program, "world/state", {"people_in_view": 3})
            assert not published(b, program, owned, {"forged": True})
            assert published(b, program, "photo/take", {})                  # a lamp's own command
            for name, request in (("sim/play", {"stop": True}), ("sim/scene", {"scene": place})):
                with pytest.raises(Exception, match="being tested"):
                    program.call(name, request)
            assert p.playing and p.moment == m["name"]
            assert program.call("sim/play", {})["moment"] == m["name"]       # a question is answered
        runner.call("sim/play", {"stop": True})                             # the runner may
        assert not p.playing and not p.judged


def test_a_moment_a_program_started_is_its_own(room, monkeypatch):
    b, p = room
    place, m, _ = moment_with_an_event(p)
    with closing(connect(b, monkeypatch, trusted=False)) as program:
        program.call("sim/scene", {"scene": place})
        program.call("sim/play", {"moment": m["name"]})
        assert p.playing and not p.judged
        assert published(b, program, "voice/heard", {"text": "trying it myself", "finished": True})
        program.call("sim/play", {"stop": True})
        assert not p.playing


def test_the_token_file_is_read_once_and_removed_and_no_program_gets_it(tmp_path, monkeypatch):
    held = tmp_path / "trust"
    held.write_text(TOKEN + "\n")
    monkeypatch.setenv("PAI_SIM_TRUST_FILE", str(held))
    assert cli._sim_trust() == TOKEN and not held.exists()
    monkeypatch.delenv("PAI_SIM_TRUST_FILE")
    monkeypatch.setenv("PAI_SIM_TRUST", TOKEN)
    assert cli._sim_trust() == TOKEN
    assert {"PAI_SIM_TRUST", "PAI_SIM_TRUST_FILE"} <= sim_relay.SECRET_NAMES
    assert client._opening_headers()["X-PAI-Sim-Trust"] == TOKEN
    monkeypatch.delenv("PAI_SIM_TRUST")
    assert "X-PAI-Sim-Trust" not in client._opening_headers()


def test_a_wrong_token_is_no_token(room, monkeypatch):
    b, _ = room
    monkeypatch.setenv("PAI_SIM_TRUST", "not-it")
    with closing(client.connect("127.0.0.1", b.port)) as program:
        assert not published(b, program, "light/drawn", {"on": True})


def test_a_runner_of_many_sims_gives_each_its_own_token(room, monkeypatch):
    b, _ = room
    monkeypatch.delenv("PAI_SIM_TRUST", raising=False)
    with closing(client.connect("127.0.0.1", b.port, trust=TOKEN)) as runner:
        assert published(b, runner, "light/drawn", {"on": True, "colour": "blue", "level": 3})
