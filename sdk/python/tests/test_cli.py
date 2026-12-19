"""pai, the command line, against the fake bridge: what each command prints, and its
exit code: 0 ok, 1 the call failed, 2 usage, 3 can't connect."""

from __future__ import annotations

import errno
import json
import re
import socket
import subprocess
import sys
import threading
import time
from types import SimpleNamespace

import pytest
from conftest import STALL, FakeApps

import pai
from pai.testing import (
    ANSWER,
    JOINTS,
    LIMITS,
    LIMITS_WITH_REACH,
    PRESENCE,
    STANDING,
    FakeAgent,
    FakeBody,
    FakeBridge,
    lamp_bridge,
)
from pai import cli


def test_invoked_name_in_help_and_errors(monkeypatch, capsys):
    name = "pai"
    monkeypatch.setattr(sys, "argv", [f"/bin/{name}"])
    with pytest.raises(SystemExit) as help_exit:
        cli.main(["--help"])
    assert help_exit.value.code == 0
    help_text = capsys.readouterr().out
    assert help_text.startswith(f"usage: {name} ")
    assert f"{name} doctor" in " ".join(help_text.split())
    with pytest.raises(SystemExit) as error_exit:
        cli.main(["light"])
    assert error_exit.value.code == 2
    assert f"{name}: error: no command 'light'; use {name} pub" in capsys.readouterr().err
    assert cli.main(["slow", ""]) == 2
    assert capsys.readouterr().err.startswith(f"{name}: ")


def test_doctor_checks_each_step_on_the_way_to_the_lamp(capsys, bridge, at):
    code, out, _ = run_cli(capsys, "doctor", "--robot", at)
    lines = out.splitlines()
    assert code == 0
    assert lines[:3] == ["Checking your robot... done", "", "Connection details:"]
    lines = lines[3:]
    assert lines[0].startswith("  python ") and ", websockets " in lines[0] and f", physical-ai-sdk {pai.__version__}" in lines[0]
    assert lines[1:] == [
        f"  the robot: {at}",
        "  the address is 127.0.0.1",
        f"  {at} takes connections",
        "  the bridge answers: simulated lamp-bridge, foxglove.websocket.v1, 5 topics, 3 services",
        "  think fast is on: pai fast, pai.think_fast",
        "", "Explore topics and services:", "  pai ls",
    ]
    code, out, _ = run_cli(capsys, "doctor", "--json", "--robot", at)
    assert code == 0 and all(each["ok"] for each in json.loads(out))
    # Its probe asks the model nothing: no prompt, no system, no persona, which the robot's think
    # socket refuses before any model is asked ("invalid_request"); the socket being there is "on".
    assert [request for service, request in bridge.calls if service == "think/fast"] == [{}, {}]


def test_doctor_says_how_to_fix_a_name_that_doesnt_resolve(capsys, monkeypatch):
    def nowhere(*args, **kwargs):
        raise socket.gaierror(8, "nodename nor servname provided, or not known")

    monkeypatch.setattr(cli.socket, "getaddrinfo", nowhere)
    code, out, _ = run_cli(capsys, "doctor", "--robot", "lamp-0000.local")
    assert code == 3
    assert "  lamp-0000.local doesn't resolve ([Errno 8] nodename nor servname provided, or not known)" in out
    assert "  check the name on the robot's label\n  or use its IP address" in out


def test_doctor_on_a_mac_says_to_allow_local_network(capsys, at, monkeypatch):
    def no_route(*args, **kwargs):
        raise OSError(errno.EHOSTUNREACH, "No route to host")

    monkeypatch.setattr(cli.socket, "create_connection", no_route)
    monkeypatch.setattr(cli, "_on_macos", lambda: True)
    code, out, _ = run_cli(capsys, "doctor", "--robot", at)
    assert code == 3
    assert f"  {at} is out of reach: No route to host" in out
    assert "  allow your terminal (or IDE) in System Settings > Privacy & Security > Local Network" in out


def test_doctor_checks_address_and_network_for_a_closed_port(capsys):
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        closed = probe.getsockname()[1]
    code, out, _ = run_cli(capsys, "doctor", "--robot", f"127.0.0.1:{closed}")
    assert code == 3
    assert f"  127.0.0.1:{closed} refuses connections: nothing listens there" in out
    assert "  Check the address and Wi-Fi.\n  If you use a virtual lamp, make sure it is running." in out


def test_doctor_says_a_server_that_isnt_the_bridge(capsys):
    other = FakeBridge(fast=True, subprotocol=None)  # a WebSocket server, but not a Foxglove one
    try:
        code, out, _ = run_cli(capsys, "doctor", "--robot", f"127.0.0.1:{other.port}")
    finally:
        other.close()
    assert code == 3
    assert "  the bridge doesn't answer:" in out and "foxglove.websocket.v1" in out
    assert "  port 8765 must be the robot's bridge: pai mirror opens its page" in out


def test_doctor_without_a_lamp_says_lm_find(capsys, monkeypatch):
    monkeypatch.delenv("ROBOT", raising=False)
    code, out, _ = run_cli(capsys, "doctor")
    assert code == 2
    assert "  no robot given\n\nTry:\n  pai robots" in out


def test_doctor_compares_this_library_with_the_lamps_and_says_how_to_upgrade(capsys):
    # FT-5: the same install command kept an old copy. The robot's own version, from its serverInfo
    # or the wheel its bridge serves at /pip/, against this one.
    older = FakeBridge(fast=True, metadata={"lamp_library": "0.1.999"})
    try:
        code, out, _ = run_cli(capsys, "doctor", "--robot", f"127.0.0.1:{older.port}")
    finally:
        older.close()
    assert code == 1
    assert f"  physical-ai-sdk {pai.__version__} here is older than your robot's 0.1.999" in out
    assert "Try:\n  pip install physical-ai-sdk==0.1.999" in out
    page = '<a href="/pip/physical_ai_sdk-0.1.1-py3-none-any.whl#sha256=00">physical_ai_sdk-0.1.1-py3-none-any.whl</a>'
    serving = FakeBridge(fast=True, pip_page=page)
    try:
        code, out, _ = run_cli(capsys, "doctor", "--robot", f"127.0.0.1:{serving.port}")
    finally:
        serving.close()
    assert code == 0 and f"  physical-ai-sdk {pai.__version__} here is newer than your robot's 0.1.1: pai deploy takes it along" in out
    same = FakeBridge(fast=True, metadata={"lamp_library": pai.__version__})
    try:
        code, out, _ = run_cli(capsys, "doctor", "--robot", f"127.0.0.1:{same.port}")
    finally:
        same.close()
    assert code == 0 and f"  physical-ai-sdk {pai.__version__} here, as on your robot" in out


def test_doctor_says_how_the_lamp_stands(capsys, bridge, at):
    # FT-2: the stand left at 30% (and night-sleep) dropped every nod and move.
    FakeBody(bridge)
    bridge.add_topic("body/stand_asked", "pai_msgs/StandAsked", kept={"share": 30}, kind="latest")
    bridge.kept["body/joint_states"] = dict(STANDING, position=[0.0, 0.01, 0.0, 0.0, -0.2])  # shoulder by its fold
    code, out, _ = run_cli(capsys, "doctor", "--robot", at)
    assert code == 0 and out.splitlines()[-6:] == [
        "  your robot was asked to stand at 30% of its height: its moves play low, and it may drop some",
        "  ask it to stand up tall again, by voice",
        "  your robot is folded: it stands up for its first gesture or move, which takes a moment",
        "", "Explore topics and services:", "  pai ls",
    ]


def test_doctor_says_the_lamp_is_asleep_without_failing(capsys, bridge, at):
    # FT-2: at night the body dropped every nod and move, and pai doctor said "all good".
    FakeBody(bridge, asleep=True)
    code, out, _ = run_cli(capsys, "doctor", "--robot", at)
    assert code == 0
    assert out.splitlines()[-5:] == [
        "  the robot is asleep (night-sleep holds the body): it drops gestures and moves until it wakes",
        '  say "Hey Lamp" to wake it',
        "", "Explore topics and services:", "  pai ls",
    ]


def run_cli(capsys, *argv: str) -> tuple[int, str, str]:
    code = cli.main(list(argv))
    out, err = capsys.readouterr()
    return code, out, err


@pytest.fixture
def at(bridge):
    """--robot for the fake bridge."""
    return f"127.0.0.1:{bridge.port}"


def test_ls_lists_topics_with_their_types_and_services(capsys, at):
    code, out, _ = run_cli(capsys, "ls", "--robot", at)
    assert code == 0
    assert out.splitlines()[:4] == ["Listing topics and services... done", "", "Topics:", "  air/state          pai_msgs/AirState"]
    assert "\nServices:\n  body/mood\n  think/fast\n  voice/say\n" in out
    code, out, _ = run_cli(capsys, "--robot", at, "ls", "--topics", "--json")  # --robot before the command too
    assert code == 0 and {"topic": "room/presence", "type": "pai_msgs/RoomPresence"} in json.loads(out)
    code, out, _ = run_cli(capsys, "ls", "--services", "--robot", at)
    assert (code, out) == (0, "body/mood\nthink/fast\nvoice/say\n")


def test_echo_once_prints_the_kept_value_plainly_or_as_json(capsys, at, monkeypatch):
    assert run_cli(capsys, "echo", "room/presence", "--once", "--robot", at) == (0, "someone: true\nnobody_s: 0\nby: face\n---\n", "")
    monkeypatch.setenv("ROBOT", at)  # the robot from the environment, as the library takes it
    code, out, _ = run_cli(capsys, "echo", "room/presence", "--once", "--json")
    assert (code, json.loads(out)) == (0, PRESENCE)


