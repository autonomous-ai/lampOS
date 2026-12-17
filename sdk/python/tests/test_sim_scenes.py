"""Scene files, playback and the same local services used by the CLI and Mirror."""

import json
import threading
import time
from contextlib import closing
from copy import deepcopy

import pytest

import pai
from pai import cli, sim_background, sim_files, sim_scenes, sim_senses, testing


@pytest.fixture
def room():
    with closing(testing.lamp_bridge(fast=True)) as b:
        testing.FakeBody(b)
        testing.FakeRing(b)
        testing.seed_catalog(b)
        b.add_topic("room/stood_up", kind="event")
        yield b, sim_scenes.Player(b, lambda req: sim_senses._pet(b, 1), lambda: 0)


def test_every_moment_checks_actual_responses(room):
    b, p = room
    assert b.kept["air/state"] == sim_senses.AIR
    assert b.kept["ears/level"] == sim_senses.QUIET
    assert b.kept["room/presence"] == {"someone": True, "nobody_s": 0, "by": "face"}
    assert len(p.scene({})["scenes"]) >= 4
    played = set()
    for place in p.places:
        p.scene({"scene": place})
        for m in p.play({})["moments"]:
            played.add(m["name"])
            for speed, example in ((1, False), (4, True)):
                start = p.play({"moment": m["name"], "speed": speed, "example": example})
                assert start["playing"] and start["elapsed_s"] == 0
                state = p.advance(m["lasts"] / speed)
                assert not state["playing"] and state["elapsed_s"] == m["lasts"]
                assert not any(person["speaking"] for person in state["people"])
                assert state == b.kept["sim/stage"]
                assert all(g["status"] == "met" for g in state["goals"]) == example, (place, state["goals"])
    assert played >= {
        "focus-timer",
        "build-light",
        "rubber-duck",
        "meeting-sidekick",
        "desk-greeter",
        "do-not-disturb",
        "agent-check-in",
        "ask-the-handbook",
        "fresh-air-break",
        "pitch-practice",
        "recipe-steps",
        "onion-check",
        "calorie-coach",
        "candle-story",
        "sunrise-wake",
        "movie-night",
        "doorbell",
        "keep-on-time",
        "night-light",
        "find-the-remote",
        "review-nudge",
    }


def test_pause_and_clock(room):
    b, p = room
    now = [0]
    p.clock = lambda: now[0]
    p.play({"moment": "focus-timer"})
    now[0] = 13
    stage = p.play({"pause": True})
    assert stage["paused"] and b.kept["sim/clock"]["rate"] == 0
    now[0] = 25
    assert p.advance() == stage
    p.play({"pause": False})
    assert b.kept["sim/clock"]["rate"] == 180
    now[0] += 8
    p.advance()
    assert b.kept["room/activity"]["sitting_s"] == 1449
    assert b.kept["room/activity"]["baseline"]
    assert b.kept["sim/clock"]["rate"] == 1
    assert p.play({"stop": True})["moment"] is None


def test_visitor_speech_presence_and_pose(room):
    b, p = room
    events = []
    b.on_emit.append(lambda k, v: events.append((k, v)))
    p.scene({"scene": "open-office"})
    p.play({"moment": "do-not-disturb"})
    assert b.kept["room/activity"]["for_s"] == 840
    assert p.advance(10)["people"][1]["move"]["takes"] == 3
    p.advance(13.2)
    assert b.kept["world/state"]["people_in_view"] == 2
    assert b.kept["room/state"]["another_voice"]
    assert not [v for k, v in events if k == "attention/addressed"][-1]["addressed"]
    p.advance(14)
    words = [v for k, v in events if k == "voice/heard"]
    assert words[0]["finished"] is False
    assert words[-1]["finished"] and words[-1]["text"] == "Hey, got a minute?"
    p.advance(20)
    assert [v for k, v in events if k == "attention/addressed"][-1]["addressed"]
    p.advance(28)
    assert b.kept["room/activity"]["for_s"] == 868
    p.play({"moment": "desk-greeter"})
    assert not b.kept["room/presence"]["someone"]
    p.advance(8)
    (guest,) = b.kept["humans/faces/tracked"]["faces"]
    assert guest["looking"]
    p.advance(30)
    (owner,) = b.kept["humans/faces/tracked"]["faces"]
    assert guest["id"] != owner["id"]


