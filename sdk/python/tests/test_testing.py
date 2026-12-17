"""pai.testing, the simulated robot shipped in the library (the Mac 3 teams' runs, 3 Dec: a game and
a focus buddy built against the tests' fake before any robot), and pai sim, which starts it (pai fake
until the owner, 3 Dec: "pai fake sounds weird"). It takes a robot's time unless fast."""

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

import pai
import pai.testing
from pai.testing import ANSWER, STANDING, FakeAgent, FakeBody, FakeRing, lamp_bridge
from conftest import STALL

SRC = Path(pai.__file__).resolve().parents[1]  # where this robot comes from: pai sim runs the same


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


def test_the_library_alone_never_loads_the_simulated_lamp():
    loaded = subprocess.run(
        [sys.executable, "-c", "import sys, pai, pai.cli; print('pai.testing' in sys.modules)"],
        env={**os.environ, "PYTHONPATH": str(SRC)}, capture_output=True, text=True, timeout=30,
    )
    assert loaded.stdout.strip() == "False", loaded.stderr


def test_a_simulated_lamp_from_the_library_has_a_body_a_ring_and_an_agent():
    bridge = lamp_bridge(fast=True)
    FakeBody(bridge)
    FakeRing(bridge)
    FakeAgent(bridge)
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as conn:
            assert conn.gesture("nod") == {"name": "nod", "state": "over"}
            assert conn.light("warm", 3, seconds=2).shown is True
            assert conn.think_slow("Plan my evening", timeout=10)
            assert conn.think_fast("A warm hello") == "This is a stand-in answer: no model runs on the simulated robot."
            # Refused before any model, as the robot's think socket refuses it: pai doctor's probe.
            assert conn.call("think/fast", {}) == {"error": "invalid_request"}
            assert conn.call("think/fast", {"prompt": " "}) == {"error": "invalid_request"}
    finally:
        bridge.close()


def test_a_plain_tcp_probe_is_no_fault_of_the_fake(caplog):
    # pai doctor and pai mirror open the port and close it: websockets said its handshake failed,
    # with a traceback, in the fake's terminal.
    bridge = lamp_bridge(fast=True)
    try:
        with caplog.at_level(logging.DEBUG):
            for _ in range(3):
                socket.create_connection(("127.0.0.1", bridge.port), timeout=2).close()
            time.sleep(0.3)
            with pai.connect(f"127.0.0.1:{bridge.port}"):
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
    assert [record.getMessage() for record in caplog.records if record.levelno >= logging.WARNING] == ["opening handshake failed"]


def test_lm_sim_says_what_to_export_and_ends_on_ctrl_c(tmp_path):
    env = {**os.environ, "PYTHONPATH": str(SRC), "PYTHONUNBUFFERED": "1"}
    env.pop("ROBOT", None)
    with _ctrl_c_on():
        fake = subprocess.Popen([sys.executable, "-m", "pai", "sim", "--fast"], env=env, stdout=subprocess.PIPE,
                                stderr=subprocess.PIPE, text=True)
    try:
        line = fake.stdout.readline()  # type: ignore[union-attr]
        assert line.startswith("export ROBOT=127.0.0.1:"), line
        at = line.strip().split("=", 1)[1]
        socket.create_connection(tuple(at.split(":")), timeout=2).close()  # as pai doctor and mirror probe it
        with pai.connect(at) as conn:
            assert conn.gesture("nod") == {"name": "nod", "state": "over"}
            assert conn.light("cyan", 2, seconds=2).shown is True
        fake.send_signal(signal.SIGINT)
        assert fake.wait(10) == 0
        err = fake.stderr.read()  # type: ignore[union-attr]
        assert err.startswith("Starting your virtual lamp... done") and at not in err and "Traceback" not in err and "handshake" not in err, err
    finally:
        if fake.poll() is None:
            fake.kill()