def test_echo_ends_quietly_on_ctrl_c(capsys, at, monkeypatch):
    def interrupted(self):
        raise KeyboardInterrupt

    monkeypatch.setattr(pai.Listener, "__next__", interrupted)
    assert run_cli(capsys, "echo", "room/presence", "--robot", at) == (0, "", "")


def test_echo_once_never_waits_for_ever(capsys, at, monkeypatch):
    # The Reviewer's P2 on #9427 at f7dca162: --once on a topic that says nothing (no kept value
    # sent, as from an older bridge) waited for ever. It waits 5 s, then says so (exit 1).
    monkeypatch.setattr(cli, "_ONCE_WITHIN", 0.3)
    code, out, err = run_cli(capsys, "echo", "voice/heard", "--once", "--robot", at)
    assert (code, out, err) == (1, "", "pai: no message on voice/heard within 0.3 s\n")
    code, _, err = run_cli(capsys, "echo", "my/never", "--once", "--timeout", "0.2", "--robot", at)
    assert code == 1 and "no topic 'my/never'" in err


def test_echo_cuts_long_values_when_plain(capsys, bridge, at):
    bridge.add_topic("camera/jpeg", "foxglove.CompressedImage", kept={"format": "jpeg", "data": "x" * 30000}, kind="event")
    code, out, _ = run_cli(capsys, "echo", "camera/jpeg", "--once", "--robot", at)
    assert (code, out) == (0, "format: jpeg\ndata: <30000 characters>\n---\n")


def test_hz_says_how_often_a_topic_speaks(capsys, bridge, at):
    stop = threading.Event()

    sent: list[float] = []

    def joints():
        while not stop.wait(0.05):
            sent.append(time.monotonic())
            bridge.emit("body/joint_states", JOINTS)

    threading.Thread(target=joints, daemon=True).start()
    try:
        code, out, _ = run_cli(capsys, "hz", "body/joint_states", "--seconds", "1.5", "--robot", at)
    finally:
        stop.set()
    assert code == 0
    rate = float(out.splitlines()[0].split()[2])
    # Against what was sent: a shared runner wakes the sender late (8.3 a second for 20 asked).
    really = (len(sent) - 1) / (sent[-1] - sent[0])
    assert 0.6 * really <= rate <= 1.5 * really, (out, really)


def test_hz_counts_no_kept_value_and_says_nothing_until_it_has_a_rate(capsys, bridge, at, monkeypatch):
    # RD-7: keep the real bridge and its initial kept value. Only the CLI sees this clock:
    # a late first delivery on a busy runner can otherwise compress the next 400 ms interval.
    now = 0.0
    receive = pai.client.Listener.__next__
    ticks = iter((0.0, 0.8, 1.0, 1.2, 1.6, 2.0, 2.4))

    def deliver(listener):
        nonlocal now
        now = next(ticks)
        if now == 1.0:
            # One new message at the first report: no rate yet, but not silence either.
            raise cli.Timeout()
        if now > 0:
            bridge.emit("room/presence", PRESENCE)
        deadline = time.monotonic() + 3
        while True:
            try:
                return receive(listener)
            except cli.Timeout:
                if time.monotonic() >= deadline:
                    pytest.fail("bridge did not deliver room/presence")

    monkeypatch.setattr(cli, "time", SimpleNamespace(monotonic=lambda: now))
    monkeypatch.setattr(pai.client.Listener, "__next__", deliver)
    code, out, _ = run_cli(capsys, "hz", "room/presence", "--seconds", "2.3", "--robot", at)
    lines = out.splitlines()
    assert code == 0 and lines and "no new messages" not in out, out
    assert all(2.0 <= float(line.split()[2]) <= 3.0 for line in lines), out  # 2.5 a second


def test_echo_and_hz_wait_their_timeout_for_a_topic_to_come(capsys, bridge, at, monkeypatch):
    # RD-4: `pai echo rosdev/mirror --timeout 25` said "no topic" after 2.8 s; pai hz after 0.2 s.
    monkeypatch.setattr(pai.client, "_RESCAN_WAIT", 0.1)

    def comes_later(topic: str) -> None:
        def come() -> None:
            bridge.add_topic(topic, kind="event")
            bridge.wait_for(lambda: topic in bridge.subscribed())
            for _ in range(12):
                bridge.emit(topic, {"n": 1})
                time.sleep(0.1)

        threading.Timer(0.5, come).start()

    comes_later("my/late")
    assert run_cli(capsys, "echo", "my/late", "--once", "--timeout", "3", "--robot", at) == (0, "n: 1\n---\n", "")
    comes_later("my/late_too")
    code, out, _ = run_cli(capsys, "hz", "my/late_too", "--timeout", "3", "--seconds", "1.8", "--robot", at)
    assert code == 0 and "average rate" in out, out
    code, _, err = run_cli(capsys, "hz", "qq/zz", "--seconds", "0.3", "--robot", at)
    assert (code, err) == (1, "pai: no topic 'qq/zz' on this robot; pai ls --topics lists them\n")


def test_usage_errors_are_one_line_and_exit_2_before_anything_connects(capsys, monkeypatch):
    # RD-3: `pai move ... --step-ms 0` and `pai slow ''` crashed with a traceback, after connecting.
    monkeypatch.delenv("ROBOT", raising=False)  # no robot: each is said before connecting
    look_up = "[[0,0,0,0,0],[5,0,0,0,0],[0,0,0,0,0]]"
    for argv, said in (
        (["move", look_up, "--step-ms", "0"], "step_ms 0 is not from 40 to 1000"),
        (["move", look_up], "it lasts 1200 ms (3 frames, 600 ms apart), not 1500 to 10000"),
        (["move", "[[0,0,0,0,0],[5,0,0,0,0]]", "--step-ms", "750"], "a move begins and ends standing"),
        (["move", look_up, "--step-ms", "750", "--name", "Look Up"], "'Look Up' is not a move's name"),
        (["slow", ""], "a task is a sentence, such as \"Check tomorrow's weather\""),
        (["slow", "  "], "a task is a sentence"),
        (["fast", ""], 'a prompt is a sentence, such as "A warm one-line hello"'),
    ):
        code, out, err = run_cli(capsys, *argv)
        assert (code, out) == (2, ""), argv
        assert err == f"pai: {said}\n" or (err.startswith("pai: ") and said in err and err.count("\n") == 1), (argv, err)


def test_a_value_the_library_refuses_is_usage_not_a_traceback(capsys, bridge, at):
    # Any ValueError is a usage error: here a message JSON can't carry (NaN), refused unsent.
    code, out, err = run_cli(capsys, "pub", "my/hello", "NaN", "--robot", at)
    assert (code, out) == (2, "") and err.startswith("pai: the message must be JSON") and err.count("\n") == 1
    assert bridge.published == []


def test_a_timeout_or_seconds_not_above_0_is_usage(capsys):
    for argv in (["echo", "a/b", "--timeout", "0"], ["hz", "a/b", "--seconds", "-1"], ["call", "a/b", "--timeout", "nan"]):
        with pytest.raises(SystemExit) as raised:
            cli.main(argv)
        assert raised.value.code == 2
        assert "is not a number of seconds above 0" in capsys.readouterr().err


def test_pub_puts_a_message_on_the_bus_and_bad_json_is_usage(capsys, bridge, at):
    assert run_cli(capsys, "pub", "my/hello", '{"n": 1}', "--robot", at) == (0, "sent on my/hello\n", (
        "pai: my/hello is new: nobody listened to it yet, and one who does later won't get this message; "
        "--latest keeps it for them\n"))
    bridge.wait_for(lambda: bridge.published == [("my/hello", {"n": 1})])
    code, out, err = run_cli(capsys, "pub", "my/hello", "{n: 1}", "--robot", at)
    assert (code, out) == (2, "") and err.startswith("pai: the message is not JSON")


def test_call_prints_the_answer_and_says_what_failed(capsys, bridge, at):
    assert run_cli(capsys, "call", "voice/say", '{"text": "Hi"}', "--robot", at) == (0, "outcome: spoken\n", "")
    assert run_cli(capsys, "call", "voice/say", '{"text": "Hi"}', "--json", "--robot", at) == (0, '{"outcome": "spoken"}\n', "")
    assert bridge.calls == [("voice/say", {"text": "Hi"})] * 2

    def no_socket(request):
        raise RuntimeError("no such socket")

    bridge.add_service("lamp/socket", no_socket)
    code, _, err = run_cli(capsys, "call", "lamp/socket", '{"path": "/run/x.sock"}', "--robot", at)
    assert (code, err) == (1, "pai: lamp/socket failed: no such socket\n")
    code, _, err = run_cli(capsys, "call", "voice/sya", "--robot", at)
    assert code == 1 and "did you mean 'voice/say'" in err
    code, _, err = run_cli(capsys, "call", "voice/say", '"Hi"', "--robot", at)
    assert code == 2 and "a JSON object" in err


def test_fast_and_slow_think(capsys, bridge, at):
    assert run_cli(capsys, "fast", "A warm hello", "--robot", at) == (0, "This is a stand-in answer: no model runs on the simulated robot.\n", "")
    FakeAgent(bridge)
    code, out, _ = run_cli(capsys, "slow", "Check tomorrow's weather", "--robot", at)
    assert (code, out) == (0, f"queued\nstarting\nworking\nstep 1: call web_search\nstep 2: reply\n{ANSWER}\n")  # no note: it takes say