def test_manual_inputs_and_push(room):
    b, p = room
    p.manual_action("push")
    assert b.body.held and b.kept["body/hand"]["pushed"]
    p.advance(1)
    assert not b.body.held
    b.emit("ears/level", {"level_db": -10}, keep=True)
    p.published("ears/level", {"level_db": -10})
    p.advance(66)
    assert b.kept["ears/level"] == {"level_db": -10}
    p.play({"moment": "focus-timer"})
    assert b.kept["ears/level"]["floor_db"] == -60


@pytest.mark.parametrize("speed", [float("nan"), float("inf"), 0, 101, False, "1"])
def test_bad_speed_is_atomic(room, speed):
    b, p = room
    old = b.kept["sim/stage"]
    with pytest.raises(ValueError):
        p.play({"moment": "focus-timer", "speed": speed})
    assert b.kept["sim/stage"] == old


def test_custom_data_only_and_bounds(room):
    b, p = room
    original = deepcopy(p.file)
    for change in [
        {"props": [{"kind": "box"}] * 201},
        {"people": [{}] * 13},
        {"rest": [{"at": 1, "do": "execute"}]},
        {"props": [{"kind": "http://example.org"}]},
        {"rest": [{"at": -1, "do": "sit", "who": "you"}]},
    ]:
        with pytest.raises(ValueError):
            p.scene(dict(original, place=dict(original["place"], **change)))
    assert b.kept["sim/scene"] == original
    p.scene(dict(original, name="personal"))
    with pytest.raises(ValueError):
        p.play({"moment": "focus-timer", "example": True})
    assert p.play({"moment": "focus-timer"})["playing"]


def test_fast_has_no_room_thread():
    with closing(testing.lamp_bridge(fast=True)) as b:
        testing.seed_catalog(b)
        assert sim_senses.room(b) is None
        assert "sim/clock" not in b.kept


def test_live_cli_and_timer(monkeypatch, capsys, tmp_path):
    monkeypatch.setenv("ROBOT", "not-a-simulator.invalid")
    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path))
    with closing(testing.lamp_bridge(fast=False)) as b:
        testing.FakeBody(b)
        testing.FakeRing(b)
        testing.seed_catalog(b)
        sim_senses.room(b)
        address = f"127.0.0.1:{b.port}"
        with sim_background.foreground(address), pai.connect(address) as mirror:
            assert cli.main(["sim", "scene", "--json"]) == 0
            assert json.loads(capsys.readouterr().out) == mirror.call("sim/scene", {})
            assert cli.main(["sim", "scene", "home-office-night"]) == 0
            assert mirror.latest("sim/scene")["name"] == "home-office-night"
            assert cli.main(["sim", "play", "build-light", "--speed", "100", "--check", "--example"]) == 0
            assert "goal met:" in capsys.readouterr().out
            assert cli.main(["sim", "play", "build-light", "--speed", "100", "--check"]) != 0
            assert "goal missed:" in capsys.readouterr().out
            assert cli.main(["sim", "play", "build-light", "--speed", "nan"]) == 2
            assert cli.main(["sim", "scene", "open-office", "--robot", address]) == 2
            assert cli.main(["sim", "play", "unknown"]) != 0
            assert "Try:" in capsys.readouterr().err
            f = tmp_path / "personal.json"
            f.write_text(json.dumps(dict(sim_files.catalog()["home-office-morning"], name="personal")))
            assert cli.main(["sim", "scene", str(f)]) == 0
            assert mirror.latest("sim/scene")["name"] == "personal"
            mirror.call("sim/play", {"moment": "focus-timer", "speed": 10})
            mirror.call("sim/play", {"pause": True})
            start = pai.now()
            assert start < 10000
            done = threading.Event()
            thread = threading.Thread(target=lambda: (pai.sleep(1500), done.set()), daemon=True)
            thread.start()
            time.sleep(0.25)
            assert pai.now() == start and not done.is_set()
            mirror.call("sim/play", {"pause": False})
            assert done.wait(5) and pai.now() >= start + 1500
            assert cli.main(["sim", "play", "stop"]) == 0
            assert cli.main(["sim", "people", "0"]) == 0
            assert mirror.latest("humans/faces/tracked")["faces"] == []


