"""pai sim writes what the robot does, and refuses a body/mood or body/gaze the body would drop."""

from __future__ import annotations

import base64
import contextlib
import getpass
import io
import time

import pytest

import pai
from pai import cli, sim_senses, sim_services, sim_shows, testing


@pytest.fixture
def sim():
    bridge = testing.lamp_bridge(port=0, fast=True)
    testing.FakeBody(bridge)
    testing.FakeRing(bridge)
    sim_services.SimServices(bridge)
    try:
        with pai.Lamp(f"ws://127.0.0.1:{bridge.port}") as conn:
            yield bridge, conn
    finally:
        bridge.close()


def lines(out: io.StringIO, count: int) -> list[str]:
    until = time.monotonic() + 5
    while out.getvalue().count("\n") < count and time.monotonic() < until:
        time.sleep(0.01)
    return out.getvalue().splitlines()


def test_what_the_lamp_does_is_written(sim):
    bridge, conn = sim
    out = io.StringIO()
    sim_shows.show(bridge, out)
    conn.call("voice/say", {"text": "Hi\u001b[2J there"})
    lines(out, 1)
    conn.call("body/mood", {"gesture": "nod"})
    lines(out, 2)
    conn.call("body/mood", {"gesture": "moonwalk"})
    lines(out, 3)
    conn.call("actions/call", {"name": "light_colour", "args": {"colour": "red"}})
    lines(out, 4)
    conn.call("actions/call", {"name": "light_off", "args": {}})
    assert lines(out, 5) == [
        "sim: says: Hi [2J there",
        "sim: nods (3.1 s)",
        'sim: does not play "moonwalk": not a gesture this body has',
        "sim: light red, level 1",
        "sim: light off",
    ]


def test_a_move_says_how_far_it_goes(sim):
    bridge, conn = sim
    out = io.StringIO()
    sim_shows.show(bridge, out)
    conn.move([[0, 0, 0, 0, 0], [8, 0, -18, 0, 0], [0, 0, 18, 0, -5], [0, 0, 0, 0, 0]], step_ms=500, name="sway")
    assert lines(out, 1) == ['sim: plays the move "sway" (1.5 s): looks up 8°, turns right 18° and turns left 18°, elbow -5°']


@pytest.mark.parametrize("service, request_", [
    ("body/mood", {}),
    ("body/mood", {"mood": "happy", "level": 3}),
    ("body/mood", {"mood": "listening"}),
    ("body/mood", {"mood": "listening", "level": 256}),
    ("body/mood", {"gesture": "nod", "speed": 2}),
    ("body/mood", {"gesture": "nod", "queue": True}),
    ("body/mood", {"gesture": "nod", "priority": "urgent"}),
    ("body/gaze", {"yaw_deg": 20}),
    ("body/gaze", {"face": {"x": 0.0, "y": 0.0}}),
    ("body/gaze", {"face": {"x": "left", "y": 0, "size": 0.2, "turned": 0}}),
])
def test_what_a_lamp_would_ignore_is_refused(sim, service, request_):
    with pytest.raises(pai.ServiceError, match="a robot would take this and do nothing"):
        sim[1].call(service, request_)


@pytest.mark.parametrize("service, request_", [
    ("body/mood", {"gesture": "nod", "source": "skill:x", "priority": "skill", "replace": False, "lively": True}),
    ("body/mood", {"mood": "reading", "level": 0, "toward": -0.5}),
    ("body/mood", {"quiet": True}),
    ("body/gaze", {"face": {"x": 0, "y": -0.2, "size": 0.2, "turned": 0.0}}),
    ("body/gaze", {"face": None}),
    ("body/gaze", {}),
])
def test_what_a_lamp_reads_is_taken(sim, service, request_):
    assert sim[1].call(service, request_) == {"sent": True}


def test_a_mood_moves_the_joints_and_a_face_only_while_listening(sim_in_time):
    bridge, conn, body = sim_in_time
    out = io.StringIO()
    sim_shows.show(bridge, out)
    face = {"face": {"x": 1.0, "y": 0.0, "size": 0.2, "turned": 0.0}}

    def joints_after(seconds: float) -> list[float]:
        time.sleep(seconds)
        return conn.latest("body/joint_states")["position"]

    standing = joints_after(0.3)
    conn.call("body/gaze", face)
    assert joints_after(0.5)[0] == standing[0]  # resting: a robot doesn't look
    conn.call("body/mood", {"mood": "listening", "level": 3})
    conn.call("body/gaze", face)
    looking = joints_after(0.8)
    assert looking[0] - standing[0] > 0.2 and looking[3] - standing[3] > 0.1
    assert lines(out, 3) == [
        "sim: does not look: it follows a face only while listening or speaking",
        "sim: listens: head up and tilted",
        "sim: looks at the face",
    ]
    conn.call("body/gaze", {"face": None})
    assert abs(joints_after(2.5)[3] - standing[3]) < 0.01  # the mood stale, the head back