def test_slow_displays_agent_progress_words_and_keeps_them_in_json(capsys, bridge, at, monkeypatch):
    # Builder #4's #9464 (patch fourth-sdk-progress-display-1203): think slow's progress steps.
    agent = FakeAgent(bridge)
    monkeypatch.setattr(agent, "_step", lambda n, kind, tool="", **more: {
        "task": 42, "n": n, "run": 100, "kind": "progress", "tool": "",
        "about": f"Reading source {n}", "untrusted": True,
    })
    code, out, _ = run_cli(capsys, "slow", "Compare two sources", "--robot", at)
    assert code == 0
    assert "step 1: Reading source 1\nstep 2: Reading source 2\n" in out
    code, out, _ = run_cli(capsys, "slow", "Compare two sources", "--json", "--robot", at)
    assert code == 0
    steps = [row["step"] for line in out.splitlines() if "step" in (row := json.loads(line))]
    assert [step["about"] for step in steps] == ["Reading source 1", "Reading source 2"]
    assert all(step["untrusted"] for step in steps)


def test_slow_prints_an_agents_words_so_a_terminal_cant_act_on_them(capsys, bridge, at, monkeypatch):
    # "about" is the agent's own text: no escape sequence, carriage return or bidi override reaches
    # the terminal, and a long one is cut. --json keeps it whole (JSON escapes it).
    agent = FakeAgent(bridge)
    words = "\x1b[2J\x1b]0;owned\x07Reading\r\nthe \u202eweb\u202c " + "x" * 500
    monkeypatch.setattr(agent, "_step", lambda n, kind, tool="", **more: {
        "task": 42, "n": n, "run": 100, "kind": "progress", "tool": "", "about": words, "untrusted": True,
    })
    code, out, _ = run_cli(capsys, "slow", "Compare two sources", "--robot", at)
    stepped = [line for line in out.splitlines() if line.startswith("step ")]
    assert code == 0 and len(stepped) == 2
    assert stepped[0].startswith("step 1: [2J ]0;owned Reading the web xxx") and stepped[0].endswith("...")
    assert all(each.isprintable() and len(each) <= len("step 1: ") + 200 for each in stepped)
    assert not any(ch in out for ch in "\x1b\x07\r\u202e\u202c")
    code, out, _ = run_cli(capsys, "slow", "Compare two sources", "--json", "--robot", at)
    assert [json.loads(line)["step"]["about"] for line in out.splitlines() if '"step"' in line] == [words, words]


def test_slow_says_how_long_its_task_has_been_at_it(capsys, bridge, at, monkeypatch):
    # RD-8: a 168 s job said nothing until its answer. Each state as it comes, then every 10 s
    # (here 0.2 s) how long it has been at it.
    monkeypatch.setattr(pai.client, "_PROGRESS_EVERY", 0.2)
    FakeAgent(bridge, delay=0.7)
    code, out, _ = run_cli(capsys, "slow", "Check tomorrow's weather", "--robot", at)
    lines = out.splitlines()
    assert code == 0 and lines[:5] == ["queued", "starting", "working", "step 1: call web_search", "step 2: reply"]
    ticks = lines[5:-1]
    assert 2 <= len(ticks) <= 4 and all(re.fullmatch(r"working, \d+ s", tick) for tick in ticks), lines
    assert lines[-1] == ANSWER  # and no note: a robot that takes say says nothing it wasn't asked to
    code, out, _ = run_cli(capsys, "slow", "Check tomorrow's weather", "--json", "--robot", at)
    states = [json.loads(line)["state"] for line in out.splitlines() if '"state"' in line]
    assert states[:3] == ["queued", "starting", "working"]


def test_slow_says_a_failed_task_with_exit_1(capsys, bridge, at):
    FakeAgent(bridge, end="failed", error="not_sent")
    code, _, err = run_cli(capsys, "slow", "Check tomorrow's weather", "--robot", at)
    assert (code, err) == (1, "pai: the robot's agent failed on task 42: not_sent\n")


LOOK = "[[0,0,0,0,0],[3,0,15,0,0],[0,0,0,0,0],[3,0,-15,0,0],[0,0,0,0,0]]"


def test_move_sends_degrees_as_the_bodys_counts_and_says_it_played(capsys, bridge, at):
    body = FakeBody(bridge)
    code, out, err = run_cli(capsys, "move", LOOK, "--name", "look", "--robot", at)
    assert (code, out, err) == (0, "played look\n", "")
    frames = [[0, 0, 0, 0, 0], [-34, 0, 171, 0, 0], [0, 0, 0, 0, 0], [-34, 0, -171, 0, 0], [0, 0, 0, 0, 0]]
    assert body.asked == [{"move": {"name": "look", "step_ms": 600, "frames": frames}}]
    code, out, _ = run_cli(capsys, "move", LOOK, "--json", "--robot", at)
    assert (code, json.loads(out)) == (0, {"name": "move", "state": "over"})
    assert run_cli(capsys, "move", LOOK, "--no-wait", "--robot", at) == (0, "sent: true\n", "")


def test_move_says_when_the_body_dropped_it_and_why(capsys, bridge, at):
    # FT-2: at night the body took every move and dropped it 7 s later; pai said "sent: true".
    body = FakeBody(bridge, drop=True, asleep=True)
    code, out, err = run_cli(capsys, "move", LOOK, "--robot", at)
    assert (code, out) == (1, "")
    assert err == (
        "pai: the robot is asleep (night-sleep holds the body): it may drop move\n"
        "pai: the body dropped move: the robot is asleep (night-sleep holds the body)\n"
    )
    body.sleeps(False)
    body.why = "dropped: busy, conversation"
    code, _, err = run_cli(capsys, "move", LOOK, "--robot", at)
    assert (code, err) == (1, "pai: the body dropped move: busy, conversation\n")
    # #9484's body says a reason on every drop, whatever its switches: read first, and no guess.
    body.why, body.reason = None, "a hand holds it"
    code, _, err = run_cli(capsys, "move", LOOK, "--robot", at)
    assert (code, err) == (1, "pai: the body dropped move: a hand holds it\n")
    body.why = "dropped: busy, skill"  # under its arbitration, both: the reason read first
    body.reason = "busy, skill"
    code, _, err = run_cli(capsys, "move", LOOK, "--robot", at)
    assert (code, err) == (1, "pai: the body dropped move: busy, skill\n")
    body.why = body.reason = None  # a new name past the body's 64 is dropped so, on a body before #8999
    code, _, err = run_cli(capsys, "move", LOOK, "--robot", at)
    assert (code, err) == (1, (
        "pai: the body dropped move: the body gave no reason; maybe this name is new to it and it keeps 64 move names "
        "already, dropping each new one: if so, reuse a move's name, or restart the body (a restarted body starts "
        "folded, and stands for its first gesture)\n"
    ))
    body.why = 'dropped: move "move": 64 moves of other names were sent already, none of a new name until the body restarts'
    code, _, err = run_cli(capsys, "move", LOOK, "--robot", at)
    assert (code, err) == (1, (
        'pai: the body dropped move: move "move": 64 moves of other names were sent already, none of a new name until '
        "the body restarts: reuse a move's name, or restart the body (a restarted body starts folded, and stands for "
        "its first gesture)\n"
    ))
    body.silent = True
    code, _, err = run_cli(capsys, "move", LOOK, "--timeout", "0.3", "--robot", at)
    assert (code, err) == (1, "pai: the body said nothing of move within 0.3 s: it may not have played\n")


def test_move_says_a_joint_asked_past_its_reach(capsys, bridge, at):
    # FT-10: +12 degrees of the head's pitch said "over" and moved nothing. The body keeps each
    # joint to its reach (body/limits): pai says which frame asks more, and of which joint. (15 degrees
    # up, past the gaze's 13.2, is within the 200 counts a move may take the pitch: 20 a robot refuses.)
    FakeBody(bridge)
    code, out, err = run_cli(capsys, "move", "[[0,0,0,0,0],[15,5,15,0,0],[0,0,0,0,0]]", "--step-ms", "750", "--robot", at)
    assert (code, out) == (0, "played move, each joint as far as it reaches\n")
    assert err == (
        "pai: frame 1 asks head_pitch for 15.0° up, past its reach on this robot (1.3° down to 13.2° up from standing): "
        "it goes only as far as it reaches\n"
        "pai: frame 1 asks head_roll for +5.0°, past its reach on this robot (-0.1° to +0.1° from standing): "
        "it goes only as far as it reaches\n"
    )


def test_call_on_body_mood_says_whether_the_gesture_played(capsys, bridge, at):
    body = FakeBody(bridge)
    assert run_cli(capsys, "call", "body/mood", '{"gesture": "nod"}', "--robot", at) == (0, "sent: true\nplayed nod\n", "")
    code, out, _ = run_cli(capsys, "call", "body/mood", '{"gesture": "nod"}', "--json", "--robot", at)
    assert (code, [json.loads(line) for line in out.splitlines()]) == (0, [{"sent": True}, {"name": "nod", "state": "over"}])
    # A mood has no gesture to wait for; --no-wait sends a gesture without waiting.
    assert run_cli(capsys, "call", "body/mood", '{"mood": "listening", "level": 3}', "--robot", at) == (0, "sent: true\n", "")
    body.silent = True
    assert run_cli(capsys, "call", "body/mood", '{"gesture": "nod"}', "--no-wait", "--robot", at) == (0, "sent: true\n", "")


def test_a_bad_move_is_usage_before_anything_connects(capsys, monkeypatch):
    monkeypatch.delenv("ROBOT", raising=False)  # no robot is needed to say the frames are wrong
    code, _, err = run_cli(capsys, "move", "[[0,0,0,0]]")
    assert code == 2 and "frame 0 has 4 values, not 5" in err
    code, _, err = run_cli(capsys, "move", "nod")
    assert code == 2 and "the frames is not JSON" in err