def test_meeting_branch_and_world_events(room):
    bridge, player = room
    events = []
    bridge.on_emit.append(lambda k, v: events.append((k, v)))
    player.scene({"scene": "meeting-room"})
    player.play({"moment": "meeting-sidekick"})
    player.advance(12)
    assert bridge.kept["world/state"]["people_in_view"] == 3
    player.advance(32)
    assert bridge.kept["world/state"]["people_in_view"] == 4
    assert player.doors["door"] == "open"
    player.advance(41)
    assert bridge.kept["work/calendar"]["event"] == "ended"
    assert any(k == "voice/heard" and v["text"] == "Oh, sorry!" for k, v in events)
    player.play({"moment": "meeting-sidekick", "example": True})
    player.advance(41)
    assert player.doors["door"] == "closed"
    assert bridge.kept["air/state"]["feel"] == "stuffy"
    player.scene({"scene": "open-office"})
    player.play({"moment": "desk-greeter"})
    player.advance(36)
    assert "work/mail" not in bridge.kept and any(k == "work/mail" for k, v in events)


def test_scene_events_cannot_award_a_goal(room):
    _b, p = room
    moment = {
        "name": "visit",
        "title": "Visitor",
        "lasts": 2,
        "steps": [{"at": 1, "do": "event", "topic": "voice/said", "message": {"text": "hello"}}],
        "goals": [{"say": "Greet", "topic": "voice/said"}],
    }
    p.scene({"scene": 1, "in": "open-office", "moments": [moment]})
    p.play({"moment": "visit"})
    assert p.advance(2)["goals"][0]["status"] == "missed"


def test_wall_time_without_a_bridge(monkeypatch):
    monkeypatch.setattr(pai, "_default", None)
    start = time.time()
    pai.sleep(0.01)
    assert start + 0.009 <= pai.now() <= time.time()
    with pytest.raises(ValueError):
        pai.sleep(-1)


@pytest.mark.parametrize("change_people", [False, True])
def test_manual_events_do_not_replay_to_late_listeners(change_people):
    with closing(testing.lamp_bridge(fast=False)) as bridge:
        testing.seed_catalog(bridge)
        sim_senses.room(bridge)
        address = f"127.0.0.1:{bridge.port}"
        before = {"event": "before"}
        with pai.connect(address) as publisher:
            for topic in ("work/mail", "voice/heard", "work/build"):
                publisher.publish(topic, before)
            publisher.call("sim/scene", {})
            if change_people:
                publisher.call("sim/sense", {"sense": "people", "value": "0"})
            with pai.connect(address) as late:
                assert late.latest("work/build") == before
                for topic in ("work/mail", "voice/heard"):
                    with late.listen(topic, seconds=0.25) as events:
                        assert list(events) == [], topic
                    assert topic not in bridge.kept


OFFICE = {"desk-greeter", "do-not-disturb", "agent-check-in", "ask-the-handbook", "review-nudge"}


def test_custom_extension_hides_examples_until_bundled_room_reselected(room):
    bridge, _ = room
    visit = {"name": "visit", "title": "Visit", "lasts": 2, "steps": [], "example": "desk-greeter"}
    with pai.connect(f"127.0.0.1:{bridge.port}") as lamp:
        lamp.call("sim/scene", {"scene": 1, "in": "open-office", "moments": [visit]})
        for listing in (lamp.latest("sim/scene"), lamp.call("sim/play", {})):
            assert {m["name"] for m in listing["moments"]} == {"visit", *OFFICE}
            assert all("example" not in m for m in listing["moments"])
        with pytest.raises(pai.ServiceError, match="Only bundled"):
            lamp.call("sim/play", {"moment": "desk-greeter", "example": True})
        assert lamp.call("sim/play", {"moment": "visit"})["playing"]
        lamp.call("sim/scene", {"scene": "open-office"})
        for listing in (lamp.latest("sim/scene"), lamp.call("sim/play", {})):
            assert {m["example"] for m in listing["moments"]} == OFFICE
        assert lamp.call("sim/play", {"moment": "desk-greeter", "example": True})["playing"]


