"""lamp.testing, the pretend lamp shipped in the library (the Mac 3 teams' runs, 3 Dec: a game and a
focus buddy built against the tests' fake before any lamp), and lm fake, which starts it."""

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

import lamp
from lamp.testing import FakeAgent, FakeBody, FakeRing, lamp_bridge

SRC = Path(lamp.__file__).resolve().parents[1]  # where this lamp comes from: lm fake runs the same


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


def test_the_library_alone_never_loads_the_pretend_lamp():
    loaded = subprocess.run(
        [sys.executable, "-c", "import sys, lamp, lamp.cli; print('lamp.testing' in sys.modules)"],
        env={**os.environ, "PYTHONPATH": str(SRC)}, capture_output=True, text=True, timeout=30,
    )
    assert loaded.stdout.strip() == "False", loaded.stderr


def test_a_pretend_lamp_from_the_library_has_a_body_a_ring_and_an_agent():
    bridge = lamp_bridge()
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
    bridge = lamp_bridge()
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
    assert [record.getMessage() for record in caplog.records if record.levelno >= logging.WARNING] == ["opening handshake failed"]


def test_lm_fake_says_what_to_export_and_ends_on_ctrl_c(tmp_path):
    env = {**os.environ, "PYTHONPATH": str(SRC), "PYTHONUNBUFFERED": "1"}
    env.pop("LAMP", None)
    with _ctrl_c_on():
        fake = subprocess.Popen([sys.executable, "-m", "lamp", "fake"], env=env, stdout=subprocess.PIPE,
                                stderr=subprocess.PIPE, text=True)
    try:
        line = fake.stdout.readline()  # type: ignore[union-attr]
        assert line.startswith("export LAMP=127.0.0.1:"), line
        at = line.strip().split("=", 1)[1]
        socket.create_connection(tuple(at.split(":")), timeout=2).close()  # as lm doctor and mirror probe it
        with lamp.connect(at) as conn:
            assert conn.gesture("nod") == {"name": "nod", "state": "over"}
            assert conn.light("cyan", 2, seconds=2).shown is True
        fake.send_signal(signal.SIGINT)
        assert fake.wait(10) == 0
        err = fake.stderr.read()  # type: ignore[union-attr]
        assert err.startswith(f"lm: a pretend lamp at {at}:") and "Traceback" not in err and "handshake" not in err, err
    finally:
        if fake.poll() is None:
            fake.kill()


def test_lm_fake_ends_on_ctrl_c_whichever_thread_it_comes_to():
    # macOS hands a process's SIGINT to any thread not blocking it, and Python acts on it only when
    # the main thread next runs: lm fake slept an hour at a time, so a Ctrl-C that came to one of
    # its threads didn't end it (the full suite, 3 Dec: still running 10 s on). Here the main
    # thread blocks SIGINT, so the signal comes to another thread every time.
    script = (
        "import signal, sys, threading, time\n"
        "threading.Thread(target=lambda: time.sleep(60), daemon=True).start()\n"
        "signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGINT})\n"
        "from lamp import cli\n"
        "sys.exit(cli.main(['fake']))\n"
    )
    env = {**os.environ, "PYTHONPATH": str(SRC), "PYTHONUNBUFFERED": "1"}
    with _ctrl_c_on():
        fake = subprocess.Popen([sys.executable, "-c", script], env=env, stdout=subprocess.PIPE,
                                stderr=subprocess.DEVNULL, text=True)
    try:
        assert fake.stdout.readline().startswith("export LAMP=127.0.0.1:")  # type: ignore[union-attr]
        started = time.monotonic()
        fake.send_signal(signal.SIGINT)
        assert fake.wait(5) == 0
        assert time.monotonic() - started < 1.0
    finally:
        if fake.poll() is None:
            fake.kill()


def test_lm_fake_says_its_address_as_json_and_a_port_in_use_plainly(capsys, monkeypatch):
    from lamp import cli

    def ctrl_c(seconds):
        raise KeyboardInterrupt

    monkeypatch.setattr(cli, "time", types.SimpleNamespace(sleep=ctrl_c))  # Ctrl-C at its first wait
    assert cli.main(["fake", "--json"]) == 0
    said = json.loads(capsys.readouterr().out)
    assert list(said) == ["lamp"] and said["lamp"].startswith("127.0.0.1:")
    with socket.socket() as taken:
        taken.bind(("127.0.0.1", 0))
        taken.listen()
        port = taken.getsockname()[1]
        assert cli.main(["fake", "--port", str(port)]) == 1
    out, err = capsys.readouterr()
    assert out == "" and err.startswith(f"lm: no pretend lamp on port {port}: "), err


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
    bridge = lamp_bridge(unpublished_for=0.3, rescan=0.05)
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


def test_lm_fake_keeps_nothing_of_what_it_was_sent(capsys, monkeypatch):
    # Builder #4's P2 on #9506 at 27b9bbe718: lm fake, meant to run until Ctrl-C, kept every
    # message and call it was ever sent (32 payloads of 256 KiB, all kept, with no client left).
    from lamp import cli

    made: list = []
    real = lamp.testing.lamp_bridge

    def kept_hold_of(**options):
        made.append(real(**options))
        return made[-1]

    def a_program_then_ctrl_c(seconds):
        bridge = made[0]
        with lamp.connect(f"127.0.0.1:{bridge.port}") as program:
            for n in range(8):
                program.publish("team/blob", {"n": n, "data": "x" * 65536})
            program.call("voice/say", {"text": "hi"})
            program.gesture("nod")
            program.flush()
        until(lambda: not bridge.clients)
        raise KeyboardInterrupt

    monkeypatch.setattr(lamp.testing, "lamp_bridge", kept_hold_of)
    monkeypatch.setattr(cli, "time", types.SimpleNamespace(sleep=a_program_then_ctrl_c))
    assert cli.main(["fake"]) == 0
    bridge = made[0]
    assert (bridge.record, bridge.published, bridge.calls, bridge.ops, bridge.violations) == (False, [], [], [], [])
    capsys.readouterr()


def test_a_bridge_that_records_nothing_keeps_nothing_in_its_parts():
    bridge = lamp_bridge(record=False)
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