def test_mirror_opens_the_lamps_page(capsys, at, monkeypatch):
    opened = []
    monkeypatch.setattr(cli.webbrowser, "open", opened.append)
    assert run_cli(capsys, "mirror", "--robot", at) == (0, f"http://{at}/\n", "")
    assert opened == [f"http://{at}/"]
    # RD-7: a script (--json), or a terminal with no browser (--no-open), gets the address alone.
    assert run_cli(capsys, "mirror", "--json", "--robot", at) == (0, json.dumps({"mirror": f"http://{at}/"}) + "\n", "")
    assert run_cli(capsys, "mirror", "--no-open", "--robot", at) == (0, f"http://{at}/\n", "")
    assert opened == [f"http://{at}/"]


def test_cant_connect_is_exit_3_and_no_lamp_is_usage(capsys, monkeypatch):
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        closed = probe.getsockname()[1]
    code, out, err = run_cli(capsys, "ls", "--robot", f"127.0.0.1:{closed}")
    assert (code, out) == (3, "") and err.startswith("Listing topics and services... failed\n\n  Could not reach your robot.")
    assert err.endswith(f"\n\nTry:\n  pai doctor 127.0.0.1:{closed}\n")
    # Mirror's page all the same, with why Python couldn't reach it (the Mac 3 tester, 3 Dec).
    assert run_cli(capsys, "mirror", "--no-open", "--robot", f"127.0.0.1:{closed}") == (0, f"http://127.0.0.1:{closed}/\n", (
        f"Connecting to your robot... failed\n\n  Could not reach 127.0.0.1:{closed} from this terminal.\n  Your browser may still connect.\n"
        f"\nTry:\n  pai doctor 127.0.0.1:{closed}\n"
    ))
    monkeypatch.delenv("ROBOT", raising=False)
    code, _, err = run_cli(capsys, "ls")
    assert code == 2 and err == "Listing topics and services... failed\n\n  No robot selected.\n\nTry:\n  pai sim --background\n"
    # RD-7: a --robot that is no address is usage (2), not "can't connect" (3).
    for wrong in ("host:port:x", "lamp-1a2b:http", "[::1]:x", "lamp 1a2b"):
        code, out, err = run_cli(capsys, "ls", "--robot", wrong)
        assert (code, out) == (2, "") and err == f"Listing topics and services... failed\n\n  {wrong!r} is not a robot's address: use a name or an IP, with :port if it has its own\n\nTry:\n  pai robots\n"


def test_with_json_a_failure_is_json_too(capsys, bridge, at):
    # RD-7: with --json, failures were plain text on stderr only: a script got no JSON error.
    code, out, err = run_cli(capsys, "call", "voice/sya", "--json", "--robot", at)
    said = "no service 'voice/sya' on this robot; did you mean 'voice/say'?"
    assert (code, json.loads(out), err) == (1, {"error": said, "exit": 1}, f"pai: {said}\n")
    code, out, _ = run_cli(capsys, "ls", "--json", "--robot", "host:port:x")
    assert code == 2 and json.loads(out)["exit"] == 2


def test_a_command_line_argparse_refuses_is_exit_2(capsys):
    with pytest.raises(SystemExit) as raised:
        cli.main(["topic", "list"])  # no such command: it's `pai ls`
    assert raised.value.code == 2
    with pytest.raises(SystemExit) as raised:
        cli.main(["ls", "--topics", "--services"])
    assert raised.value.code == 2


def test_find_resolves_the_name_from_the_label_and_tries_its_port(capsys, monkeypatch):
    # The robot announces no service yet (coordinator, 2 Dec): pai find takes the name on its label.
    resolve, connect = cli.socket.getaddrinfo, cli.socket.create_connection

    def getaddrinfo(host, port, *args, **kwargs):
        if host == "lamp-1a2b.local":
            return [(socket.AF_INET, socket.SOCK_STREAM, 6, "", ("192.168.1.42", port))]
        if host == "lamp-0000.local":
            raise socket.gaierror(8, "nodename nor servname provided, or not known")
        return resolve(host, port, *args, **kwargs)

    class Reached:
        def close(self) -> None:
            pass

    def create_connection(address, *args, **kwargs):
        if address == ("192.168.1.42", 8765):
            return Reached()
        return connect(address, *args, **kwargs)

    monkeypatch.setattr(cli.socket, "getaddrinfo", getaddrinfo)
    monkeypatch.setattr(cli.socket, "create_connection", create_connection)
    monkeypatch.delenv("ROBOT", raising=False)
    assert run_cli(capsys, "find", "lamp-1a2b") == (0, "lamp-1a2b.local  192.168.1.42\n", "")
    code, out, _ = run_cli(capsys, "find", "lamp-1a2b.local", "--json")
    assert (code, json.loads(out)) == (0, [{"name": "lamp-1a2b.local", "address": "192.168.1.42", "port": 8765}])
    monkeypatch.setenv("ROBOT", "lamp-1a2b.local")  # with no name, the robot pai talks to
    assert run_cli(capsys, "find") == (0, "lamp-1a2b.local  192.168.1.42\n", "")
    code, out, err = run_cli(capsys, "find", "lamp-0000")
    assert (code, out) == (3, "")
    assert err.startswith("pai: lamp-0000.local doesn't resolve ([Errno 8] nodename nor servname provided, or not known)\n      fix: check the name on the robot's label")


def test_find_with_no_name_says_where_the_name_is(capsys, monkeypatch):
    monkeypatch.delenv("ROBOT", raising=False)
    monkeypatch.setattr(cli, "_cached_lamps", lambda: [])
    code, out, err = run_cli(capsys, "find")
    assert (code, out) == (1, "")
    assert err == "pai: Use the name on your robot's label or run pai robots. Try: pai doctor --robot lamp-xxxx.local\n"


def test_find_on_a_mac_shows_the_systems_own_error_and_the_local_network_fix(capsys, monkeypatch):
    # FT-9: pai find hid macOS's "No route to host" and said "no robot answered" in 0.2 s.
    def no_route(*args, **kwargs):
        raise OSError(errno.EHOSTUNREACH, "No route to host")

    monkeypatch.setattr(cli.socket, "create_connection", no_route)
    monkeypatch.setattr(cli, "_on_macos", lambda: True)
    code, out, err = run_cli(capsys, "find", "127.0.0.1")
    assert (code, out) == (3, "")
    assert err == (  # an address said once (the Mac 3 tester: "192.0.2.10 is 192.0.2.10")
        "pai: 127.0.0.1:8765 is out of reach: No route to host\n"
        "      fix: allow your terminal (or IDE) in System Settings > Privacy & Security > Local Network, then quit the "
        "app and open it again; a new tab or window isn't enough\n"
    )


def test_find_reads_lamp_names_from_avahis_cache(monkeypatch):
    listed = (
        "+;wlan0;IPv4;lamp-dbda;_ssh._tcp;local\n"
        "+;wlan0;IPv4;Living room speaker;_airplay._tcp;local\n"
        "+;eth0;IPv6;LAMP-06C1;_autonomous._tcp;local\n"
    )
    monkeypatch.setattr(cli.shutil, "which", lambda name: "/usr/bin/avahi-browse")
    monkeypatch.setattr(cli.subprocess, "run", lambda *args, **kwargs: subprocess.CompletedProcess(args, 0, listed, ""))
    assert cli._cached_lamps() == ["lamp-06c1.local", "lamp-dbda.local"]
    monkeypatch.setattr(cli.shutil, "which", lambda name: None)
    assert cli._cached_lamps() == []


def test_call_prints_a_whole_answer_each_item_a_line(capsys, bridge, at):
    # RD-2: pai call cut any list past 160 characters to a count, so `tools: <18 values>`.
    tools = [{"name": f"tool_{n}", "description": "Look a thing up on the web, and say what it found."} for n in range(18)]
    bridge.add_service("actions/tools", lambda request: {"tools": tools, "count": 18, "tags": ["web", "home"]})
    code, out, _ = run_cli(capsys, "call", "actions/tools", "--robot", at)
    lines = out.splitlines()
    assert code == 0 and lines[:4] == [
        "tools:",
        "  - name: tool_0",
        "    description: Look a thing up on the web, and say what it found.",
        "  - name: tool_1",
    ]
    assert lines[-2:] == ["count: 18", 'tags: ["web", "home"]'] and len(lines) == 1 + 2 * 18 + 2
    # Only a very long text, an image's base64, is said by its length.
    bridge.add_service("eyes/who", lambda request: {"image": "x" * 50_000, "note": "y" * 500})
    code, out, _ = run_cli(capsys, "call", "eyes/who", "--robot", at)
    assert (code, out) == (0, "image: <50000 characters>\nnote: " + "y" * 500 + "\n")


def test_a_stream_reconnects_when_the_bridge_restarts(capsys, bridge, at, monkeypatch):
    # A developer's run (2 Dec): a bridge restart ended every pai stream with exit 3; only
    # Mirror came back. pai echo (and hz, logs -f) connect again, and listen on.
    monkeypatch.setattr(cli, "_BACKOFF", (0.05, 0.1))

    def restart() -> None:
        bridge.wait_for(lambda: bridge.subscribed() == ["voice/heard"])
        bridge.emit("voice/heard", {"text": "one"})
        time.sleep(0.2)
        bridge.drop_clients()  # the bridge goes, and is back at once
        bridge.wait_for(lambda: bridge.subscribed() == [])
        bridge.wait_for(lambda: bridge.subscribed() == ["voice/heard"], timeout=5)
        bridge.emit("voice/heard", {"text": "two"})

    threading.Thread(target=restart, daemon=True).start()
    code, out, err = run_cli(capsys, "echo", "voice/heard", "--timeout", "1.5", "--robot", at)
    assert out == "text: one\n---\ntext: two\n---\n"
    lines = err.splitlines()
    assert lines[0].endswith("; reconnecting") and lines[1] == f"pai: reconnected to ws://{at}"
    assert (code, lines[2:]) == (1, ["pai: no message on voice/heard within 1.5 s"])  # then quiet: its own timeout