def test_late_rubber_duck_laugh_does_not_disturb_next_moment(room, monkeypatch):
    bridge, player = room
    # Body completions run on wall time. Deliver the last one inside the next moment's quiet window.
    pending = threading.Event()
    finish = bridge.body._finish

    def defer_laugh(name, duration):
        if name == "laugh":
            pending.set()
        else:
            finish(name, duration)

    monkeypatch.setattr(bridge.body, "_finish", defer_laugh)
    player.scene({"scene": "home-office-night"})
    player.play({"moment": "rubber-duck", "speed": 4, "example": True})
    assert not player.advance(10.5)["playing"]
    assert pending.wait(2)
    player.scene({"scene": "open-office"})
    player.play({"moment": "do-not-disturb", "speed": 4, "example": True})
    player.advance(1)
    finish("laugh", 0)
    assert all(g["status"] == "met" for g in player.advance(7.5)["goals"])

    player.play({"moment": "do-not-disturb", "speed": 4})
    bridge.emit("body/gesture", {"name": "nod", "state": "began"})
    assert player.advance(3)["goals"][0]["status"] == "missed"


def test_captions_address_you_in_the_second_person(room):
    b, p = room
    steps = [
        {"at": 0, "do": "walk", "who": "you", "to": "chair", "takes": 1},
        {"at": 1, "do": "sit", "who": "you"},
        {"at": 2, "do": "type", "who": "you"},
        {"at": 3, "do": "stretch", "who": "you"},
        {"at": 4, "do": "lean", "who": "you"},
        {"at": 5, "do": "say", "who": "you", "text": "My code says: hi.", "takes": 1},
        {"at": 7, "do": "sound", "kind": "sigh", "caption": "You sigh."},
    ]
    moment = {"name": "grammar", "title": "Grammar", "lasts": 8, "steps": steps}
    p.scene({"scene": 1, "in": "home-office-morning", "moments": [moment]})
    p.play({"moment": "grammar"})
    assert p.advance(8)["lines"] == [
        "You walk to the chair",
        "You sit down",
        "You type",
        "You stretch",
        "You lean in",
        "You say: My code says: hi.",
        "You sigh.",
    ]
    p.scene({"scene": "open-office"})
    p.play({"moment": "do-not-disturb"})
    others = [line for line in p.advance(28)["lines"] if not line.startswith(("You ", "Clock", "work/"))]
    assert others and all(" says: " in line or line.split(" ")[1].endswith("s") for line in others if " " in line)


def test_team_desk_and_meeting_moments_judge_what_was_said(room):
    """Spoken goals pass on the words they mention, not on any speech at all."""
    b, p = room
    p.scene({"scene": "open-office"})
    p.play({"moment": "ask-the-handbook", "speed": 1})
    assert b.kept["work/docs"]["source"] == "Team handbook"
    p.advance(7)
    testing._say(b, {"text": "Twenty working days a year."}, wait=False)
    p.advance(16)
    testing._say(b, {"text": "Sure, any time."}, wait=False)
    state = p.advance(36)
    assert [g["status"] for g in state["goals"]] == ["met", "missed", "missed"]
    p.scene({"scene": "meeting-room"})
    p.play({"moment": "fresh-air-break", "speed": 1})
    state = p.advance(13.6)
    assert b.kept["air/state"]["feel"] == "stuffy" and state["goals"][0]["status"] == "met"
    p.advance(33)
    assert b.kept["air/state"]["feel"] == "fresh"


def test_goal_words_must_be_strings(room):
    _, p = room
    moment = {"name": "x", "title": "X", "lasts": 2, "steps": [], "goals": [{"say": "S", "topic": "voice/said", "words": [3]}]}
    with pytest.raises(ValueError):
        p.scene({"scene": 1, "in": "meeting-room", "moments": [moment]})


