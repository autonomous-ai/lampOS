"""The kit's "later" queue, built (the owner, 3 Dec): lamp.run, lm forward, features, think slow's
handle and lm pub's word on a topic it makes."""

from __future__ import annotations

import contextlib
import os
import signal
import socket
import subprocess
import sys
import time
from pathlib import Path

import pytest

import lamp
from lamp import cli
from lamp.testing import FakeAgent, lamp_bridge

SRC = Path(lamp.__file__).resolve().parents[1]


@contextlib.contextmanager
def ctrl_c_on():
    """A pytest started with SIGINT ignored (a shell's `&`) hands that on to what it starts."""
    ignored = signal.getsignal(signal.SIGINT) == signal.SIG_IGN
    if ignored:
        signal.signal(signal.SIGINT, signal.default_int_handler)
    try:
        yield
    finally:
        if ignored:
            signal.signal(signal.SIGINT, signal.SIG_IGN)


def started(argv: list[str], **env: str) -> subprocess.Popen:
    with ctrl_c_on():
        return subprocess.Popen(argv, env={**os.environ, "PYTHONPATH": str(SRC), "PYTHONUNBUFFERED": "1", **env},
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)


def test_run_ends_a_program_quietly_with_130_on_ctrl_c(bridge):
    # A program that listens for ever, as the tutorials' and examples' loops do: Ctrl-C ended it
    # with a traceback. lamp.run(main) exits 130, saying nothing.
    program = (
        "import sys, lamp\n"
        "def main():\n"
        "    lamp.connect(sys.argv[1])\n"
        "    print('listening', flush=True)\n"
        "    for presence in lamp.listen('room/presence'):\n"
        "        pass\n"
        "lamp.run(main)\n"
    )
    run = started([sys.executable, "-c", program, f"127.0.0.1:{bridge.port}"])
    try:
        assert run.stdout.readline().strip() == "listening"
        time.sleep(0.2)
        run.send_signal(signal.SIGINT)
        assert run.wait(10) == 130
        assert run.stderr.read() == ""  # no traceback
    finally:
        if run.poll() is None:
            run.kill()
    for main, code in (("lambda: None", 0), ("lambda: 3", 3)):  # what main returns, as a command's exit
        assert subprocess.run([sys.executable, "-c", f"import lamp; lamp.run({main})"],
                              env={**os.environ, "PYTHONPATH": str(SRC)}, timeout=30).returncode == code


def test_lm_forward_carries_a_program_to_the_lamp_from_this_computer(bridge):
    # A Mac keeps Python under tmux, SSH or an agent from the network: lm forward, run where it
    # may reach the lamp, gives it on 127.0.0.1.
    forward = started([sys.executable, "-m", "lamp", "forward", f"127.0.0.1:{bridge.port}"])
    try:
        line = forward.stdout.readline().strip()
        assert line.startswith("export LAMP=127.0.0.1:") and line != f"export LAMP=127.0.0.1:{bridge.port}", line
        at = line.split("=", 1)[1]
        with lamp.connect(at) as conn:
            assert conn.say("Hello through the forward") == {"outcome": "spoken"}
            assert conn.latest("room/presence")["someone"] is True
        forward.send_signal(signal.SIGINT)
        assert forward.wait(10) == 0
        assert "forwarding" in forward.stderr.read()
    finally:
        if forward.poll() is None:
            forward.kill()
    assert ("voice/say", {"text": "Hello through the forward", "exact": True}) in bridge.calls


def test_lm_forward_says_when_the_lamp_isnt_there(capsys):
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        port = probe.getsockname()[1]  # nothing listens there now
    assert cli.main(["forward", f"127.0.0.1:{port}"]) == 3
    assert "refuses connections" in capsys.readouterr().err