def test_a_stream_keeps_its_own_bounds_when_the_bridge_is_gone(capsys, monkeypatch):
    # The Reviewer's P2 on #9427 at b95db25c63: hz --seconds, logs --seconds and echo --once
    # --timeout reconnected for ever once the bridge had gone. Past their bounds, they fail as the
    # loss did (exit 3).
    monkeypatch.setattr(cli, "_BACKOFF", (0.05,))
    for argv in (
        ["hz", "voice/heard", "--seconds", "0.6"],
        ["logs", "nudge", "--seconds", "0.6"],
        ["echo", "voice/heard", "--once", "--timeout", "0.6"],
        ["echo", "voice/heard", "--timeout", "0.4"],  # each message's wait, a reconnect's too
    ):
        gone = lamp_bridge(fast=True)
        apps = FakeApps(gone)
        apps.apps["nudge"] = {"name": "nudge", "state": "running", "pid": 4242, "started": 1.0, "restarts": 0, "last_exit": None}
        apps.files["nudge"], apps.kept["nudge"] = {}, []
        gone.add_topic("apps/nudge/log", "json", kind="event")
        at = f"127.0.0.1:{gone.port}"
        threading.Timer(0.2, gone.close).start()  # it goes, and doesn't come back
        ended: list[tuple[int, str, str]] = []
        started = time.monotonic()
        running = threading.Thread(target=lambda: ended.append(run_cli(capsys, *argv, "--robot", at)), daemon=True)
        running.start()
        running.join(3)
        assert ended, f"pai {' '.join(argv)} went on past its bounds"
        code, _, err = ended[0]
        assert code == 3 and "reconnecting" in err and time.monotonic() - started < 1.5 + STALL, (argv, err)


def test_lm_logs_says_every_line_once_and_only_a_reconnects_overlap_is_left_out(capsys, bridge, at, monkeypatch):
    # The Reviewer's P2 at b95db25c63: a line whose time was the same as, or earlier than, the
    # last one said was left out, reconnect or not; and every time was kept for ever.
    apps = FakeApps(bridge)
    apps.apps["nudge"] = {"name": "nudge", "state": "running", "pid": 4242, "started": 1.0, "restarts": 0, "last_exit": None}
    apps.files["nudge"] = {}
    apps.kept["nudge"] = [
        {"line": "one", "stream": "stdout", "ts": 100.0},
        {"line": "two, at the same time", "stream": "stdout", "ts": 100.0},
        {"line": "three, as the clock stepped back", "stream": "stderr", "ts": 99.5},
    ]
    code, out, _ = run_cli(capsys, "logs", "nudge", "--robot", at)
    assert (code, out) == (0, "one\ntwo, at the same time\n[stderr] three, as the clock stepped back\n")
    # Following, the bridge restarts: its kept lines come again, and only those already said are left out.
    bridge.add_topic("apps/nudge/log", "json", kind="event")
    monkeypatch.setattr(cli, "_BACKOFF", (0.05,))

    def restart() -> None:
        bridge.wait_for(lambda: "apps/nudge/log" in bridge.subscribed())
        apps.say("nudge", "four")
        time.sleep(0.2)
        bridge.drop_clients()
        apps.say("nudge", "five, said while pai was away")
        bridge.wait_for(lambda: bridge.subscribed() == [])
        bridge.wait_for(lambda: "apps/nudge/log" in bridge.subscribed(), timeout=5)
        apps.say("nudge", "six")

    threading.Thread(target=restart, daemon=True).start()
    code, out, err = run_cli(capsys, "logs", "nudge", "--seconds", "1.5", "--robot", at)
    assert code == 0 and "reconnected" in err
    assert out.splitlines() == [
        "one", "two, at the same time", "[stderr] three, as the clock stepped back",
        "four", "five, said while pai was away", "six",
    ]
    assert cli._SAID_LINES == 256  # what it keeps to tell an overlap: bounded


def test_lm_move_says_who_asks(capsys, bridge, at):
    # TEAM-12: --priority and --source, as the body reads them; another priority is usage.
    body = FakeBody(bridge)
    code, out, _ = run_cli(capsys, "move", LOOK, "--priority", "skill", "--source", "skill:showcase", "--robot", at)
    assert (code, out) == (0, "played move\n")
    assert (body.asked[-1]["priority"], body.asked[-1]["source"]) == ("skill", "skill:showcase")
    with pytest.raises(SystemExit) as raised:
        cli.main(["move", LOOK, "--priority", "boss", "--robot", at])
    assert raised.value.code == 2 and "invalid choice: 'boss'" in capsys.readouterr().err
    code, _, err = run_cli(capsys, "move", LOOK, "--source", "", "--robot", at)
    assert code == 2 and "a source names who asks" in err


def test_find_and_doctor_try_every_address_a_name_has(capsys, bridge, monkeypatch):
    # The second reader's P2: a dual-stack name (a .local name on a Mac), its IPv6 address dead and
    # its IPv4 one the bridge: pai ls connected, while find and doctor took the first address alone
    # and said "the bridge is off".
    resolve = cli.socket.getaddrinfo

    def both(host, port, *args, **kwargs):
        if host == "lamp-1a2b.local":
            return [
                (socket.AF_INET6, socket.SOCK_STREAM, 6, "", ("::1", port, 0, 0)),
                (socket.AF_INET, socket.SOCK_STREAM, 6, "", ("127.0.0.1", port)),
            ]
        return resolve(host, port, *args, **kwargs)

    monkeypatch.setattr(cli.socket, "getaddrinfo", both)
    at = f"lamp-1a2b.local:{bridge.port}"
    code, out, _ = run_cli(capsys, "find", at, "--json")
    assert (code, json.loads(out)) == (0, [{"name": "lamp-1a2b.local", "address": "127.0.0.1", "port": bridge.port}])
    code, out, _ = run_cli(capsys, "doctor", "--robot", at)
    assert code == 0
    assert f"  lamp-1a2b.local is ::1 or 127.0.0.1\n  127.0.0.1:{bridge.port} takes connections\n" in out


def test_ctrl_c_before_a_one_shot_command_finished_is_never_success(capsys, bridge, at, monkeypatch):
    # The second reader's P2: Ctrl-C as pai call waited for its answer exited 0, so a script went on
    # as though it was done. A stream (echo, hz, logs -f) still ends that way quietly.
    def interrupted(self, *args, **kwargs):
        raise KeyboardInterrupt

    FakeBody(bridge)
    monkeypatch.setattr(pai.Lamp, "_ask", interrupted)
    code, out, err = run_cli(capsys, "call", "voice/say", '{"text": "Hi"}', "--robot", at)
    assert (code, out) == (130, "")
    assert err == "pai: interrupted before it finished: what was already sent may still be done on the robot; check the robot's state before trying again\n"
    code, out, _ = run_cli(capsys, "move", LOOK, "--json", "--robot", at)
    assert code == 130 and json.loads(out)["exit"] == 130
    monkeypatch.setattr(pai.Listener, "__next__", interrupted)
    assert run_cli(capsys, "echo", "room/presence", "--robot", at) == (0, "", "")
    # echo --once waits for one message: stopped before it came, it didn't finish (the RC1
    # developer's run: it exited 0).
    code, out, err = run_cli(capsys, "echo", "room/presence", "--once", "--robot", at)
    assert (code, out) == (130, "") and err.startswith("pai: interrupted before a message arrived")


def test_with_json_anywhere_a_command_line_argparse_refuses_is_json_too(capsys):
    # The second reader's P2: missing arguments, flags that exclude each other, NaN seconds and an
    # unknown command printed nothing on stdout with --json.
    for argv in (
        ["--json", "call"],
        ["ls", "--json", "--topics", "--services"],
        ["hz", "body/joint_states", "--json", "--seconds", "NaN"],
        ["--json", "no-such-command"],
    ):
        with pytest.raises(SystemExit) as raised:
            cli.main(argv)
        out, err = capsys.readouterr()
        assert raised.value.code == 2, argv
        said = json.loads(out)
        assert said["exit"] == 2 and said["error"] and said["error"] in err, (argv, out, err)
    with pytest.raises(SystemExit):
        cli.main(["call"])  # without --json, stdout stays empty
    assert capsys.readouterr().out == ""


def test_lm_fast_answers_as_the_lamp_unless_no_persona(capsys, bridge, at):
    assert run_cli(capsys, "fast", "A warm hello", "--robot", at) == (0, "This is a stand-in answer: no model runs on the simulated robot.\n", "")
    assert bridge.calls[-1] == ("think/fast", {"prompt": "A warm hello"})
    assert run_cli(capsys, "fast", "Label: tea", "--no-persona", "--system", "One word.", "--robot", at)[0] == 0
    assert bridge.calls[-1] == ("think/fast", {"prompt": "Label: tea", "system": "One word.", "persona": False})


def test_lm_call_voice_say_waits_past_the_voices_own_expiry(capsys, bridge, at, monkeypatch):
    # The kit reader's P2: pai call voice/say gave up at 30 s, the bridge's own expiry of a line.
    waited: list[object] = []
    call = pai.Lamp.call

    def recorded(self, service, request=None, *, timeout=30.0):
        waited.append((service, timeout))
        return call(self, service, request, timeout=timeout)

    monkeypatch.setattr(pai.Lamp, "call", recorded)
    assert run_cli(capsys, "call", "voice/say", '{"text": "Hi"}', "--robot", at)[0] == 0
    assert run_cli(capsys, "call", "body/mood", '{"mood": "calm"}', "--robot", at)[0] == 0
    assert run_cli(capsys, "call", "voice/say", '{"text": "Hi"}', "--timeout", "5", "--robot", at)[0] == 0
    assert waited == [("voice/say", 35.0), ("body/mood", 30.0), ("voice/say", 5.0)]