@pytest.mark.parametrize(
    "place,moment,times",
    [
        ("open-office", "review-nudge", (4, 16)),
        ("open-office", "ask-the-handbook", (0, 3, 15, 30)),
        ("kitchen-counter", "calorie-coach", (3, 19)),
    ],
)
def test_desk_moments_frame_both_the_robot_and_the_person(room, place, moment, times):
    _, player = room
    player.scene({"scene": place})
    player.play({"moment": moment, "speed": 1})
    for at in times:
        assert player.advance(at)["shot"] == "two"
    player.play({"stop": True})
    assert player.advance(0)["shot"] == "hero"


def test_kitchen_camera_caption_changes_what_the_robot_should_say(room):
    b, p = room
    p.scene({"scene": "kitchen-counter"})
    p.play({"moment": "onion-check", "speed": 1})
    assert "white" in b.kept["camera/caption"]["text"]
    p.advance(6)
    testing._say(b, {"text": "Yes, it's done."}, wait=False)
    p.advance(16)
    assert "golden" in b.kept["camera/caption"]["text"]
    state = p.advance(30)
    assert state["goals"][0]["status"] == "missed"
    p.play({"stop": True})
    assert "camera/caption" not in b.kept


ROOMS_A = {
    "open-office": ("agent-check-in", "ask-the-handbook", "review-nudge"),
    "meeting-room": ("fresh-air-break", "pitch-practice", "keep-on-time"),
    "kitchen-counter": ("recipe-steps", "onion-check", "calorie-coach"),
    "bedside-table": ("candle-story", "sunrise-wake", "night-light"),
    "living-room": ("movie-night", "doorbell", "find-the-remote"),
}


@pytest.mark.parametrize("place,moment", [(p, m) for p, ms in ROOMS_A.items() for m in ms])
def test_examples_pass_in_live_ticks(room, place, moment):
    """The live simulator reads the room every tenth of a second, so air and timers change between steps."""
    _, p = room
    p.scene({"scene": place})
    lasts = p.play({"moment": moment, "example": True})["duration_s"]
    t = 0.0
    while t < lasts:
        t = round(t + 0.1, 1)
        state = p.advance(t)
    assert [g["status"] for g in state["goals"]] == ["met"] * len(state["goals"]), state["goals"]


def test_rooms_a_starters_compile_and_wait_for_words_before_reading_the_world():
    """A starter runs before Play, when a moment's world topics are not set yet: read them after hearing."""
    for place, names in ROOMS_A.items():
        for m in sim_files.catalog()[place]["moments"]:
            if m["name"] not in names:
                continue
            source = "\n".join(m["starter"])
            compile(source, m["name"], "exec")
            before = source.split("pai.listen(", 1)[0]
            assert "pai.latest(" not in before, m["name"]
            assert max(map(len, m["starter"])) <= 66, m["name"]
def test_front_desk_goals_check_words_language_and_one_message(room):
    b, p = room
    heard = []
    b.on_emit.append(lambda topic, data: topic == "voice/heard" and data.get("finished") and heard.append(data))
    p.scene({"scene": "hotel-front-desk"})
    p.play({"moment": "late-check-in"})
    p.advance(11)
    assert heard[-1]["locale"] == "ja-JP" and "タナカ" in heard[-1]["text"]
    testing._say(b, {"text": "Welcome! Room 1204."}, wait=False)
    p.advance(36)
    goals = {g["say"]: g["status"] for g in p.stage()["goals"]}
    assert goals["Room number"] == "met"
    assert goals["Answer in Japanese"] == "missed"
    assert goals["Wi-Fi password"] == "missed"

    p.scene({"scene": "office-reception"})
    p.play({"moment": "delivery"})
    p.advance(12)
    b.emit("messages/send", {"to": "Marco Rossi", "text": "Parcel"})
    b.emit("messages/send", {"to": "Priya Shah", "text": "Parcel"})
    p.advance(34)
    goals = {g["say"]: g["status"] for g in p.stage()["goals"]}
    assert goals["Message Marco"] == "met" and goals["One message"] == "missed"


def test_words_must_be_strings_and_topics_valid_names(room):
    _b, p = room
    for goal in ({"say": "G", "topic": "voice/said", "words": [3]}, {"say": "G", "topic": "hotel/wake-up"}):
        moment = {"name": "w", "title": "W", "lasts": 2, "steps": [], "goals": [goal]}
        with pytest.raises(ValueError):
            p.scene({"scene": 1, "in": "office-reception", "moments": [moment]})


