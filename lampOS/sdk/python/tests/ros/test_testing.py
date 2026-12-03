"""lampos.ros.testing, the simulated lamp shipped in the library (the Mac 3 teams' runs, 3 Dec: a game and
a focus buddy built against the tests' fake before any lamp), and lm sim, which starts it (lm fake
until the owner, 3 Dec: "lm fake sounds weird"). It takes a lamp's time unless fast."""

from __future__ import annotations

import contextlib
import json
import logging
import os
import signal
import socket
import subprocess
import sys
import time
import types
from pathlib import Path

import pytest
import websockets

import lampos.ros as lamp
import lampos.ros.testing
from lampos.ros.testing import STANDING, FakeAgent, FakeBody, FakeRing, lamp_bridge

SRC = Path(lamp.__file__).resolve().parents[1]  # where this lamp comes from: lm sim runs the same


@contextlib.contextmanager
def _ctrl_c_on():
    """A pytest started with SIGINT ignored (a shell's `&` without job control) hands that on to
    the programs it starts, which Ctrl-C then never reaches: for them, SIGINT is Python's again."""
    ignored = signal.getsignal(signal.SIGINT) == signal.SIG_IGN
    if ignored:
        signal.signal(signal.SIGINT, signal.default_int_handler)
    try:
        yield
    finally:
        if ignored:
            signal.signal(signal.SIGINT, signal.SIG_IGN)



def test_a_simulated_lamp_from_the_library_has_a_body_a_ring_and_an_agent():
    bridge = lamp_bridge(fast=True)
    FakeBody(bridge)
    FakeRing(bridge)
    FakeAgent(bridge)
    try:
        with lamp.connect(f"127.0.0.1:{bridge.port}") as conn:
            assert conn.gesture("nod") == {"name": "nod", "state": "over"}
            assert conn.light("warm", 3, seconds=2).shown is True
            assert conn.think_slow("Plan my evening", timeout=10)
            assert conn.think_fast("A warm hello") == "Time for a short walk."
            # Refused before any model, as the lamp's think socket refuses it: lm doctor's probe.
            assert conn.call("think/fast", {}) == {"error": "invalid_request"}
            assert conn.call("think/fast", {"prompt": " "}) == {"error": "invalid_request"}
    finally:
        bridge.close()


def test_a_plain_tcp_probe_is_no_fault_of_the_fake(caplog):
    # lm doctor and lm mirror open the port and close it: websockets said its handshake failed,
    # with a traceback, in the fake's terminal.
    bridge = lamp_bridge(fast=True)
    try:
        with caplog.at_level(logging.DEBUG):
            for _ in range(3):
                socket.create_connection(("127.0.0.1", bridge.port), timeout=2).close()
            time.sleep(0.3)
            with lamp.connect(f"127.0.0.1:{bridge.port}"):
                pass
            said = [record.getMessage() for record in caplog.records if record.levelno >= logging.WARNING]
            assert not said, said
            # A request sent, and broken, is still said: only a probe is no fault.
            with socket.create_connection(("127.0.0.1", bridge.port), timeout=2) as broken:
                broken.sendall(b"GARBAGE\r\n\r\n")
                broken.recv(1024)
            deadline = time.monotonic() + 3
            while not any(each.levelno >= logging.WARNING for each in caplog.records) and time.monotonic() < deadline:
                time.sleep(0.02)
    finally:
        bridge.close()
    warned = [record.getMessage() for record in caplog.records if record.levelno >= logging.WARNING]
    if int(websockets.__version__.split(".")[0]) >= 16:
        # websockets 16 and later say a request that is no HTTP only at DEBUG ("no valid HTTP
        # request"), never as a warning, and the filter has nothing to keep (17.4, 3 Dec).
        assert warned == [], warned
    else:
        assert warned == ["opening handshake failed"]





def test_a_plain_publish_on_a_topic_declared_latest_is_kept(bridge, conn):
    # Builder #4's P2 on #9506 at 27b9bbe718: the fake kept a value only for a publisher that said
    # lamp_kind latest; the bridge (client.rs at 9df893894e) takes a topic declared latest as
    # latest without it. A new listener got someone=True, the value from before.
    said = {"someone": False, "nobody_s": 10, "by": "face"}
    conn.publish("room/presence", said)
    conn.flush()
    until(lambda: ("room/presence", said) in bridge.published)
    with lamp.connect(f"127.0.0.1:{bridge.port}") as later:
        assert later.latest("room/presence", timeout=2) == said