def a_lamp_that_answers_a_only(monkeypatch, slow: float = 0.0) -> None:
    """lamp-1a2b.local is 127.0.0.1 to mDNS's A question (after ``slow`` s); the AAAA question waits
    1 s, as a robot that never answers it makes a Mac wait 5 s."""
    resolve = socket.getaddrinfo

    def lookup(host, port, family=0, type=0, *args, **kwargs):
        if host == "lamp-1a2b.local":
            time.sleep(slow if family == socket.AF_INET else 1.0)
            return [(socket.AF_INET, socket.SOCK_STREAM, 6, "", ("127.0.0.1", port))]
        return resolve(host, port, family, type, *args, **kwargs)

    monkeypatch.setattr(socket, "getaddrinfo", lookup)


def test_mirror_opens_a_local_lamp_by_its_address(capsys, bridge, monkeypatch):
    # The laptop run: Chrome found no lamp-dbda.local (NXDOMAIN) where the same page by IP worked.
    a_lamp_that_answers_a_only(monkeypatch)
    started = time.monotonic()
    code, out, _ = run_cli(capsys, "mirror", "--no-open", "--robot", f"lamp-1a2b.local:{bridge.port}")
    assert (code, out) == (0, f"http://127.0.0.1:{bridge.port}/\n")
    assert time.monotonic() - started < 0.8 + STALL  # IPv4 asked for first, alone


def test_doctor_says_to_use_the_address_when_the_name_is_slow_to_look_up(capsys, bridge, monkeypatch):
    a_lamp_that_answers_a_only(monkeypatch, slow=1.1)
    code, out, _ = run_cli(capsys, "doctor", "--robot", f"lamp-1a2b.local:{bridge.port}")
    assert code == 0
    # The 1.1 s is the least it takes; a busy runner adds to it.
    assert re.search(r"  lamp-1a2b\.local is 127\.0\.0\.1, but looking it up took 1\.[1-9] s\n", out), out
    assert f"  export ROBOT=127.0.0.1:{bridge.port}, and open Mirror at http://127.0.0.1:{bridge.port}/\n" in out


def test_doctor_notes_a_development_robot_without_a_missing_install(capsys):
    # A development robot carries main's library, numbered for the next release (0.1.999rc1.dev0):
    # PyPI has no such build, so doctor notes it and doesn't fail on an install line that can't work.
    dev = FakeBridge(fast=True, metadata={"lamp_library": "0.1.999rc1.dev0"})
    try:
        code, out, _ = run_cli(capsys, "doctor", "--robot", f"127.0.0.1:{dev.port}")
    finally:
        dev.close()
    assert code == 0, out
    assert f"your robot carries a development build of physical-ai-sdk, 0.1.999rc1.dev0, newer than {pai.__version__} here" in out
    assert "pip install physical-ai-sdk==0.1.999rc1.dev0" not in out


def test_versions_order_as_pep_440_with_development_builds_first():
    order = ["0.1.113rc8", "0.1.113rc9.dev0", "0.1.113rc9.dev1", "0.1.113rc9", "0.1.113", "0.1.114.dev0", "0.1.114rc1"]
    for older, newer in zip(order, order[1:]):
        assert pai.client._older(older, newer) and not pai.client._older(newer, older), (older, newer)
    assert not pai.client._older("0.1.113rc9.dev0", "0.1.113rc9.dev0")

def test_doctor_reads_the_library_version_the_bridge_says(capsys):
    # The Reviewer-lead's P3 (#9468): the bridge's serverInfo metadata says "library" and
    # "library_version" (sdk/bridge/src/version.rs, and GET /version), not "lamp_library".
    said = {"bus_root": "/run/lampos-bus", "bridge_version": "0.1.0", "bridge_commit": "5b0fcfe07b",
            "library": "physical-ai-sdk", "library_version": "0.1.999"}
    older = FakeBridge(fast=True, metadata=said)
    try:
        code, out, _ = run_cli(capsys, "doctor", "--robot", f"127.0.0.1:{older.port}")
    finally:
        older.close()
    assert code == 1 and f"  physical-ai-sdk {pai.__version__} here is older than your robot's 0.1.999" in out
    same = FakeBridge(fast=True, metadata=dict(said, library_version=pai.__version__))
    try:
        code, out, _ = run_cli(capsys, "doctor", "--robot", f"127.0.0.1:{same.port}")
    finally:
        same.close()
    assert code == 0 and f"  physical-ai-sdk {pai.__version__} here, as on your robot" in out


def test_find_doctor_and_mirror_fall_back_to_ipv6_when_every_ipv4_address_fails(capsys, monkeypatch):
    # The Reviewer's P2 on #9468 at 9b1a604d37: IPv4 first, but a stale A record (nothing there)
    # and a live IPv6 address: find, doctor and mirror stopped at the A record and exited 3. They
    # try every address when the IPv4 ones fail, as connecting does. A real bridge on ::1.
    try:
        bridge6 = FakeBridge(fast=True, host="::1")
    except OSError:
        pytest.skip("no IPv6 loopback here")
    resolve = cli.socket.getaddrinfo

    def stale_a_live_aaaa(host, port, family=0, type=0, *args, **kwargs):
        if host == "lamp-1a2b.local":
            a = (socket.AF_INET, socket.SOCK_STREAM, 6, "", ("127.0.0.1", port))  # nothing listens there
            aaaa = (socket.AF_INET6, socket.SOCK_STREAM, 6, "", ("::1", port, 0, 0))
            return [a] if family == socket.AF_INET else [a, aaaa]
        return resolve(host, port, family, type, *args, **kwargs)

    monkeypatch.setattr(cli.socket, "getaddrinfo", stale_a_live_aaaa)
    at = f"lamp-1a2b.local:{bridge6.port}"
    try:
        code, out, _ = run_cli(capsys, "find", at, "--json")
        assert (code, json.loads(out)) == (0, [{"name": "lamp-1a2b.local", "address": "::1", "port": bridge6.port}])
        code, out, _ = run_cli(capsys, "doctor", "--robot", at)
        assert code == 0 and f"  [::1]:{bridge6.port} takes connections" in out, out
        assert run_cli(capsys, "mirror", "--no-open", "--robot", at) == (0, f"http://[::1]:{bridge6.port}/\n", "")
    finally:
        bridge6.close()


def test_find_starts_no_fallback_lookup_once_its_time_is_spent(capsys, monkeypatch):
    # The Reviewer's P2 at 14a1f20240: pai find --seconds 0.08 took 0.295 s (0.094 s on 0.1.25),
    # its fallback lookup started after the time was spent.
    from test_client import the_budget_spent_on_ipv4

    families = the_budget_spent_on_ipv4(monkeypatch)
    started = time.monotonic()
    code, out, err = run_cli(capsys, "find", "lamp-1a2b.local", "--seconds", "0.08")
    assert (code, out) == (3, "") and "10.9.9.1:8765 doesn't answer within 0.08 s" in err
    assert time.monotonic() - started < 0.16 + STALL and families == [socket.AF_INET]


UNKNOWN = "[Errno 8] nodename nor servname provided, or not known"


def unanswered_after(seconds: float):
    """A name nobody answers, as a Mac's lookup fails one: after a while (about 5 s there)."""

    def lookup(host, *args, **kwargs):
        time.sleep(seconds)
        raise socket.gaierror(8, "nodename nor servname provided, or not known")

    return lookup


def found_after(seconds: float, tried: list):
    """A name found only after a while, and every connection recorded (none should be made)."""

    def lookup(host, port, *args, **kwargs):
        time.sleep(seconds)
        return [(socket.AF_INET, socket.SOCK_STREAM, 6, "", ("10.9.9.1", port))]

    def connect(address, *args, **kwargs):
        tried.append(address)
        raise TimeoutError("timed out")

    return lookup, connect


def test_doctor_says_a_name_doesnt_resolve_though_its_lookup_took_all_the_time(capsys, monkeypatch):
    # The second reader's P2 on #9468 at 0f3be47d99, its probe: the A lookup fails after 3.2 s,
    # past doctor's 3 s; its error was dropped, and doctor said "doesn't answer within 3 s", with
    # "check that the robot is on", where the name was the trouble.
    monkeypatch.setattr(cli.socket, "getaddrinfo", unanswered_after(3.2))
    code, out, _ = run_cli(capsys, "doctor", "--robot", "lamp-zzzz.local")
    assert code == 3
    assert f"  lamp-zzzz.local doesn't resolve ({UNKNOWN})\n  check the name on the robot's label" in out
    assert "doesn't answer" not in out


def test_find_and_mirror_say_a_name_doesnt_resolve_though_its_lookup_took_all_the_time(capsys, monkeypatch):
    monkeypatch.setattr(cli.socket, "getaddrinfo", unanswered_after(0.15))
    code, out, err = run_cli(capsys, "find", "lamp-zzzz", "--seconds", "0.1")
    assert (code, out) == (3, "")
    assert err.startswith(f"pai: lamp-zzzz.local doesn't resolve ({UNKNOWN})\n      fix: check the name on the robot's label")
    monkeypatch.setattr(cli, "_TRY_SECONDS", 0.1)
    code, out, err = run_cli(capsys, "mirror", "--no-open", "--robot", "lamp-zzzz.local")
    assert (code, out, err) == (3, "", f"Opening Mirror... failed\n\n  can't find the robot lamp-zzzz.local: it doesn't resolve ({UNKNOWN})\n\nTry:\n  pai doctor lamp-zzzz.local\n")


