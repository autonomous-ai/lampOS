"""lm sim --3d answers as lm sim does, so a program runs on either unchanged: each check here
runs the same lines against both, started as a person starts them."""

import json
import signal
import subprocess
import sys
import time
from urllib.request import urlopen

import pytest

import lamp
from lamp import cli


def started(*flags):
    process = subprocess.Popen(
        [sys.executable, "-m", "lamp", "sim", "--json", *flags],
        stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True,
    )
    return process, json.loads(process.stdout.readline())


def ended(process):
    process.send_signal(signal.SIGINT)
    try:
        assert process.wait(timeout=10) == 0
    finally:
        process.kill()
        process.stdout.close()


@pytest.fixture(scope="module")
def sims():
    """lm sim and lm sim --3d, each on a free port, in a lamp's time."""
    plain, said_plain = started()
    solid, said_solid = started("--3d", "--no-open")
    try:
        yield {"lm sim": said_plain, "lm sim --3d": said_solid}
    finally:
        ended(plain)
        ended(solid)


@pytest.fixture(params=["lm sim", "lm sim --3d"])
def conn(request, sims):
    with lamp.connect(sims[request.param]["lamp"]) as connection:
        yield connection


def test_it_says_where_it_is_and_where_its_view_is(sims):
    assert set(sims["lm sim"]) == {"lamp"}
    said = sims["lm sim --3d"]
    assert said["lamp"].startswith("127.0.0.1:") and said["view"] == f"http://{said['lamp']}/"


def test_every_topic_and_service_of_lm_sim_is_there_with_its_type_and_kind(sims):
    with lamp.connect(sims["lm sim"]["lamp"]) as plain, lamp.connect(sims["lm sim --3d"]["lamp"]) as solid:
        there = {each["topic"]: each for each in solid.topics()}
        for topic in plain.topics():
            assert there[topic["topic"]] == topic
        assert set(plain.services()) <= set(solid.services())
        assert solid.server_info["metadata"] == {"library": "lampos-kit", "library_version": lamp.__version__}


def test_joint_states_come_whole_12_5_a_second(conn):
    with conn.listen("body/joint_states", timeout=2) as states:
        next(states)  # the kept one
        began = time.monotonic()
        some = [next(states) for _ in range(25)]
        rate = 25 / (time.monotonic() - began)
    assert 11 <= rate <= 14
    for state in some:
        assert state["name"] == ["base_yaw", "shoulder", "elbow", "head_roll", "head_pitch"]
        assert all(len(state[key]) == 5 for key in ("position", "velocity", "effort", "commanded"))
        assert all(0 <= effort <= 1 for effort in state["effort"])


def test_a_gesture_takes_its_clips_time_and_moves_the_joints(conn):
    limits = conn.latest("body/limits", timeout=2)
    assert [joint["name"] for joint in limits["joints"]] == ["base_yaw", "shoulder", "elbow", "head_roll", "head_pitch"]
    rest = conn.latest("body/joint_states", timeout=2)["position"]
    seen = []
    watch = conn.subscribe("body/joint_states", lambda state: seen.append(state["position"]))
    began = time.monotonic()
    assert conn.gesture("nod", timeout=10) == {"name": "nod", "state": "over"}
    assert 2.8 <= time.monotonic() - began <= 4.5  # the nod's clip: 3.1 s
    watch.close()
    assert max(abs(position[4] - rest[4]) for position in seen) > 0.02  # the head's pitch went


def test_a_move_is_over_after_its_frames_and_an_unknown_gesture_is_refused(conn, request):
    began = time.monotonic()
    reply = conn.move([[0] * 5, [0, 0, 15, 0, 0], [0] * 5], step_ms=1000, name="team-turn", timeout=20)
    assert reply == {"name": "team-turn", "state": "over"}
    assert 1.9 <= time.monotonic() - began <= 3.0
    if "--3d" in request.node.name:  # its body names its gestures, so the library refuses first
        with pytest.raises(ValueError, match="wave"):
            conn.gesture("wave")
        with conn.listen("body/gesture", timeout=3) as events:
            assert conn.call("body/mood", {"gesture": "wave"}) == {"sent": True}
            assert next(events) == {"name": "wave", "state": "dropped", "why": "dropped: not a gesture this body has",
                                    "reason": "not a gesture this body has"}