def test_a_topic_a_program_made_stays_while_latest_and_goes_while_event():
    # As the bridge at a605cf6700: once no client publishes on a topic a client made, it goes at a
    # rescan past 10 s (here 0.3 s), unless it was declared latest, a program's state, which stays
    # with its value; a later publisher makes it again.
    bridge = lamp_bridge(fast=True, unpublished_for=0.3, rescan=0.05)
    try:
        with lamp.connect(f"127.0.0.1:{bridge.port}") as publisher:
            publisher.publish("team/state", {"score": 3}, latest=True)
            publisher.publish("team/beep", {"n": 1})
            publisher.flush()
            until(lambda: len(bridge.published) == 2)
        time.sleep(0.6)
        with lamp.connect(f"127.0.0.1:{bridge.port}") as later:
            names = [each["topic"] for each in later.topics()]
            assert "team/state" in names and "team/beep" not in names
            assert later.latest("team/state", timeout=2) == {"score": 3}
            later.publish("team/beep", {"n": 2})
            later.flush()
            until(lambda: "team/beep" in [each["topic"] for each in later.topics()])
    finally:
        bridge.close()



def test_a_bridge_that_records_nothing_keeps_nothing_in_its_parts():
    bridge = lamp_bridge(fast=True, record=False)
    body, agent = FakeBody(bridge), FakeAgent(bridge)
    try:
        with lamp.connect(f"127.0.0.1:{bridge.port}") as program:
            program.gesture("nod")
            assert program.think_slow("Plan my evening", timeout=10)
        assert (body.asked, agent.requests, bridge.calls, bridge.ops) == ([], [], [], [])
    finally:
        bridge.close()


def until(ready, timeout: float = 3.0) -> None:
    deadline = time.monotonic() + timeout
    while not ready():
        assert time.monotonic() < deadline, "waited in vain"
        time.sleep(0.01)




def test_the_simulated_lamp_takes_a_lamps_time_unless_fast(monkeypatch):
    # The two Mac 3 teams (3 Dec) found the fake far quicker than a lamp: a gesture its clip's time
    # (laugh 4.4 s), a folded lamp's stand first (stretching 13.1 s), a say 0.06 s a character and
    # 1 s. Here at a tenth of each, to test the rule, not to wait for it.
    monkeypatch.setattr(lampos.ros.testing, "GESTURE_SECONDS", {"laugh": 0.44, "stretching": 0.65})
    monkeypatch.setattr(lampos.ros.testing, "STAND_UP_SECONDS", 0.66)
    monkeypatch.setattr(lampos.ros.testing, "SAY_SECONDS", 0.1)
    monkeypatch.setattr(lampos.ros.testing, "SAY_SECONDS_A_CHARACTER", 0.006)
    for fast in (False, True):
        bridge = lamp_bridge(fast=fast)
        FakeBody(bridge, folded=True)
        try:
            with lamp.connect(f"127.0.0.1:{bridge.port}") as conn:
                took = []
                for call in (lambda: conn.gesture("stretching"), lambda: conn.gesture("laugh"),
                             lambda: conn.move([[0, 0, 0, 0, 0], [5, 0, 0, 0, 0], [0, 0, 0, 0, 0]], step_ms=750),
                             lambda: conn.say("Two hours already. Time to stand up and stretch?")):
                    started = time.monotonic()
                    call()
                    took.append(time.monotonic() - started)
        finally:
            bridge.close()
        if fast:
            assert all(each < 0.4 for each in took), took
        else:
            stretching, laugh, move, say = took
            assert 0.65 + 0.66 <= stretching < 0.65 + 0.66 + 0.4  # stood up first, folded
            assert 0.44 <= laugh < 0.44 + 0.4  # standing now
            assert 1.5 <= move < 1.5 + 0.4  # (frames - 1) x step_ms
            assert 0.1 + 0.006 * 48 <= say < 0.1 + 0.006 * 48 + 0.4