def test_an_address_found_once_the_time_is_spent_is_said_never_tried(capsys, monkeypatch):
    # The reader's second case: an A lookup answering only after the time was said as
    # "10.9.9.1:8765 doesn't answer", an address never tried. Said as it is, with the address.
    tried: list = []
    lookup, connect = found_after(0.15, tried)
    monkeypatch.setattr(cli.socket, "getaddrinfo", lookup)
    monkeypatch.setattr(cli.socket, "create_connection", connect)
    slow = r"lamp-1a2b\.local is 10\.9\.9\.1, but looking it up took 0\.\d s, all of the 0\.1 s given, so it wasn't tried"
    fix = r"use its address, which needs no lookup: --robot 10\.9\.9\.1, or export ROBOT=10\.9\.9\.1"
    code, out, err = run_cli(capsys, "find", "lamp-1a2b", "--seconds", "0.1")
    assert (code, out) == (3, "") and re.fullmatch(f"pai: {slow}\n      fix: {fix}\n", err), err
    monkeypatch.setattr(cli, "_TRY_SECONDS", 0.1)
    code, out, _ = run_cli(capsys, "doctor", "--robot", "lamp-1a2b.local")
    assert code == 3 and re.search(f"  {slow}\n  {fix}\n", out), out
    code, out, err = run_cli(capsys, "mirror", "--no-open", "--robot", "lamp-1a2b.local")  # the name resolves: its page
    assert (code, out) == (0, "http://10.9.9.1:8765/\n") and re.fullmatch(f"Connecting to your robot... failed\n\n  {slow}\n  {fix}\n\nTry:\n  pai doctor lamp-1a2b.local:8765\n", err), err
    assert tried == []  # nothing was asked of the robot


def test_mirror_writes_an_ipv6_zone_as_a_browser_takes_it(capsys, monkeypatch):
    # The reader's P3 on #9468: a link-local fallback printed http://[fe80::…%en0]:8765/, whose
    # bare % no browser takes; RFC 6874 writes it %25.
    def lookup(host, port, family=0, *args, **kwargs):
        return [(socket.AF_INET6, socket.SOCK_STREAM, 6, "", ("fe80::1%en0", port, 0, 4))]

    monkeypatch.setattr(cli.socket, "getaddrinfo", lookup)
    monkeypatch.setattr(cli.socket, "create_connection", lambda *args, **kwargs: socket.socket())
    assert run_cli(capsys, "mirror", "--no-open", "--robot", "lamp-1a2b.local") == (0, "http://[fe80::1%25en0]:8765/\n", "")


def test_lm_await_body_and_find_seconds_say_what_they_do():
    # The reader's P3s on #9468: _await_body's docstring sat below a statement, and find's
    # --seconds help still said it was each robot's port's time.
    assert cli._await_body.__doc__ and cli._await_body.__doc__.startswith("Ask the body for a gesture or a move")
    find = cli._parser()._subparsers._group_actions[0].choices["find"]
    seconds = next(action for action in find._actions if "--seconds" in action.option_strings)
    assert seconds.help == "the time for each robot, its name's lookups and every address all told (default 3)"


def test_lm_logs_follow_ends_after_its_seconds(capsys, bridge, at):
    # The team's run: pai logs NAME -f --seconds 70 never ended; --seconds bounds -f.
    apps = FakeApps(bridge)
    apps.apps["nudge"] = {"name": "nudge", "state": "running", "pid": 4242, "started": 1.0, "restarts": 0, "last_exit": None}
    apps.files["nudge"], apps.kept["nudge"] = {}, [{"line": "hi", "stream": "stdout", "ts": 1.0}]
    bridge.add_topic("apps/nudge/log", "json", kind="event")
    ended: list[tuple[int, str, str]] = []
    started = time.monotonic()
    running = threading.Thread(target=lambda: ended.append(run_cli(capsys, "logs", "nudge", "-f", "--seconds", "0.5", "--robot", at)), daemon=True)
    running.start()
    running.join(5)
    assert ended and ended[0][:2] == (0, "hi\n") and time.monotonic() - started < 2 + STALL


def test_lm_move_says_plainly_played_when_no_joint_was_driven_past_its_reach(capsys, bridge, at):
    # The team's run: "played move, each joint as far as it reaches" for a 3° move, after a warning
    # about the head's rest pose.
    FakeBody(bridge)
    bridge.kept["body/joint_states"] = dict(STANDING, position=[-0.0138, 0.7731, 0.6765, -0.0092, -0.5384])
    assert run_cli(capsys, "move", LOOK, "--robot", at) == (0, "played move\n", "")


def test_lm_version_says_the_librarys(capsys):
    with pytest.raises(SystemExit) as ended:
        cli.main(["--version"])
    assert ended.value.code == 0 and capsys.readouterr().out == f"pai {pai.__version__} (physical-ai-sdk)\n"



def test_json_is_json_lines_version_and_a_failed_find_too(capsys, monkeypatch):
    # The RC1 developer's run: --json --version printed text, and a failed --json find printed [].
    assert run_cli(capsys, "--json", "--version") == (0, json.dumps({"pai": pai.__version__, "distribution": "physical-ai-sdk"}) + "\n", "")
    monkeypatch.setattr(cli.socket, "getaddrinfo", unanswered_after(0))
    code, out, err = run_cli(capsys, "find", "lamp-zzzz", "lamp-yyyy", "--json")
    assert code == 3 and [json.loads(line) for line in out.splitlines()] == [
        {"error": f"lamp-{each}.local doesn't resolve ({UNKNOWN})", "fix": cli._UNRESOLVED_FIX + cli._linux_mdns(f"lamp-{each}.local"), "exit": 3}
        for each in ("zzzz", "yyyy")
    ]
    assert err.count("doesn't resolve") == 2


def test_find_says_an_address_once(capsys, at):
    # The Mac 3 tester: pai find 192.0.2.10 said "192.0.2.10 is 192.0.2.10".
    assert run_cli(capsys, "find", at) == (0, f"{at}\n", "")
    code, out, _ = run_cli(capsys, "find", at, "--json")
    assert (code, json.loads(out)) == (0, [{"name": "127.0.0.1", "address": "127.0.0.1", "port": int(at.split(":")[1])}])


def test_mirror_gives_the_page_by_address_where_python_cant_reach_the_lamp(capsys, monkeypatch):
    # The Mac 3 tester's run (3 Dec, 03:55): Python there was held back by macOS's Local Network
    # setting, which allows each app on its own; pai mirror exited 3, though the browser could open
    # Mirror. The name resolves: its page by address, with why Python couldn't, and the fix.
    def lookup(host, port, *args, **kwargs):
        return [(socket.AF_INET, socket.SOCK_STREAM, 6, "", ("192.0.2.10", port))]

    def no_route(*args, **kwargs):
        raise OSError(errno.EHOSTUNREACH, "No route to host")

    opened: list = []
    monkeypatch.setattr(cli.socket, "getaddrinfo", lookup)
    monkeypatch.setattr(cli.socket, "create_connection", no_route)
    monkeypatch.setattr(cli, "_on_macos", lambda: True)
    monkeypatch.setattr(cli.webbrowser, "open", opened.append)
    code, out, err = run_cli(capsys, "mirror", "--robot", "lamp-dbda.local")
    assert (code, out, opened) == (0, "http://192.0.2.10:8765/\n", ["http://192.0.2.10:8765/"])
    assert err == (
        "Connecting to your robot... failed\n\n  Could not reach 192.0.2.10:8765 from this terminal.\n  Your browser may still connect.\n"
        "  allow your terminal (or IDE) in System Settings > Privacy & Security > Local "
        "Network, then quit the app and open it again\n  a new tab or window isn't enough\n\nTry:\n  pai doctor lamp-dbda.local:8765\n"
    )
    code, out, _ = run_cli(capsys, "mirror", "--json", "--robot", "lamp-dbda.local")
    said = json.loads(out)
    assert code == 0 and said["mirror"] == "http://192.0.2.10:8765/" and "No route to host" in said["note"]
    assert opened == ["http://192.0.2.10:8765/"]  # --json opens nothing


def test_lm_takes_mirrors_address_for_the_lamp(capsys, bridge):
    # The RC1 developer's run: --robot http://host:8765/, the address Mirror opens at, exited 3.
    code, out, _ = run_cli(capsys, "ls", "--topics", "--robot", f"http://127.0.0.1:{bridge.port}/")
    assert code == 0 and "room/presence" in out


def test_doctor_says_a_hand_holds_the_lamp_and_whether_think_fast_runs(capsys, bridge, at):
    # The RC1 developer's run: every move was dropped while the body felt a hand, and think fast's
    # missing socket was found only by asking it a question.
    FakeBody(bridge)
    bridge.add_topic("body/hand", "pai_msgs/Hand", kept={"pushed": True, "since_us": 4_000_000_000}, kind="latest")

    def no_socket(request):
        raise RuntimeError("no such socket")

    bridge.remove_service("think/fast")
    bridge.add_service("think/fast", no_socket)
    code, out, _ = run_cli(capsys, "doctor", "--robot", at)
    assert code == 0
    assert (
        "  think fast is off: the robot's think socket isn't there, so pai fast and pai.think_fast fail\n"
        "  think slow still answers: pai slow, pai.think_slow\n"
    ) in out
    assert out.splitlines()[-6:] == [
        "  the body thinks a hand holds it: moves will be dropped until it lets go",
        "  let go of the robot", "  if nobody holds it, move it gently back to standing",
        "", "Explore topics and services:", "  pai ls",
    ]
    assert ("think/fast", {}) in bridge.calls  # asked nothing of the model: no prompt