def test_lm_sim_ends_on_ctrl_c_whichever_thread_it_comes_to():
    # macOS may hand a process's SIGINT to any of its threads, and Python acts on it only when the
    # main thread next runs: pai sim slept an hour at a time, so a Ctrl-C that came to one of its
    # threads didn't end it (the full suite, 3 Dec: still running 10 s on). Here it is sent to
    # another thread by name, when the test says. (Blocking it in the main thread instead, as this
    # test did, never delivered it at all on GitHub's macOS 15 runner once lamp was imported, why
    # not known; run as a person runs it, pai sim ended there: probed 7 Dec.)
    script = (
        "import signal, sys, threading, time\n"
        "other = threading.Thread(target=lambda: time.sleep(60), daemon=True)\n"
        "other.start()\n"
        "told = lambda: (sys.stdin.readline(), signal.pthread_kill(other.ident, signal.SIGINT))\n"
        "threading.Thread(target=told, daemon=True).start()\n"
        "from pai import cli\n"
        "import faulthandler\n"
        "faulthandler.dump_traceback_later(20)\n"  # a sim that hangs says where
        "sys.exit(cli.main(['sim']))\n"
    )
    env = {**os.environ, "PYTHONPATH": str(SRC), "PYTHONUNBUFFERED": "1"}
    with _ctrl_c_on():
        fake = subprocess.Popen([sys.executable, "-c", script], env=env, stdin=subprocess.PIPE,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    try:
        assert fake.stdout.readline().startswith("export ROBOT=127.0.0.1:")  # type: ignore[union-attr]
        started = time.monotonic()
        fake.stdin.write("\n")  # type: ignore[union-attr]
        fake.stdin.flush()  # type: ignore[union-attr]
        try:
            _, said = fake.communicate(timeout=30)
        except subprocess.TimeoutExpired:
            fake.kill()
            _, said = fake.communicate()
        assert fake.returncode == 0 and time.monotonic() - started < 1.0 + STALL, (
            f"exit {fake.returncode} after {time.monotonic() - started:.1f} s:\n{said[-6000:]}")
    finally:
        if fake.poll() is None:
            fake.kill()


def test_lm_sim_says_its_address_as_json_and_a_port_in_use_plainly(capsys, monkeypatch):
    from pai import cli

    def ctrl_c(seconds):
        raise KeyboardInterrupt

    monkeypatch.setattr(cli, "time", types.SimpleNamespace(sleep=ctrl_c))  # Ctrl-C at its first wait
    assert cli.main(["sim", "--json"]) == 0
    said = json.loads(capsys.readouterr().out)
    assert list(said) == ["robot"] and said["robot"].startswith("127.0.0.1:")
    with socket.socket() as taken:
        taken.bind(("127.0.0.1", 0))
        taken.listen()
        port = taken.getsockname()[1]
        assert cli.main(["sim", "--port", str(port)]) == 1
    out, err = capsys.readouterr()
    assert out == "" and err.startswith(f"Starting your virtual lamp... failed\n\n  Port {port}: "), err


def test_a_plain_publish_on_a_topic_declared_latest_is_kept(bridge, conn):
    # Builder #4's P2 on #9506 at 27b9bbe718: the fake kept a value only for a publisher that said
    # lamp_kind latest; the bridge (client.rs at 9df893894e) takes a topic declared latest as
    # latest without it. A new listener got someone=True, the value from before.
    said = {"someone": False, "nobody_s": 10, "by": "face"}
    conn.publish("room/presence", said)
    conn.flush()
    until(lambda: ("room/presence", said) in bridge.published)
    with pai.connect(f"127.0.0.1:{bridge.port}") as later:
        assert later.latest("room/presence", timeout=2) == said


def test_a_topic_a_program_made_stays_while_latest_and_goes_while_event():
    # As the bridge at a605cf6700: once no client publishes on a topic a client made, it goes at a
    # rescan past 10 s (here 0.3 s), unless it was declared latest, a program's state, which stays
    # with its value; a later publisher makes it again.
    bridge = lamp_bridge(fast=True, unpublished_for=0.3, rescan=0.05)
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as publisher:
            publisher.publish("team/state", {"score": 3}, latest=True)
            publisher.publish("team/beep", {"n": 1})
            publisher.flush()
            until(lambda: len(bridge.published) == 2)
        time.sleep(0.6)
        with pai.connect(f"127.0.0.1:{bridge.port}") as later:
            names = [each["topic"] for each in later.topics()]
            assert "team/state" in names and "team/beep" not in names
            assert later.latest("team/state", timeout=2) == {"score": 3}
            later.publish("team/beep", {"n": 2})
            later.flush()
            until(lambda: "team/beep" in [each["topic"] for each in later.topics()])
    finally:
        bridge.close()


def test_lm_sim_keeps_nothing_of_what_it_was_sent(capsys, monkeypatch):
    # Builder #4's P2 on #9506 at 27b9bbe718: pai sim, meant to run until Ctrl-C, kept every
    # message and call it was ever sent (32 payloads of 256 KiB, all kept, with no client left).
    from pai import cli

    made: list = []
    real = pai.testing.lamp_bridge

    def kept_hold_of(**options):
        made.append(real(**options))
        return made[-1]

    def a_program_then_ctrl_c(seconds):
        bridge = made[0]
        with pai.connect(f"127.0.0.1:{bridge.port}") as program:
            for n in range(8):
                program.publish("team/blob", {"n": n, "data": "x" * 65536})
            program.call("voice/say", {"text": "hi"})
            program.gesture("nod")
            program.flush()
        until(lambda: not bridge.clients)
        raise KeyboardInterrupt

    monkeypatch.setattr(pai.testing, "lamp_bridge", kept_hold_of)
    monkeypatch.setattr(cli, "time", types.SimpleNamespace(sleep=a_program_then_ctrl_c))
    assert cli.main(["sim", "--fast"]) == 0
    bridge = made[0]
    assert (bridge.record, bridge.published, bridge.calls, bridge.ops, bridge.violations) == (False, [], [], [], [])
    capsys.readouterr()


def test_a_bridge_that_records_nothing_keeps_nothing_in_its_parts():
    bridge = lamp_bridge(fast=True, record=False)
    body, agent = FakeBody(bridge), FakeAgent(bridge)
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as program:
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



def test_there_is_no_lm_fake_now(capsys):
    from pai import cli

    with pytest.raises(SystemExit) as ended:
        cli.main(["fake"])
    assert ended.value.code == 2 and "invalid choice: 'fake'" in capsys.readouterr().err


def test_the_simulated_lamp_takes_a_lamps_time_unless_fast(monkeypatch):
    # The two Mac 3 teams (3 Dec) found the fake far quicker than a robot: a gesture its clip's time
    # (laugh 4.4 s), a folded lamp's stand first (stretching 13.1 s), a say 0.06 s a character and
    # 1 s. Here at a tenth of each, to test the rule, not to wait for it.
    monkeypatch.setattr(pai.testing, "GESTURE_SECONDS", {"laugh": 0.44, "stretching": 0.65})
    monkeypatch.setattr(pai.testing, "STAND_UP_SECONDS", 0.66)
    monkeypatch.setattr(pai.testing, "SAY_SECONDS", 0.1)
    monkeypatch.setattr(pai.testing, "SAY_SECONDS_A_CHARACTER", 0.006)
    for fast in (False, True):
        bridge = lamp_bridge(fast=fast)
        FakeBody(bridge, folded=True)
        try:
            with pai.connect(f"127.0.0.1:{bridge.port}") as conn:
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
            assert all(each < 0.4 + STALL for each in took), took
        else:
            stretching, laugh, move, say = took
            assert 0.65 + 0.66 <= stretching < 0.65 + 0.66 + 0.4 + STALL  # stood up first, folded
            assert 0.44 <= laugh < 0.44 + 0.4 + STALL  # standing now
            assert 1.5 <= move < 1.5 + 0.4 + STALL  # (frames - 1) x step_ms
            assert 0.1 + 0.006 * 48 <= say < 0.1 + 0.006 * 48 + 0.4 + STALL


@pytest.mark.parametrize("fast", [False, True])
def test_simulated_duration_and_completion_are_exact_on_its_clock(monkeypatch, fast):
    # Host scheduling is covered separately. These exact durations catch missing
    # or doubled waits even when the loopback test allows a Mac scheduling stall.
    clock = types.SimpleNamespace(now=0.0)
    def sleep(seconds):
        clock.now += seconds
    monkeypatch.setattr(pai.testing, "time", types.SimpleNamespace(
        monotonic=lambda: clock.now, sleep=sleep))
    monkeypatch.setattr(pai.testing, "GESTURE_SECONDS", {"laugh": 0.44, "stretching": 0.65})
    monkeypatch.setattr(pai.testing, "STAND_UP_SECONDS", 0.66)
    monkeypatch.setattr(pai.testing, "SAY_SECONDS", 0.1)
    monkeypatch.setattr(pai.testing, "SAY_SECONDS_A_CHARACTER", 0.006)
    events = []
    body = object.__new__(FakeBody)  # No threads or sockets: exercise real _play/_takes.
    body.fast, body.folded, body.stale, body.drop, body.after = fast, True, False, False, 0.05
    body.bridge = types.SimpleNamespace(emit=lambda topic, value: events.append((clock.now, topic, value)))
    body.told = types.SimpleNamespace(set=lambda: None)
    move = {"move": {"frames": [[0]*5, [5,0,0,0,0], [0]*5], "step_ms": 750}}
    for name, request, duration in (("stretching", {}, 1.31), ("laugh", {}, 0.44), ("move", move, 1.5)):
        began = clock.now
        body._play(name, request)
        expected = 0.0 if fast else duration
        assert clock.now - began == pytest.approx(0.10 + expected)
        assert [(event[2]["name"], event[2]["state"]) for event in events[-3:]] == [
            ("idle", "began"), (name, "began"), (name, "over")]
        assert events[-1][0] - events[-2][0] == pytest.approx(0.05 + expected)
    words = "Two hours already. Time to stand up and stretch?"
    assert len(words) == 48
    began = clock.now
    body.bridge.fast = fast
    events.clear()
    assert pai.testing._say(body.bridge, {"text": words}) == {"outcome": "spoken"}
    assert events == [(began, "voice/said", {"text": words, "finished": True})]
    assert clock.now - began == pytest.approx(0.0 if fast else 0.388)


def test_the_simulated_agent_works_as_the_lamps_does(monkeypatch):
    monkeypatch.setattr(pai.testing, "AGENT_PACE", 0.05)
    bridge = lamp_bridge()
    FakeAgent(bridge)
    states: list = []
    steps: list = []
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as conn:
            answer = conn.think_slow("Plan my evening", on_step=steps.append, on_state=lambda state, seconds: states.append(state), timeout=10)
    finally:
        bridge.close()
    assert answer == ANSWER
    assert states[:2] == ["queued", "starting"] and "working" in states
    assert [(step["kind"], step["n"], step["about"]) for step in steps] == [
        ("progress", 0, "Reading the request"), ("progress", 1, "Looking it up"), ("progress", 2, "Writing the answer"),
    ]


def test_the_simulated_ring_says_what_it_draws_and_its_word_again_while_a_light_shows(monkeypatch):
    monkeypatch.setattr(pai.testing, "RING_TICK", 0.05)
    bridge = lamp_bridge()
    FakeBody(bridge)
    FakeRing(bridge)
    reached: list = []
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as conn:
            with conn.subscribe("light/reached", reached.append):
                until(lambda: "light/reached" in bridge.subscribed())
                assert conn.latest("light/drawn") == pai.testing.BASE_LIGHT  # the person's own
                with conn.light("red", 4) as glow:
                    assert glow.shown is True
                    until(lambda: bridge.kept["light/drawn"] == {"on": True, "colour": "red", "level": 4})
                    until(lambda: len(reached) >= 3)  # said again while it shows
                until(lambda: bridge.kept["light/drawn"] == pai.testing.BASE_LIGHT)  # given back
    finally:
        bridge.close()
    assert {each["source"] for each in reached} == {glow._claim["source"]}


def test_the_simulated_bodys_limits_are_a_product_lamps(bridge):
    # As product lamps today: no gestures and no reach in body/limits, unless a test asks for them.
    FakeBody(bridge)
    limits = bridge.kept["body/limits"]
    assert "gestures" not in limits and not any("reach" in joint for joint in limits["joints"])



def test_the_simulated_body_says_its_joints_12_times_a_second_following_a_move():
    # A robot says body/joint_states about 13 times a second (pai hz; tutorials 02 and 06): names,
    # positions, velocities, efforts and what each joint was last asked, moving as the body plays.
    bridge = lamp_bridge()
    FakeBody(bridge)
    said: list = []
    standing = STANDING["position"][4]
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as conn:
            with conn.subscribe("body/joint_states", said.append):
                time.sleep(1.0)
                at_rest = len(said)
                conn.move([[0, 0, 0, 0, 0], [10, 0, 0, 0, 0], [0, 0, 0, 0, 0]], step_ms=750)
                completed = len(said)
                # Gesture completion and periodic joint samples arrive independently. Keep listening
                # until a sample after completion says standing, within the usual fixture wait.
                until(lambda: len(said) > completed and abs(said[-1]["position"][4] - standing) < 0.01)
    finally:
        bridge.close()
    assert 9 <= at_rest <= 15, at_rest  # about 12.5 in a second
    first = said[0]
    assert first["name"] == ["base_yaw", "shoulder", "elbow", "head_roll", "head_pitch"]
    assert all(len(first[field]) == 5 for field in ("position", "velocity", "effort", "commanded"))
    pitched = max(abs(each["position"][4] - standing) for each in said[at_rest:])
    assert pitched > 0.1  # 10 degrees up, as the move asked, then back
    assert abs(said[-1]["position"][4] - standing) < 0.01  # standing again once played


def test_the_simulated_executive_sets_the_persons_light_as_the_lamps_does(capsys):
    # cli lesson 05: pai call actions/call '{"name":"light_colour","args":{"colour":"blue"}}' --json,
    # with the executive's answers (crates/actions): it changes the person's own light.
    from pai import cli

    bridge = lamp_bridge(fast=True)
    FakeBody(bridge)
    FakeRing(bridge)
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as conn:
            assert conn.call("actions/call", {"name": "light_colour", "args": {"colour": "blue"}}) == {
                "ok": True, "result": {"result": "My light is blue now."}}
            assert bridge.kept["light/state"] == bridge.kept["light/drawn"] == {"on": True, "colour": "blue", "level": 1}
            assert conn.call("actions/call", {"name": "light_colour", "args": {"colour": "blue"}}) == {
                "ok": True, "result": {"result": "My light is already blue."}}
            assert conn.call("actions/call", {"name": "light_colour", "args": {"colour": "warm"}})["result"] == {
                "result": "My light is warm white now."}
            assert conn.call("actions/call", {"name": "light_colour", "args": {"colour": "magenta"}}) == {
                "ok": False, "error": "That is not a colour my light can show."}
            assert conn.call("actions/call", {"name": "volume_up", "args": {}}) == {"ok": False, "error": "I can't do that."}
            assert [tool["name"] for tool in conn.call("actions/tools", {})["tools"]] == [
                "light_on", "light_off", "light_colour", "light_brighter", "light_dimmer", "light_warmer", "light_cooler",
            ]  # the light's seven, as a robot with a light lists them (0.1.49)
            with conn.light("red", 4):  # a program's light covers the person's until given back
                conn.call("actions/call", {"name": "light_colour", "args": {"colour": "green"}})
                assert bridge.kept["light/drawn"]["colour"] == "red" and bridge.kept["light/state"]["colour"] == "green"
        assert cli.main(["call", "actions/call", '{"name":"light_colour","args":{"colour":"blue"}}', "--json",
                         "--robot", f"127.0.0.1:{bridge.port}"]) == 0
        assert '"ok": true' in capsys.readouterr().out
    finally:
        bridge.close()


def test_the_simulated_lamp_says_presence_again_so_a_freshness_wait_holds():
    # The fourth developer's run, 3 Dec: pai sim said room/presence once, so the guide's freshness
    # check, listen("room/presence", timeout=3), raised Timeout on a robot that was there.
    bridge = lamp_bridge(fast=True)
    pai.testing.presence_said(bridge, every=0.05)
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as conn:
            said = {"someone": False, "nobody_s": 90}
            conn.publish("room/presence", said)
            conn.flush()
            with conn.listen("room/presence", timeout=2) as fresh:
                heard = [next(fresh) for _ in range(4)]
            assert heard[-1] == said  # a program's own publish is what is said again
    finally:
        bridge.close()