def test_a_place_sets_its_own_time_of_day(room):
    b, p = room
    p.scene({"scene": "hotel-front-desk"})
    p.play({"moment": "late-check-in"})
    assert b.kept["sim/clock"]["time"] == "23:35"
    p.scene({"scene": "home-office-morning"})
    assert b.kept["sim/clock"]["time"].startswith("09:")
    with pytest.raises(ValueError):
        p.scene({"scene": 1, "like": "office-reception", "name": "late", "title": "Late", "place": {"time": "25:00"}})


def test_a_moment_starts_at_its_own_time_of_day(room):
    b, p = room
    steps = [{"at": 1, "do": "clock", "rate": 1, "advance": 600}]
    early = {"name": "early", "title": "Early", "lasts": 3, "time": "05:40", "steps": steps, "goals": []}
    p.scene({"scene": 1, "like": "hotel-front-desk", "name": "night", "title": "Night", "place": {"time": "23:35"},
             "moments": [early, {"name": "late", "title": "Late", "lasts": 3, "steps": [], "goals": []}]})
    p.play({"moment": "early"})
    assert b.kept["sim/clock"]["time"] == "05:40"
    p.advance(p.last + 2)
    assert b.kept["sim/clock"]["time"] == "05:50"
    p.play({"moment": "early"})
    assert b.kept["sim/clock"]["time"] == "05:40"
    p.play({"moment": "late"})
    assert b.kept["sim/clock"]["time"] == "23:35"
    with pytest.raises(ValueError):
        p.scene({"scene": 1, "in": "office-reception", "moments": [dict(early, time="5:40")]})


def _play(p, b, scene, moment, actions):
    """Play `moment` and do each (seconds, what) in order: a str is said, (topic, message) is sent as a program
    would. Returns each goal's status by its name."""
    p.scene({"scene": scene})
    lasts = next(m["lasts"] for m in p.play({})["moments"] if m["name"] == moment)
    p.play({"moment": moment})
    for at, what in actions:
        p.advance(at)
        if isinstance(what, str):
            testing._say(b, {"text": what}, wait=False)
        else:
            b.emit(*what)
    p.advance(lasts)
    return {g["say"]: g["status"] for g in p.stage()["goals"]}