def test_call_on_body_mood_says_at_once_a_gesture_the_body_hasnt(capsys, bridge, at):
    # #9484 (first/kit-drop-why at 9582b16a8f): a name the body hasn't, sent anyway, is dropped as
    # it is read, its reason "not a gesture this body has" (it waited out the whole timeout).
    FakeBody(bridge, limits=dict(LIMITS, gestures=["nod", "wiggle"]))
    started = time.monotonic()
    code, out, err = run_cli(capsys, "call", "body/mood", '{"gesture": "nosuchgesture"}', "--robot", at)
    assert (code, out, err) == (1, "sent: true\n", "pai: the body dropped nosuchgesture: not a gesture this body has; "
                                "its gestures are nod and wiggle\n")
    assert time.monotonic() - started < 2 + STALL


def test_pub_latest_makes_a_topic_that_keeps_its_value(capsys, bridge, at):
    # #9491: pai pub --latest, said on the advertise; refused where the bus declares an event.
    assert run_cli(capsys, "pub", "team/score", '{"n": 1}', "--latest", "--robot", at) == (0, "sent on team/score\n", "")
    advertised = [each["channels"][0] for each in bridge.ops if each.get("op") == "advertise"]
    assert advertised[-1]["topic"] == "team/score" and advertised[-1]["lamp_kind"] == "latest"
    code, _, err = run_cli(capsys, "pub", "voice/heard", '{"text": "hi"}', "--latest", "--robot", at)
    assert (code, err) == (1, "pai: the bridge refused it: voice/heard is declared event: it keeps no value\n")



def test_move_refuses_a_frame_past_a_joints_move_reach(capsys, bridge, at):
    # #9484: where body/limits gives a joint's move reach, a frame past it is refused before
    # anything is sent (exit 2), naming the joint and the degrees; the body would refuse it.
    FakeBody(bridge, limits=LIMITS_WITH_REACH)
    code, out, err = run_cli(capsys, "move", "[[0,0,0,0,0],[0,0,-25,0,0],[0,0,0,0,0]]", "--step-ms", "750", "--robot", at)
    assert (code, out) == (2, "")
    assert err == (
        "pai: frame 1 asks base_yaw for 25.0° left, farther than a move may take it on this robot (22.0° left to "
        "22.0° right from standing): the body refuses such a move, so it wasn't sent\n"
    )
    assert [service for service, _ in bridge.calls] == []



def test_lm_call_fails_a_say_the_lamp_didnt_make(capsys, bridge, at):
    # The RC2 auditor: pai call voice/say exited 0 when the answer said dropped. The answer is
    # printed as it came, and a say not spoken is a failure (exit 1), saying why.
    for outcome in ({"outcome": "dropped", "why": "busy, conversation"}, {"outcome": "muted"}, {"outcome": "expired"}):
        bridge.remove_service("voice/say")
        bridge.add_service("voice/say", lambda request, outcome=outcome: outcome)
        code, out, err = run_cli(capsys, "call", "voice/say", '{"text": "Hi", "exact": true}', "--robot", at)
        why = f" ({outcome['why']})" if "why" in outcome else ""
        assert (code, err) == (1, f"pai: the robot didn't say it: {outcome['outcome']}{why}\n"), err
        assert out.startswith(f"outcome: {outcome['outcome']}")
    code, out, _ = run_cli(capsys, "call", "voice/say", '{"text": "Hi"}', "--json", "--robot", at)  # JSON Lines: the answer, then why
    assert code == 1 and [json.loads(line) for line in out.splitlines()] == [
        {"outcome": "expired"}, {"error": "the robot didn't say it: expired", "exit": 1},
    ]
    bridge.remove_service("voice/say")
    bridge.add_service("voice/say", lambda request: {"outcome": "spoken"})
    assert run_cli(capsys, "call", "voice/say", '{"text": "Hi", "exact": true}', "--robot", at) == (0, "outcome: spoken\n", "")


@pytest.mark.parametrize('target', ['ws://[oops', 'ws://host:nope', 'http://host:65536', 'ftp://host', 'ws://'])
def test_bad_url_gives_a_usable_address_hint(capsys, target):
    code, out, err = run_cli(capsys, 'ls', '--robot', target)
    assert (code, out) == (2, '')
    assert "use a name or an IP, with :port" in err


def test_connection_failure_has_a_recovery_step(capsys):
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        target = f'127.0.0.1:{sock.getsockname()[1]}'
    code, out, err = run_cli(capsys, 'ls', '--robot', target, '--json')
    assert code == 3 and json.loads(out)['exit'] == 3
    assert 'run pai doctor with the same address' in err
    assert 'copy its export ROBOT line' in err


def test_busy_sim_port_says_how_to_start_another(capsys, at):
    code, out, err = run_cli(capsys, 'sim', '--port', at.rsplit(':', 1)[1])
    assert (code, out) == (1, '')
    assert err.startswith('Starting your virtual lamp... failed\n\n  Port') and err.endswith('Try:\n  pai sim\n')


@pytest.mark.parametrize('command,what', [('pub', 'message'), ('call', 'request')])
@pytest.mark.parametrize('value', ['NaN', '{"n":Infinity}', '{"n":[-Infinity]}', '{"n":1e9999}'])
def test_nonfinite_json_fails_before_connecting(capsys, monkeypatch, command, what, value):
    monkeypatch.delenv('ROBOT', raising=False)
    code, out, err = run_cli(capsys, command, 'demo/test', value, '--json')
    assert code == 2 and json.loads(out)['exit'] == 2
    assert f'the {what} must be JSON: use finite numbers or null' in err
    assert 'Traceback' not in err


@pytest.mark.parametrize('command', ['pub', 'call'])
def test_deep_json_is_a_usage_error_with_a_fix(capsys, monkeypatch, command):
    monkeypatch.delenv('ROBOT', raising=False)
    code, out, err = run_cli(capsys, command, 'demo/test', '[' * 10000 + '0' + ']' * 10000)
    assert (code, out) == (2, '')
    assert 'use fewer nested arrays or objects' in err
    assert 'Traceback' not in err


def test_echo_count_ends_after_that_many(capsys, bridge, at):
    stop = threading.Event()

    def said():
        n = 0
        bridge.wait_for(lambda: "my/n" in bridge.subscribed())
        while not stop.wait(0.05):
            n += 1
            bridge.emit("my/n", {"n": n})

    bridge.add_topic("my/n", kind="event")
    threading.Thread(target=said, daemon=True).start()
    try:
        code, out, err = run_cli(capsys, "echo", "my/n", "--count", "3", "--timeout", "10", "--robot", at)
    finally:
        stop.set()
    assert (code, err) == (0, ""), err
    assert out == "n: 1\n---\nn: 2\n---\nn: 3\n---\n"


def test_echo_count_is_a_whole_number_above_nought_and_not_beside_once(capsys, at):
    for given in (["--count", "0"], ["--count", "-1"], ["--count", "two"], ["--count", "2", "--once"]):
        with pytest.raises(SystemExit) as ended:
            cli.main(["echo", "room/presence", *given, "--robot", at])
        assert ended.value.code == 2
        assert "--count" in capsys.readouterr().err


def test_echo_count_stopped_by_ctrl_c_before_its_messages_did_not_finish(capsys, at, monkeypatch):
    def interrupted(self):
        raise KeyboardInterrupt

    monkeypatch.setattr(pai.Listener, "__next__", interrupted)
    code, out, err = run_cli(capsys, "echo", "room/presence", "--count", "2", "--robot", at)
    assert (code, out) == (130, "")
    assert "interrupted before" in err


@pytest.mark.parametrize(
    "argv, hint",
    [
        (["call", "voice/say", "Hello"], "its fields: pai info voice/say"),
        (["call", "voice/say", "[1]"], "its fields: pai info voice/say"),
        (["move", "0", "0", "0"], "the frames are one quoted JSON list"),
        (["move", "[0,0,0]"], "frames are lists, such as [[0,0,0,0,0]"),
    ],
)
def test_a_call_or_move_that_cannot_be_read_says_what_it_takes(capsys, argv, hint):
    try:
        code = cli.main(argv)
    except SystemExit as exit:
        code = exit.code
    assert code == 2
    assert hint in capsys.readouterr().err


def test_say_asks_the_voice_for_the_words_and_fails_when_they_were_not_said(bridge, capsys):
    heard = []
    outcome = {"outcome": "spoken"}
    bridge.add_service("voice/say", lambda request: heard.append(request) or dict(outcome))
    at = f"127.0.0.1:{bridge.port}"
    assert cli.main(["say", "Time", "for a walk", "--robot", at]) == 0
    assert heard == [{"text": "Time for a walk"}]
    outcome["outcome"] = "muted"
    assert cli.main(["say", "Hi", "--robot", at]) == 1
    assert "the robot didn't say it: muted" in capsys.readouterr().err


@pytest.mark.parametrize("guessed, use", [
    ("light", "pai pub light/command "), ("mood", "pai call body/mood "), ("gesture", "pai call body/mood "),
])
def test_a_guessed_command_is_pointed_to_the_one_that_does_it(capsys, guessed, use):
    with pytest.raises(SystemExit) as raised:
        cli.main([guessed, "red"])
    err = capsys.readouterr().err
    assert raised.value.code == 2 and f"pai: error: no command {guessed!r}; use {use}" in err, err


@pytest.mark.parametrize("given", [[], ["--robot", "lamp-1a2b.local"]])
def test_lm_with_no_command_lists_them(capsys, given):
    with pytest.raises(SystemExit) as raised:
        cli.main(given)
    err = capsys.readouterr().err
    assert raised.value.code == 2 and "\n    hello " in err and "pai: name a command from the list" in err, err


def test_virtual_lamp_program_refusal_points_to_the_kit_simulator():
    for service in ("apps/deploy", "apps/stop"):
        message = cli._in_lm_words(
            f"{service} failed: /dev/null/off: this virtual lamp deploys no programs; run yours with LAMP set"
        )
        assert "pai sim" in message and "export ROBOT" in message
        assert "/dev/null" not in message and "LAMP" not in message