def test_features_are_what_the_bridge_says_or_unknown():
    # The bridge says its features in serverInfo's metadata, whose values are text: names apart
    # by commas or spaces, or a JSON list; none said is an older bridge, its features unknown.
    for said, features in (
        ("deploy.restart_policy,topics.lamp_kind", {"deploy.restart_policy", "topics.lamp_kind"}),
        ("deploy.restart_policy topics.lamp_kind=1", {"deploy.restart_policy", "topics.lamp_kind"}),
        ('["deploy.restart_policy"]', {"deploy.restart_policy"}),
        ("", set()),
    ):
        bridge = lamp_bridge(fast=True, metadata={"features": said})
        try:
            with lamp.connect("127.0.0.1", bridge.port) as conn:
                assert conn.features() == features
        finally:
            bridge.close()
    bridge = lamp_bridge(fast=True)
    try:
        with lamp.connect("127.0.0.1", bridge.port):
            assert lamp.features() is None  # the module's, on its default lamp
    finally:
        bridge.close()


def test_doctor_features_says_what_the_bridge_does_and_what_it_doesnt(capsys):
    for features, lines in (
        ("deploy.restart_policy,topics.lamp_kind,apps.logs", [
            "ok    feature apps.logs",
            "ok    feature deploy.restart_policy: a program that exits 0 is finished, started again only after a failure (or any exit, with --always)",
            "ok    feature topics.lamp_kind: publish(latest=True) and lm pub --latest make a topic that keeps its newest message",
        ]),
        ("topics.lamp_kind", [
            "ok    feature topics.lamp_kind: publish(latest=True) and lm pub --latest make a topic that keeps its newest message",
            "note  no deploy.restart_policy: this lamp's bridge restarts every exit: a program that ends is started again, and --always changes nothing",
            "      fix: a newer bridge, from an update of the lamp, does it",
        ]),
        (None, [
            "note  an older bridge: features unknown",
            "      fix: what a page says of deploy restarts and kept topics may not hold here",
        ]),
    ):
        bridge = lamp_bridge(fast=True, metadata={} if features is None else {"features": features})
        try:
            assert cli.main(["doctor", "--features", "--lamp", f"127.0.0.1:{bridge.port}"]) == 0
            said = capsys.readouterr().out.splitlines()
            start = next(i for i, line in enumerate(said) if line.startswith("ok    think fast")) + 1
            assert said[start:start + len(lines)] == lines, said
            assert cli.main(["doctor", "--lamp", f"127.0.0.1:{bridge.port}"]) == 0
            assert "feature" not in capsys.readouterr().out  # only when asked
        finally:
            bridge.close()


def test_think_slow_without_waiting_gives_a_task_to_follow(bridge, conn):
    # A handle: its state as it goes, and its answer when it ends. No cancel: the bridge's think/slow
    # can't stop a task the agent has (lamp-tasks cancels only before the hand-over).
    FakeAgent(bridge, delay=0.3)
    bridge.wait_for(lambda: "think/slow" in conn.services())  # the agent came after the connection
    task = conn.think_slow("Plan my evening", wait=False)
    assert isinstance(task, lamp.SlowTask) and task.status() in ("queued", "starting", "working", "unknown")
    assert not hasattr(task, "cancel")
    answer = task.answer(timeout=5)
    assert answer == "Sunny tomorrow, 24 C." and (answer.task_id, answer.store) == (task.task_id, task.store)
    assert task.done and task.status() == "finished"


def test_a_failed_task_without_waiting_raises_at_its_answer(bridge, conn):
    FakeAgent(bridge, end="failed", error="no network")
    bridge.wait_for(lambda: "think/slow" in conn.services())
    task = conn.think_slow("Plan my evening", wait=False)
    with pytest.raises(lamp.ServiceError, match="failed on task 42: no network"):
        task.answer(timeout=5)
    assert task.status() == "failed"


def test_lm_pub_says_a_later_listener_misses_a_message_on_a_topic_it_makes(capsys, bridge):
    # The Mac 1 team: a one-shot lm pub was missed by a listener that subscribed a moment after.
    at = f"127.0.0.1:{bridge.port}"
    assert cli.main(["pub", "team/news", '{"n": 1}', "--lamp", at]) == 0
    out, err = capsys.readouterr()
    assert out == "sent on team/news\n"
    assert "team/news is new: nobody listened to it yet" in err and "--latest keeps it for them" in err
    assert cli.main(["pub", "team/news", '{"n": 2}', "--lamp", at]) == 0  # there now: said once made
    assert "is new" not in capsys.readouterr().err
    assert cli.main(["pub", "team/state", '{"n": 1}', "--latest", "--lamp", at]) == 0  # kept for them
    assert "is new" not in capsys.readouterr().err