def test_the_simulated_agent_works_as_the_lamps_does(monkeypatch):
    monkeypatch.setattr(lampos.ros.testing, "AGENT_PACE", 0.05)
    bridge = lamp_bridge()
    FakeAgent(bridge)
    states: list = []
    steps: list = []
    try:
        with lamp.connect(f"127.0.0.1:{bridge.port}") as conn:
            answer = conn.think_slow("Plan my evening", on_step=steps.append, on_state=lambda state, seconds: states.append(state), timeout=10)
    finally:
        bridge.close()
    assert answer == "Sunny tomorrow, 24 C."
    assert states[:2] == ["queued", "starting"] and "working" in states
    assert [(step["kind"], step["n"], step["about"]) for step in steps] == [
        ("progress", 0, "Reading the request"), ("progress", 1, "Looking it up"), ("progress", 2, "Writing the answer"),
    ]


def test_the_simulated_ring_says_what_it_draws_and_its_word_again_while_a_light_shows(monkeypatch):
    monkeypatch.setattr(lampos.ros.testing, "RING_TICK", 0.05)
    bridge = lamp_bridge()
    FakeBody(bridge)
    FakeRing(bridge)
    reached: list = []
    try:
        with lamp.connect(f"127.0.0.1:{bridge.port}") as conn:
            with conn.subscribe("light/reached", reached.append):
                until(lambda: "light/reached" in bridge.subscribed())
                assert conn.latest("light/drawn") == lampos.ros.testing.BASE_LIGHT  # the person's own
                with conn.light("red", 4) as glow:
                    assert glow.shown is True
                    until(lambda: bridge.kept["light/drawn"] == {"on": True, "colour": "red", "level": 4})
                    until(lambda: len(reached) >= 3)  # said again while it shows
                until(lambda: bridge.kept["light/drawn"] == lampos.ros.testing.BASE_LIGHT)  # given back
    finally:
        bridge.close()
    assert {each["source"] for each in reached} == {glow._claim["source"]}


def test_the_simulated_bodys_limits_are_a_product_lamps(bridge):
    # As product lamps today: no gestures and no reach in body/limits, unless a test asks for them.
    FakeBody(bridge)
    limits = bridge.kept["body/limits"]
    assert "gestures" not in limits and not any("reach" in joint for joint in limits["joints"])



def test_the_simulated_body_says_its_joints_12_times_a_second_following_a_move():
    # A lamp says body/joint_states about 13 times a second (lm hz; tutorials 02 and 06): names,
    # positions, velocities, efforts and what each joint was last asked, moving as the body plays.
    bridge = lamp_bridge()
    FakeBody(bridge)
    said: list = []
    try:
        with lamp.connect(f"127.0.0.1:{bridge.port}") as conn:
            with conn.subscribe("body/joint_states", said.append):
                time.sleep(1.0)
                at_rest = len(said)
                conn.move([[0, 0, 0, 0, 0], [10, 0, 0, 0, 0], [0, 0, 0, 0, 0]], step_ms=750)
    finally:
        bridge.close()
    assert 9 <= at_rest <= 15, at_rest  # about 12.5 in a second
    first = said[0]
    assert first["name"] == ["base_yaw", "shoulder", "elbow", "head_roll", "head_pitch"]
    assert all(len(first[field]) == 5 for field in ("position", "velocity", "effort", "commanded"))
    standing = STANDING["position"][4]
    pitched = max(abs(each["position"][4] - standing) for each in said[at_rest:])
    assert pitched > 0.1  # 10 degrees up, as the move asked, then back
    assert abs(said[-1]["position"][4] - standing) < 0.01  # standing again once played



def test_the_simulated_lamp_says_presence_again_so_a_freshness_wait_holds():
    # The fourth developer's run, 3 Dec: lm sim said room/presence once, so the guide's freshness
    # check, listen("room/presence", timeout=3), raised Timeout on a lamp that was there.
    bridge = lamp_bridge(fast=True)
    lampos.ros.testing.presence_said(bridge, every=0.05)
    try:
        with lamp.connect(f"127.0.0.1:{bridge.port}") as conn:
            said = {"someone": False, "nobody_s": 90}
            conn.publish("room/presence", said)
            conn.flush()
            with conn.listen("room/presence", timeout=2) as fresh:
                heard = [next(fresh) for _ in range(4)]
            assert heard[-1] == said  # a program's own publish is what is said again
    finally:
        bridge.close()
