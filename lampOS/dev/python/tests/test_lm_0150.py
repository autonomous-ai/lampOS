"""0.1.50, from the Mac 3 test drivers (3 Dec, night): lm sim drops a gesture its body hasn't, refuses a
say as the voice does and says the bridge's own words for an unknown id; lm echo takes --seconds; and
lm sim --drop makes its body drop every gesture and move, for a program's error path."""

from __future__ import annotations

import json
import os
import struct
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

import pytest
from websockets.sync.client import connect as ws_connect

import lamp
from lamp import cli
import lamp.testing
from lamp.testing import GESTURE_SECONDS, SAY_ONE_OF, SAY_WORDS, STANDING, FakeBody, lamp_bridge
from conftest import STALL
from joint_trace import JointTrace

SRC = Path(lamp.__file__).resolve().parents[1]


def lm(capsys, *argv: str) -> tuple[int, str, str]:
    code = cli.main(list(argv))
    out, err = capsys.readouterr()
    return code, out, err


def test_the_simulated_body_drops_a_gesture_it_hasnt(bridge, capsys):
    # The Mac 3 run: lm call body/mood '{"gesture":"moonwalk"}' said "played moonwalk". A lamp drops it.
    FakeBody(bridge)
    at = f"127.0.0.1:{bridge.port}"
    code, out, err = lm(capsys, "call", "body/mood", '{"gesture":"moonwalk"}', "--lamp", at)
    assert code == 1 and out == "sent: true\n", (out, err)
    assert "the body dropped moonwalk: not a gesture this body has" in err, err
    assert lm(capsys, "call", "body/mood", '{"gesture":"nod"}', "--lamp", at) == (0, "sent: true\nplayed nod\n", "")


def test_the_simulated_voice_refuses_a_say_as_the_voice_does(bridge, capsys):
    # The Mac 3 run: voice/say {} was "spoken". The voice refuses it (crates/voice say.rs).
    at = f"127.0.0.1:{bridge.port}"
    with lamp.connect(at) as conn:
        for request, why in (
            ({}, SAY_ONE_OF),
            ({"text": "Hi.", "note": "Hello"}, SAY_ONE_OF),
            ({"text": " "}, SAY_WORDS),
            ({"text": "x" * 901}, SAY_WORDS),
            ({"text": "a\x07b"}, SAY_WORDS),
        ):
            assert conn.call("voice/say", request) == {"outcome": "refused", "why": why}, request
        assert conn.call("voice/say", {"text": "Hello.", "exact": True}) == {"outcome": "spoken"}
    assert SAY_ONE_OF == "exactly one of note, text, from, sound, clip, recording and cue"
    code, _, err = lm(capsys, "call", "voice/say", "{}", "--lamp", at)
    assert code == 1 and f"the lamp didn't say it: refused ({SAY_ONE_OF})" in err, err


def test_the_simulated_bridge_says_the_bridges_own_words_for_an_unknown_id():
    # The Mac 3 run: lm sim's words differed from lamp-bridge's (dev/bridge/src/client.rs).
    bridge = lamp_bridge(fast=True)
    try:
        with ws_connect(f"ws://127.0.0.1:{bridge.port}", subprotocols=["foxglove.websocket.v1"]) as ws:
            said: list[dict] = []

            def until(op: str) -> dict:
                deadline = time.monotonic() + 5
                while True:
                    for each in said:
                        if each.get("op") == op:
                            said.remove(each)
                            return each
                    message = ws.recv(timeout=max(0.01, deadline - time.monotonic()))
                    if isinstance(message, str):
                        said.append(json.loads(message))

            channel = until("advertise")["channels"][0]["id"]
            ws.send(json.dumps({"op": "subscribe", "subscriptions": [{"id": 1, "channelId": 999999}]}))
            assert until("status") == {"op": "status", "level": 2, "message": "there is no channel 999999"}
            ws.send(json.dumps({"op": "subscribe", "subscriptions": [{"id": 2, "channelId": channel}]}))
            ws.send(json.dumps({"op": "subscribe", "subscriptions": [{"id": 2, "channelId": channel}]}))
            assert until("status") == {"op": "status", "level": 2, "message": "subscription 2 is in use already"}
            ws.send(struct.pack("<BIII", 2, 999999, 7, 4) + b"json" + b"{}")
            assert until("serviceCallFailure") == {
                "op": "serviceCallFailure", "serviceId": 999999, "callId": 7, "message": "there is no such service",
            }
            time.sleep(0.2)  # and no status with it, as the bridge says none
            while True:
                try:
                    message = ws.recv(timeout=0.05)
                except TimeoutError:
                    break
                if isinstance(message, str):
                    said.append(json.loads(message))
            assert not [each for each in said if each.get("op") == "status"], said
    finally:
        bridge.close()