def test_voice_say_takes_a_lamps_time(conn):
    began = time.monotonic()
    assert conn.call("voice/say", {"text": "Hello from my terminal", "exact": True}) == {"outcome": "spoken"}
    assert 2.0 <= time.monotonic() - began <= 3.5  # 1 s and 0.06 s a character


def test_think_fast_answers_and_refuses_as_the_think_socket(conn):
    assert conn.call("think/fast", {}) == {"error": "invalid_request"}  # lm doctor's probe
    assert conn.call("think/fast", {"prompt": "hi", "more": 1}) == {"error": "invalid_request"}
    assert conn.think_fast("Give me one short desk-break tip.").strip()
    assert conn.think_fast("hi", persona=False).strip()


def test_think_slow_says_its_steps_then_its_answer(conn):
    states, steps = [], []
    answer = conn.think_slow("Suggest one thing.", on_step=steps.append,
                             on_state=lambda state, seconds: states.append(state), timeout=30)
    assert answer == "Sunny tomorrow, 24 C." and len(answer.store) == 32
    assert [step["about"] for step in steps] == ["Reading the request", "Looking it up", "Writing the answer"]
    assert states[:3] == ["queued", "starting", "working"]
    with pytest.raises(lamp.ServiceError, match="expected {task: string}"):
        conn.call("think/slow", {"task": "x", "more": 1})


def test_the_executives_light_colour_and_the_rings_word(conn):
    assert [tool["name"] for tool in conn.call("actions/tools", {})["tools"]] == ["light_colour"]
    assert conn.call("actions/call", {"name": "volume_up"}) == {"ok": False, "error": "I can't do that."}
    assert conn.call("actions/call", {"name": "light_colour", "args": {"colour": "mauve"}}) == {
        "ok": False, "error": "That is not a colour my light can show."}
    assert conn.call("actions/call", {"name": "light_colour", "args": {"colour": "green"}}) == {
        "ok": True, "result": {"result": "My light is green now."}}
    assert conn.call("actions/call", {"name": "light_colour", "args": {"colour": "green"}}) == {
        "ok": True, "result": {"result": "My light is already green."}}
    assert conn.latest("light/state", timeout=2)["colour"] == "green"
    with conn.light("red", 3, seconds=5) as glow:
        assert glow.shown is True
        time.sleep(1.5)
        assert conn.latest("light/drawn", timeout=2) == {"on": True, "colour": "red", "level": 3}
    time.sleep(1.5)
    assert conn.latest("light/drawn", timeout=2)["colour"] == "green"


def test_a_light_under_another_is_told_who_is_over_it(conn):
    with conn.listen("light/outranked", timeout=3) as words:
        over = conn.light("blue", 3, seconds=5, priority="conversation", source="skill:over")
        assert over.shown is True
        under = conn.light("red", 3, seconds=5, priority="skill", source="skill:under", wait=False)
        said = next(words)
        assert said["by"].startswith("skill:over") and said["source"].startswith("skill:under")
        under.release()
        over.release()


def test_kept_values_and_presence_are_there_for_a_late_listener(conn):
    presence = conn.latest("room/presence", timeout=2)
    assert isinstance(presence["someone"], bool) and "nobody_s" in presence
    assert conn.latest("expression/sleep_claim", timeout=2) == {"skill": "night-sleep", "on": True}
    assert conn.latest("tasks/status", timeout=2)["tasks"] == []
    assert conn.latest("expression/state", timeout=2)["stamp"]["at_us"] > 0
    conn.publish("demo/team", {"ready": True}, latest=True)
    conn.flush()
    assert conn.latest("demo/team", timeout=2) == {"ready": True}


def test_the_3d_view_is_a_page_and_a_picture(sims):
    view = sims["lm sim --3d"]["view"]
    with urlopen(view, timeout=5) as page:
        assert page.headers["Content-Type"].startswith("text/html") and b"view.jpg" in page.read()
    with urlopen(view + "view.jpg?az=100&el=-20&d=1", timeout=10) as picture:
        assert picture.headers["Content-Type"] == "image/jpeg"
        assert picture.read(3) == b"\xff\xd8\xff"


def test_without_its_extra_lm_sim_3d_says_how_to_get_it(monkeypatch, capsys):
    monkeypatch.setitem(sys.modules, "lamp.sim3d", None)  # as a plain install: no MuJoCo to import
    assert cli.main(["sim", "--3d", "--no-open"]) == 1
    assert "pip install 'lampos-kit[sim3d]'" in capsys.readouterr().err