def test_rooms_b_goals_refuse_wrong_answers(room):
    """Each wrong answer the reviewers found on #11369 must miss its goal."""
    b, p = room
    nod = ("body/gesture", {"state": "began", "name": "nod"})
    goals = _play(p, b, "music-corner", "wrong-chord", [(12, "Bar 3 should be E minor."), (12.5, ("music/play", {"bar": 3, "chord": "Em"}))])
    assert goals["Name the chord"] == goals["Play the bar"] == "missed"
    goals = _play(p, b, "music-corner", "keep-time", [(7, nod), (7.1, nod), (7.2, nod), (20, "You are rushing.")])
    assert goals["Nod on the bars"] == "missed" and goals["Say you're rushing"] == "met"
    for nods in ((8.67, 9, 12), (8.67, 8.8, 11.33)):
        goals = _play(p, b, "music-corner", "keep-time", [(t, nod) for t in nods] + [(20, "You're rushing.")])
        assert goals["Nod on the bars"] == "missed", nods
    goals = _play(p, b, "music-corner", "keep-time", [(t, nod) for t in (7, 9, 12, 15)] + [(20, "You're rushing.")])
    assert goals["Nod on the bars"] == "met"
    for sends in ([{"to": "Mia"}, {"to": "Leo"}], [{"to": "Mia", "photo": "old.jpg"}, {"to": "Leo", "photo": "old.jpg"}]):
        goals = _play(p, b, "photo-booth", "share-photo", [(7, ("messages/send", sends[0])), (7.2, ("messages/send", sends[1])), (8, "Sent!")])
        assert goals["Send to Mia"] == goals["Send to Leo"] == "missed"
    goals = _play(p, b, "cat-desk", "cat-photo", [(11, ("messages/send", {"to": "Jo", "text": "No photo here"})), (16, ("photo/take", {}))])
    assert goals["Send it to Jo"] == "missed"
    goals = _play(p, b, "cat-desk", "cat-photo", [(11, ("messages/send", {"to": "Jo", "photo": "biscuit.jpg"})), (12, ("photo/take", {}))])
    assert goals["Send it to Jo"] == "missed"
    goals = _play(p, b, "cat-desk", "cat-photo", [(11, ("photo/take", {})), (12, ("messages/send", {"to": "Jo", "photo": "biscuit.jpg"}))])
    assert goals["Send it to Jo"] == "met"
    goals = _play(p, b, "shop-counter", "phone-drop-off", [
        (12, "A screen costs 179 dollars, ready tomorrow."), (12.5, ("shop/ticket", {"item": "tablet", "repair": "screen", "price": 179}))])
    assert goals["Quote the price"] == goals["How long"] == goals["Open a ticket"] == "missed"
    ticket = (12.5, ("shop/ticket", {"item": "phone", "repair": "screen", "price": 79}))
    for wrong in ("A screen costs $0.79, ready in half an hour.", "A screen costs $79,000, ready in 60 minutes.",
                  "A screen costs $179.79. It will be ready in an hour.", "A screen costs $79.99, ready in about an hour."):
        goals = _play(p, b, "shop-counter", "phone-drop-off", [(12, wrong), ticket])
        assert goals["Quote the price"] == "missed", wrong
    goals = _play(p, b, "shop-counter", "phone-drop-off", [(12, "A new screen is $79, ready in half an hour."), ticket])
    assert goals["Quote the price"] == "met" and goals["How long"] == "missed"
    for right in ("A new screen is $79.00, ready in about an hour.", "Ready in about an hour. It's $79.", "A screen costs $79 and takes an hour."):
        goals = _play(p, b, "shop-counter", "phone-drop-off", [(12, right), ticket])
        assert set(goals.values()) == {"met"}, right
    goals = _play(p, b, "shop-counter", "precio-y-reparacion", [(12, "La cámara cuesta 1299 dólares. Sí, la reparamos.")])
    assert goals["The price"] == "missed" and goals["In Spanish"] == "met"
    goals = _play(p, b, "museum-exhibit", "closing-time", [(6, "It was painted in 1889."), (7, ("light/drawn", {"level": 1, "colour": "warm", "on": True}))])
    assert goals["Announce it"] == "missed"
    goals = _play(p, b, "museum-exhibit", "painting-story", [(16, "Clara Vos, 1889. Look at the blue sail.")])
    assert goals["The detail"] == "missed" and goals["Who painted it"] == goals["When"] == "met"


def test_words_match_whole_numbers_but_any_part_of_japanese():
    from pai.sim_goals import said
    assert said("79", "It's $79.") and not said("79", "It's 179.")
    assert said("79", "It's $79.00.") and not any(said("79", t) for t in ("$0.79", "$179.79", "$79.99", "$79,000"))
    assert not said("18", "Painted in 1889.") and said("1889", "Painted in 1889.")
    assert said("です", "お部屋は1204号室です。") and said("1204", "お部屋は1204号室です。")
    assert said("red sail", "Look for the Red Sail!") and not said("rush", "rushing")


def test_list_topics_are_checked_member_by_member(room):
    _b, p = room
    for goal in ({"say": "G", "topic": ["hotel/wake-up"]}, {"say": "G", "topic": "messages/send", "after": "photo/take-1"}):
        moment = {"name": "w", "title": "W", "lasts": 2, "steps": [], "goals": [goal]}
        with pytest.raises(ValueError):
            p.scene({"scene": 1, "in": "office-reception", "moments": [moment]})


def test_a_place_can_rest_the_ring_off(room):
    """The bedside at night rests its ring off, so a night light turning on means something."""
    b, p = room
    p.scene({"scene": "bedside-table"})
    assert b.kept["light/state"]["on"] is False and b.kept["light/drawn"]["on"] is False
    p.scene({"scene": "meeting-room"})
    assert b.kept["light/state"]["on"] is True