def test_lm_echo_ends_after_seconds(bridge, capsys):
    # The Mac 3 run: lm hz and lm logs took --seconds; lm echo didn't.
    at = f"127.0.0.1:{bridge.port}"
    started = time.monotonic()
    code, out, _ = lm(capsys, "echo", "room/presence", "--seconds", "0.6", "--json", "--lamp", at)
    took = time.monotonic() - started
    assert code == 0 and 0.5 <= took < 4 + STALL, took
    assert [json.loads(line) for line in out.splitlines()] == [bridge.kept["room/presence"]]  # its kept value, once
    started = time.monotonic()
    assert lm(capsys, "echo", "voice/heard", "--seconds", "0.3", "--lamp", at) == (0, "", "")  # nothing said: a clean end
    assert time.monotonic() - started < 4 + STALL


def test_lm_sim_drop_makes_its_body_drop_every_gesture_and_move():
    # The Mac 3 run: no way to try a program's except lamp.ServiceError before a lamp.
    sim = subprocess.Popen(
        [sys.executable, "-m", "lamp", "sim", "--fast", "--drop"],
        env={**os.environ, "PYTHONPATH": str(SRC), "PYTHONUNBUFFERED": "1"},
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
    )
    try:
        at = sim.stdout.readline().strip().split("=", 1)[1]
        assert "its body drops every gesture and move" in sim.stderr.readline()
        with lamp.connect(at) as conn:
            with pytest.raises(lamp.ServiceError, match="the body dropped wave: a hand holds it"):
                conn.move([[0] * 5, [0, 0, 10, 0, 0], [0] * 5], step_ms=1000, name="wave")
            with pytest.raises(lamp.ServiceError, match="the body dropped nod: a hand holds it"):
                conn.gesture("nod")
    finally:
        sim.terminate()
        sim.wait(10)


# The simulated lamp in 3D: Mirror in the wheel, served by lm sim; the body's joints moving as it plays.


def test_lm_sim_serves_the_kits_own_mirror_by_default():
    # The product owner (3 Dec): "how do i see the 3d sim lamp?". The wheel carries Mirror's pages as
    # lamp/mirror (setup.py), and lm sim serves them: lm mirror shows the lamp in 3D, no clone needed.
    pages = lamp.testing.mirror_pages()
    assert pages is not None and (pages / "index.html").is_file() and (pages / "lamp.glb").is_file()
    package = Path(lamp.__file__).resolve().parent
    if "site-packages" in package.parts:  # installed, as the wheel installs it: the package's own copy
        assert pages == package / "mirror"
    sim = subprocess.Popen(
        [sys.executable, "-m", "lamp", "sim", "--fast"],
        env={**os.environ, "PYTHONPATH": str(SRC), "PYTHONUNBUFFERED": "1"},
        stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True,
    )
    try:
        at = sim.stdout.readline().strip().split("=", 1)[1]
        with urllib.request.urlopen(f"http://{at}/", timeout=5) as page:
            assert page.read() == (pages / "index.html").read_bytes()
        with urllib.request.urlopen(f"http://{at}/lamp.glb", timeout=5) as model:
            assert model.read() == (pages / "lamp.glb").read_bytes()
    finally:
        sim.terminate()
        sim.wait(10)


def test_the_simulated_body_moves_its_joints_as_it_plays(bridge, monkeypatch):
    # Mirror's 3D lamp follows body/joint_states: said 12.5 times a second, as a lamp says them, and
    # moving through a nod and a move as the body plays them.
    trace = JointTrace(bridge, monkeypatch)
    body = FakeBody(bridge, fast=False)
    standing = STANDING["position"]
    states: list[dict] = []
    with lamp.connect(f"127.0.0.1:{bridge.port}") as conn:
        body.known_to(conn)
        conn.subscribe("body/joint_states", trace.receiver(states.append))
        for play, joint, least in (
            (lambda: conn.gesture("nod", wait=False), 2, 0.05),  # the elbow
            (lambda: conn.move([[0] * 5, [0, 0, 20, 0, 0], [0] * 5], step_ms=1000, name="look", wait=False), 0, 0.25),  # the base
        ):
            time.sleep(0.3)
            body.told.clear()
            began = len(states)
            started = time.monotonic()
            play()
            time.sleep(1.2)
            during = states[began:]
            assert len(during) >= 10, (len(during), trace.window(started, time.monotonic()))  # about 12 a second
            assert max(abs(each["position"][joint] - standing[joint]) for each in during) > least, during[-1]
            assert body.told.wait(10)  # played to its end, before the bridge closes
    now = time.monotonic()
    for name in lamp.GESTURES:  # each of the body's own gestures moves a joint
        body._motion = (now - 0.5, 0.0, name, GESTURE_SECONDS[name])
        position, moving = body._posture(now)
        assert moving and max(abs(p - s) for p, s in zip(position, standing)) > 0.02, name
    body._motion = None