@pytest.fixture
def sim_in_time():
    bridge = testing.lamp_bridge(port=0)
    body = testing.FakeBody(bridge)
    sim_services.SimServices(bridge)
    try:
        with pai.Lamp(f"ws://127.0.0.1:{bridge.port}") as conn:
            yield bridge, conn, body
    finally:
        bridge.close()


def test_the_camera_is_a_test_picture(sim):
    bridge, conn = sim
    bridge.add_topic("camera/jpeg", "foxglove.CompressedImage", kind="event")
    sim_senses.camera(bridge)
    frame = next(iter(conn.listen("camera/jpeg", timeout=5)))
    assert frame["format"] == "jpeg" and base64.b64decode(frame["data"])[:3] == b"\xff\xd8\xff"


def test_ears_and_light_are_said_and_a_published_level_stays(sim):
    bridge, conn = sim
    for topic in ("ears/level", "light/state"):
        if not any(channel["topic"] == topic for channel in bridge.channels.values()):
            bridge.add_topic(topic, kind="latest")
    sim_senses.ears_and_light(bridge)
    with conn.listen("ears/level", timeout=5) as levels:
        assert [next(levels) for _ in range(3)][-1] == sim_senses.QUIET
    with conn.listen("light/state", timeout=5) as lights:
        assert next(lights) == next(lights) == bridge.kept["light/state"]
    loud = {"level_db": -20, "floor_db": -60}
    conn.publish("ears/level", loud, latest=True)
    time.sleep(0.5)
    assert conn.latest("ears/level") == loud


def test_lm_mirror_over_ssh_gives_the_tunnel_line(sim, monkeypatch, capsys):
    bridge, _ = sim
    monkeypatch.setenv("SSH_CONNECTION", "192.0.2.7 50000 192.0.2.10 22")
    monkeypatch.setattr(getpass, "getuser", lambda: "you")
    assert cli.main(["mirror", "--no-open", "--robot", f"127.0.0.1:{bridge.port}"]) == 0
    said = capsys.readouterr()
    assert f"ssh -L {bridge.port}:127.0.0.1:{bridge.port} you@192.0.2.10" in said.err
    both = io.StringIO()  # one terminal: the tunnel line comes before the address
    with contextlib.redirect_stdout(both), contextlib.redirect_stderr(both):
        assert cli.main(["mirror", "--no-open", "--robot", f"127.0.0.1:{bridge.port}"]) == 0
    assert both.getvalue().index("ssh -L") < both.getvalue().index(f"\nhttp://127.0.0.1:{bridge.port}/")
    monkeypatch.delenv("SSH_CONNECTION")
    assert cli.main(["mirror", "--no-open", "--robot", f"127.0.0.1:{bridge.port}"]) == 0
    assert "ssh -L" not in capsys.readouterr().err


def test_a_movement_sent_as_a_mood_is_pointed_to_gesture(sim):
    with pytest.raises(pai.ServiceError, match='did you mean "gesture"\\? It is one of nod, '):
        sim[1].call("body/mood", {"mood": "happy"})


@pytest.mark.parametrize("server, to", [
    ("192.0.2.10", "you@192.0.2.10"),
    ("2001:db8::7", "you@2001:db8::7"),
    ("127.0.0.1", "you@<this-host> (<this-host>: the name you ssh to)"),
    ("::1", "you@<this-host> (<this-host>: the name you ssh to)"),
    ("::ffff:127.0.0.1", "you@<this-host> (<this-host>: the name you ssh to)"),
    ("UNKNOWN", "you@<this-host> (<this-host>: the name you ssh to)"),
])
def test_the_tunnel_line_names_the_host_ssh_came_to(monkeypatch, server, to):
    monkeypatch.setenv("SSH_CONNECTION", f"192.0.2.7 50000 {server} 22")
    monkeypatch.setattr(getpass, "getuser", lambda: "you")
    assert cli._tunnel("127.0.0.1", 8765).splitlines()[-1] == f"      ssh -L 8765:127.0.0.1:8765 {to}"
