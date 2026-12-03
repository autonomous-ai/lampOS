"""lm (and lampctl), the command line, against the fake bridge: what each command prints, and its
exit code: 0 ok, 1 the call failed, 2 usage, 3 can't connect."""

from __future__ import annotations

import errno
import json
import re
import socket
import subprocess
import threading
import time

import pytest

import lampos.ros as lamp
from lampos.ros.testing import (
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
from lampos.ros import cli




















def lm(capsys, *argv: str) -> tuple[int, str, str]:
    code = cli.main(list(argv))
    out, err = capsys.readouterr()
    return code, out, err


@pytest.fixture
def at(bridge):
    """--lamp for the fake bridge."""
    return f"127.0.0.1:{bridge.port}"


def test_ls_lists_topics_with_their_types_and_services(capsys, at):
    code, out, _ = lm(capsys, "ls", "--lamp", at)
    assert code == 0
    assert out.splitlines()[:2] == ["topics:", "  air/state          lamp_msgs/AirState"]
    assert "services:\n  body/mood\n  think/fast\n  voice/say\n" in out
    code, out, _ = lm(capsys, "--lamp", at, "ls", "--topics", "--json")  # --lamp before the command too
    assert code == 0 and {"topic": "room/presence", "type": "lamp_msgs/RoomPresence"} in json.loads(out)
    code, out, _ = lm(capsys, "ls", "--services", "--lamp", at)
    assert (code, out) == (0, "body/mood\nthink/fast\nvoice/say\n")


def test_echo_once_prints_the_kept_value_plainly_or_as_json(capsys, at, monkeypatch):
    assert lm(capsys, "echo", "room/presence", "--once", "--lamp", at) == (0, "someone: true\nnobody_s: 0\nby: face\n---\n", "")
    monkeypatch.setenv("LAMP", at)  # the lamp from the environment, as the library takes it
    code, out, _ = lm(capsys, "echo", "room/presence", "--once", "--json")
    assert (code, json.loads(out)) == (0, PRESENCE)


def test_echo_ends_quietly_on_ctrl_c(capsys, at, monkeypatch):
    def interrupted(self):
        raise KeyboardInterrupt

    monkeypatch.setattr(lamp.Listener, "__next__", interrupted)
    assert lm(capsys, "echo", "room/presence", "--lamp", at) == (0, "", "")


def test_echo_once_never_waits_for_ever(capsys, at, monkeypatch):
    # The Reviewer's P2 on #9427 at f7dca162: --once on a topic that says nothing (no kept value
    # sent, as from an older bridge) waited for ever. It waits 5 s, then says so (exit 1).
    monkeypatch.setattr(cli, "_ONCE_WITHIN", 0.3)
    code, out, err = lm(capsys, "echo", "voice/heard", "--once", "--lamp", at)
    assert (code, out, err) == (1, "", "lamp: no message on voice/heard within 0.3 s\n")
    code, _, err = lm(capsys, "echo", "my/never", "--once", "--timeout", "0.2", "--lamp", at)
    assert code == 1 and "no topic 'my/never'" in err


def test_echo_cuts_long_values_when_plain(capsys, bridge, at):
    bridge.add_topic("camera/jpeg", "foxglove.CompressedImage", kept={"format": "jpeg", "data": "x" * 30000}, kind="event")
    code, out, _ = lm(capsys, "echo", "camera/jpeg", "--once", "--lamp", at)
    assert (code, out) == (0, "format: jpeg\ndata: <30000 characters>\n---\n")


def test_hz_says_how_often_a_topic_speaks(capsys, bridge, at):
    stop = threading.Event()

    def joints():
        while not stop.wait(0.05):
            bridge.emit("body/joint_states", JOINTS)

    threading.Thread(target=joints, daemon=True).start()
    try:
        code, out, _ = lm(capsys, "hz", "body/joint_states", "--seconds", "1.5", "--lamp", at)
    finally:
        stop.set()
    assert code == 0
    rate = float(out.splitlines()[0].split()[2])
    assert 10 <= rate <= 30, out


def test_hz_counts_no_kept_value_and_says_nothing_until_it_has_a_rate(capsys, bridge, at):
    # RD-7: room/presence (kept, then 1 a second) read 1.82, then 1.43 a second; and a 1 a second
    # topic said "no new messages" in its first second though one came.
    stop = threading.Event()

    def each_second():
        while not stop.wait(0.4):
            bridge.emit("room/presence", PRESENCE)

    threading.Thread(target=each_second, daemon=True).start()
    try:
        code, out, _ = lm(capsys, "hz", "room/presence", "--seconds", "2.3", "--lamp", at)
    finally:
        stop.set()
    lines = out.splitlines()
    assert code == 0 and lines and "no new messages" not in out, out
    assert all(2.0 <= float(line.split()[2]) <= 3.0 for line in lines), out  # 2.5 a second


def test_echo_and_hz_wait_their_timeout_for_a_topic_to_come(capsys, bridge, at, monkeypatch):
    # RD-4: `lamp echo rosdev/mirror --timeout 25` said "no topic" after 2.8 s; lamp hz after 0.2 s.
    monkeypatch.setattr(lamp.client, "_RESCAN_WAIT", 0.1)

    def comes_later(topic: str) -> None:
        def come() -> None:
            bridge.add_topic(topic, kind="event")
            bridge.wait_for(lambda: topic in bridge.subscribed())
            for _ in range(12):
                bridge.emit(topic, {"n": 1})
                time.sleep(0.1)

        threading.Timer(0.5, come).start()

    comes_later("my/late")
    assert lm(capsys, "echo", "my/late", "--once", "--timeout", "3", "--lamp", at) == (0, "n: 1\n---\n", "")
    comes_later("my/late_too")
    code, out, _ = lm(capsys, "hz", "my/late_too", "--timeout", "3", "--seconds", "1.8", "--lamp", at)
    assert code == 0 and "average rate" in out, out
    code, _, err = lm(capsys, "hz", "qq/zz", "--seconds", "0.3", "--lamp", at)
    assert (code, err) == (1, "lamp: no topic 'qq/zz' on this lamp; lamp ls --topics lists them\n")


def test_usage_errors_are_one_line_and_exit_2_before_anything_connects(capsys, monkeypatch):
    # RD-3: `lamp move ... --step-ms 0` and `lamp slow ''` crashed with a traceback, after connecting.
    monkeypatch.delenv("LAMP", raising=False)  # no lamp: each is said before connecting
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
        code, out, err = lm(capsys, *argv)
        assert (code, out) == (2, ""), argv
        assert err == f"lamp: {said}\n" or (err.startswith("lamp: ") and said in err and err.count("\n") == 1), (argv, err)


def test_a_value_the_library_refuses_is_usage_not_a_traceback(capsys, bridge, at):
    # Any ValueError is a usage error: here a message JSON can't carry (NaN), refused unsent.
    code, out, err = lm(capsys, "pub", "my/hello", "NaN", "--lamp", at)
    assert (code, out) == (2, "") and err.startswith("lamp: the message must be JSON") and err.count("\n") == 1
    assert bridge.published == []


def test_a_timeout_or_seconds_not_above_0_is_usage(capsys):
    for argv in (["echo", "a/b", "--timeout", "0"], ["hz", "a/b", "--seconds", "-1"], ["call", "a/b", "--timeout", "nan"]):
        with pytest.raises(SystemExit) as raised:
            cli.main(argv)
        assert raised.value.code == 2
        assert "is not a number of seconds above 0" in capsys.readouterr().err


def test_pub_puts_a_message_on_the_bus_and_bad_json_is_usage(capsys, bridge, at):
    assert lm(capsys, "pub", "my/hello", '{"n": 1}', "--lamp", at) == (0, "sent on my/hello\n", (
        "lamp: my/hello is new: nobody listened to it yet, and one who does later won't get this message; "
        "--latest keeps it for them\n"))
    bridge.wait_for(lambda: bridge.published == [("my/hello", {"n": 1})])
    code, out, err = lm(capsys, "pub", "my/hello", "{n: 1}", "--lamp", at)
    assert (code, out) == (2, "") and err.startswith("lamp: the message is not JSON")


def test_call_prints_the_answer_and_says_what_failed(capsys, bridge, at):
    assert lm(capsys, "call", "voice/say", '{"text": "Hi"}', "--lamp", at) == (0, "outcome: spoken\n", "")
    assert lm(capsys, "call", "voice/say", '{"text": "Hi"}', "--json", "--lamp", at) == (0, '{"outcome": "spoken"}\n', "")
    assert bridge.calls == [("voice/say", {"text": "Hi"})] * 2

    def no_socket(request):
        raise RuntimeError("no such socket")

    bridge.add_service("lamp/socket", no_socket)
    code, _, err = lm(capsys, "call", "lamp/socket", '{"path": "/run/x.sock"}', "--lamp", at)
    assert (code, err) == (1, "lamp: lamp/socket failed: no such socket\n")
    code, _, err = lm(capsys, "call", "voice/sya", "--lamp", at)
    assert code == 1 and "did you mean 'voice/say'" in err
    code, _, err = lm(capsys, "call", "voice/say", '"Hi"', "--lamp", at)
    assert code == 2 and "a JSON object" in err


def test_fast_and_slow_think(capsys, bridge, at):
    assert lm(capsys, "fast", "A warm hello", "--lamp", at) == (0, "Time for a short walk.\n", "")
    FakeAgent(bridge)
    code, out, _ = lm(capsys, "slow", "Check tomorrow's weather", "--lamp", at)
    assert (code, out) == (0, f"queued\nstarting\nworking\nstep 1: call web_search\nstep 2: reply\n{ANSWER}\n")


def test_slow_displays_agent_progress_words_and_keeps_them_in_json(capsys, bridge, at, monkeypatch):
    # Builder #4's #9464 (patch fourth-sdk-progress-display-1203): think slow's progress steps.
    agent = FakeAgent(bridge)
    monkeypatch.setattr(agent, "_step", lambda n, kind, tool="", **more: {
        "task": 42, "n": n, "run": 100, "kind": "progress", "tool": "",
        "about": f"Reading source {n}", "untrusted": True,
    })
    code, out, _ = lm(capsys, "slow", "Compare two sources", "--lamp", at)
    assert code == 0
    assert "step 1: Reading source 1\nstep 2: Reading source 2\n" in out
    code, out, _ = lm(capsys, "slow", "Compare two sources", "--json", "--lamp", at)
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
    code, out, _ = lm(capsys, "slow", "Compare two sources", "--lamp", at)
    stepped = [line for line in out.splitlines() if line.startswith("step ")]
    assert code == 0 and len(stepped) == 2
    assert stepped[0].startswith("step 1: [2J ]0;owned Reading the web xxx") and stepped[0].endswith("...")
    assert all(each.isprintable() and len(each) <= len("step 1: ") + 200 for each in stepped)
    assert not any(ch in out for ch in "\x1b\x07\r\u202e\u202c")
    code, out, _ = lm(capsys, "slow", "Compare two sources", "--json", "--lamp", at)
    assert [json.loads(line)["step"]["about"] for line in out.splitlines() if '"step"' in line] == [words, words]


def test_slow_says_how_long_its_task_has_been_at_it(capsys, bridge, at, monkeypatch):
    # RD-8: a 168 s job said nothing until its answer. Each state as it comes, then every 10 s
    # (here 0.2 s) how long it has been at it.
    monkeypatch.setattr(lamp.client, "_PROGRESS_EVERY", 0.2)
    FakeAgent(bridge, delay=0.7)
    code, out, _ = lm(capsys, "slow", "Check tomorrow's weather", "--lamp", at)
    lines = out.splitlines()
    assert code == 0 and lines[:5] == ["queued", "starting", "working", "step 1: call web_search", "step 2: reply"]
    ticks = lines[5:-1]
    assert 2 <= len(ticks) <= 4 and all(re.fullmatch(r"working, \d+ s", tick) for tick in ticks), lines
    assert lines[-1] == ANSWER
    code, out, _ = lm(capsys, "slow", "Check tomorrow's weather", "--json", "--lamp", at)
    states = [json.loads(line)["state"] for line in out.splitlines() if '"state"' in line]
    assert states[:3] == ["queued", "starting", "working"]


def test_slow_says_a_failed_task_with_exit_1(capsys, bridge, at):
    FakeAgent(bridge, end="failed", error="not_sent")
    code, _, err = lm(capsys, "slow", "Check tomorrow's weather", "--lamp", at)
    assert (code, err) == (1, "lamp: the lamp's agent failed on task 42: not_sent\n")


LOOK = "[[0,0,0,0,0],[3,0,15,0,0],[0,0,0,0,0],[3,0,-15,0,0],[0,0,0,0,0]]"


def test_move_sends_degrees_as_the_bodys_counts_and_says_it_played(capsys, bridge, at):
    body = FakeBody(bridge)
    code, out, err = lm(capsys, "move", LOOK, "--name", "look", "--lamp", at)
    assert (code, out, err) == (0, "played look\n", "")
    frames = [[0, 0, 0, 0, 0], [-34, 0, 171, 0, 0], [0, 0, 0, 0, 0], [-34, 0, -171, 0, 0], [0, 0, 0, 0, 0]]
    assert body.asked == [{"move": {"name": "look", "step_ms": 600, "frames": frames}}]
    code, out, _ = lm(capsys, "move", LOOK, "--json", "--lamp", at)
    assert (code, json.loads(out)) == (0, {"name": "move", "state": "over"})
    assert lm(capsys, "move", LOOK, "--no-wait", "--lamp", at) == (0, "sent: true\n", "")


def test_move_says_when_the_body_dropped_it_and_why(capsys, bridge, at):
    # FT-2: at night the body took every move and dropped it 7 s later; lamp said "sent: true".
    body = FakeBody(bridge, drop=True, asleep=True)
    code, out, err = lm(capsys, "move", LOOK, "--lamp", at)
    assert (code, out) == (1, "")
    assert err == (
        "lamp: the lamp is asleep (night-sleep holds the body): it may drop move\n"
        "lamp: the body dropped move: the lamp is asleep (night-sleep holds the body)\n"
    )
    body.sleeps(False)
    body.why = "dropped: busy, conversation"
    code, _, err = lm(capsys, "move", LOOK, "--lamp", at)
    assert (code, err) == (1, "lamp: the body dropped move: busy, conversation\n")
    # #9484's body says a reason on every drop, whatever its switches: read first, and no guess.
    body.why, body.reason = None, "a hand holds it"
    code, _, err = lm(capsys, "move", LOOK, "--lamp", at)
    assert (code, err) == (1, "lamp: the body dropped move: a hand holds it\n")
    body.why = "dropped: busy, skill"  # under its arbitration, both: the reason read first
    body.reason = "busy, skill"
    code, _, err = lm(capsys, "move", LOOK, "--lamp", at)
    assert (code, err) == (1, "lamp: the body dropped move: busy, skill\n")
    body.why = body.reason = None  # a new name past the body's 64 is dropped so, on a body before #8999
    code, _, err = lm(capsys, "move", LOOK, "--lamp", at)
    assert (code, err) == (1, (
        "lamp: the body dropped move: the body gave no reason; maybe this name is new to it and it keeps 64 move names "
        "already, dropping each new one: if so, reuse a move's name, or restart the body (a restarted body starts "
        "folded, and stands for its first gesture)\n"
    ))
    body.why = 'dropped: move "move": 64 moves of other names were sent already, none of a new name until the body restarts'
    code, _, err = lm(capsys, "move", LOOK, "--lamp", at)
    assert (code, err) == (1, (
        'lamp: the body dropped move: move "move": 64 moves of other names were sent already, none of a new name until '
        "the body restarts: reuse a move's name, or restart the body (a restarted body starts folded, and stands for "
        "its first gesture)\n"
    ))
    body.silent = True
    code, _, err = lm(capsys, "move", LOOK, "--timeout", "0.3", "--lamp", at)
    assert (code, err) == (1, "lamp: the body said nothing of move within 0.3 s: it may not have played\n")


def test_move_says_a_joint_asked_past_its_reach(capsys, bridge, at):
    # FT-10: +12 degrees of the head's pitch said "over" and moved nothing. The body keeps each
    # joint to its reach (body/limits): lamp says which frame asks more, and of which joint.
    FakeBody(bridge)
    code, out, err = lm(capsys, "move", "[[0,0,0,0,0],[20,5,15,0,0],[0,0,0,0,0]]", "--step-ms", "750", "--lamp", at)
    assert (code, out) == (0, "played move, each joint as far as it reaches\n")
    assert err == (
        "lamp: frame 1 asks head_pitch for 20.0° up, past its reach on this lamp (1.3° down to 13.2° up from standing): "
        "it goes only as far as it reaches\n"
        "lamp: frame 1 asks head_roll for +5.0°, past its reach on this lamp (-0.1° to +0.1° from standing): "
        "it goes only as far as it reaches\n"
    )


def test_call_on_body_mood_says_whether_the_gesture_played(capsys, bridge, at):
    body = FakeBody(bridge)
    assert lm(capsys, "call", "body/mood", '{"gesture": "nod"}', "--lamp", at) == (0, "sent: true\nplayed nod\n", "")
    code, out, _ = lm(capsys, "call", "body/mood", '{"gesture": "nod"}', "--json", "--lamp", at)
    assert (code, [json.loads(line) for line in out.splitlines()]) == (0, [{"sent": True}, {"name": "nod", "state": "over"}])
    # A mood has no gesture to wait for; --no-wait sends a gesture without waiting.
    assert lm(capsys, "call", "body/mood", '{"mood": "calm", "level": 0.5}', "--lamp", at) == (0, "sent: true\n", "")
    body.silent = True
    assert lm(capsys, "call", "body/mood", '{"gesture": "nod"}', "--no-wait", "--lamp", at) == (0, "sent: true\n", "")


def test_a_bad_move_is_usage_before_anything_connects(capsys, monkeypatch):
    monkeypatch.delenv("LAMP", raising=False)  # no lamp is needed to say the frames are wrong
    code, _, err = lm(capsys, "move", "[[0,0,0,0]]")
    assert code == 2 and "frame 0 has 4 values, not 5" in err
    code, _, err = lm(capsys, "move", "nod")
    assert code == 2 and "the frames is not JSON" in err






def test_with_json_a_failure_is_json_too(capsys, bridge, at):
    # RD-7: with --json, failures were plain text on stderr only: a script got no JSON error.
    code, out, err = lm(capsys, "call", "voice/sya", "--json", "--lamp", at)
    said = "no service 'voice/sya' on this lamp; did you mean 'voice/say'?"
    assert (code, json.loads(out), err) == (1, {"error": said, "exit": 1}, f"lamp: {said}\n")
    code, out, _ = lm(capsys, "ls", "--json", "--lamp", "host:port:x")
    assert code == 2 and json.loads(out)["exit"] == 2


def test_a_command_line_argparse_refuses_is_exit_2(capsys):
    with pytest.raises(SystemExit) as raised:
        cli.main(["topic", "list"])  # no such command: it's `lamp ls`
    assert raised.value.code == 2
    with pytest.raises(SystemExit) as raised:
        cli.main(["ls", "--topics", "--services"])
    assert raised.value.code == 2









def test_call_prints_a_whole_answer_each_item_a_line(capsys, bridge, at):
    # RD-2: lamp call cut any list past 160 characters to a count, so `tools: <18 values>`.
    tools = [{"name": f"tool_{n}", "description": "Look a thing up on the web, and say what it found."} for n in range(18)]
    bridge.add_service("actions/tools", lambda request: {"tools": tools, "count": 18, "tags": ["web", "home"]})
    code, out, _ = lm(capsys, "call", "actions/tools", "--lamp", at)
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
    code, out, _ = lm(capsys, "call", "eyes/who", "--lamp", at)
    assert (code, out) == (0, "image: <50000 characters>\nnote: " + "y" * 500 + "\n")


def test_a_stream_reconnects_when_the_bridge_restarts(capsys, bridge, at, monkeypatch):
    # A developer's run (2 Dec): a bridge restart ended every lamp stream with exit 3; only
    # Mirror came back. lamp echo (and hz, logs -f) connect again, and listen on.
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
    code, out, err = lm(capsys, "echo", "voice/heard", "--timeout", "1.5", "--lamp", at)
    assert out == "text: one\n---\ntext: two\n---\n"
    lines = err.splitlines()
    assert lines[0].endswith("; reconnecting") and lines[1] == f"lamp: reconnected to ws://{at}"
    assert (code, lines[2:]) == (1, ["lamp: no message on voice/heard within 1.5 s"])  # then quiet: its own timeout






def test_lm_move_says_who_asks(capsys, bridge, at):
    # TEAM-12: --priority and --source, as the body reads them; another priority is usage.
    body = FakeBody(bridge)
    code, out, _ = lm(capsys, "move", LOOK, "--priority", "skill", "--source", "skill:showcase", "--lamp", at)
    assert (code, out) == (0, "played move\n")
    assert (body.asked[-1]["priority"], body.asked[-1]["source"]) == ("skill", "skill:showcase")
    with pytest.raises(SystemExit) as raised:
        cli.main(["move", LOOK, "--priority", "boss", "--lamp", at])
    assert raised.value.code == 2 and "invalid choice: 'boss'" in capsys.readouterr().err
    code, _, err = lm(capsys, "move", LOOK, "--source", "", "--lamp", at)
    assert code == 2 and "a source names who asks" in err




def test_ctrl_c_before_a_one_shot_command_finished_is_never_success(capsys, bridge, at, monkeypatch):
    # The second reader's P2: Ctrl-C as lamp call waited for its answer exited 0, so a script went on
    # as though it was done. A stream (echo, hz, logs -f) still ends that way quietly.
    def interrupted(self, *args, **kwargs):
        raise KeyboardInterrupt

    FakeBody(bridge)
    monkeypatch.setattr(lamp.Lamp, "_ask", interrupted)
    code, out, err = lm(capsys, "call", "voice/say", '{"text": "Hi"}', "--lamp", at)
    assert (code, out) == (130, "")
    assert err == "lamp: interrupted before it finished: what was already sent may still be done on the lamp; check the lamp's state before trying again\n"
    code, out, _ = lm(capsys, "move", LOOK, "--json", "--lamp", at)
    assert code == 130 and json.loads(out)["exit"] == 130
    monkeypatch.setattr(lamp.Listener, "__next__", interrupted)
    assert lm(capsys, "echo", "room/presence", "--lamp", at) == (0, "", "")
    # echo --once waits for one message: stopped before it came, it didn't finish (the RC1
    # developer's run: it exited 0).
    code, out, err = lm(capsys, "echo", "room/presence", "--once", "--lamp", at)
    assert (code, out) == (130, "") and err.startswith("lamp: interrupted before a message arrived")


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
    assert lm(capsys, "fast", "A warm hello", "--lamp", at) == (0, "Time for a short walk.\n", "")
    assert bridge.calls[-1] == ("think/fast", {"prompt": "A warm hello"})
    assert lm(capsys, "fast", "Label: tea", "--no-persona", "--system", "One word.", "--lamp", at)[0] == 0
    assert bridge.calls[-1] == ("think/fast", {"prompt": "Label: tea", "system": "One word.", "persona": False})


def test_lm_call_voice_say_waits_past_the_voices_own_expiry(capsys, bridge, at, monkeypatch):
    # The kit reader's P2: lamp call voice/say gave up at 30 s, the bridge's own expiry of a line.
    waited: list[object] = []
    call = lamp.Lamp.call

    def recorded(self, service, request=None, *, timeout=30.0):
        waited.append((service, timeout))
        return call(self, service, request, timeout=timeout)

    monkeypatch.setattr(lamp.Lamp, "call", recorded)
    assert lm(capsys, "call", "voice/say", '{"text": "Hi"}', "--lamp", at)[0] == 0
    assert lm(capsys, "call", "body/mood", '{"mood": "calm"}', "--lamp", at)[0] == 0
    assert lm(capsys, "call", "voice/say", '{"text": "Hi"}', "--timeout", "5", "--lamp", at)[0] == 0
    assert waited == [("voice/say", 35.0), ("body/mood", 30.0), ("voice/say", 5.0)]


def a_lamp_that_answers_a_only(monkeypatch, slow: float = 0.0) -> None:
    """lamp-1a2b.local is 127.0.0.1 to mDNS's A question (after ``slow`` s); the AAAA question waits
    1 s, as a lamp that never answers it makes a Mac wait 5 s."""
    resolve = socket.getaddrinfo

    def lookup(host, port, family=0, type=0, *args, **kwargs):
        if host == "lamp-1a2b.local":
            time.sleep(slow if family == socket.AF_INET else 1.0)
            return [(socket.AF_INET, socket.SOCK_STREAM, 6, "", ("127.0.0.1", port))]
        return resolve(host, port, family, type, *args, **kwargs)

    monkeypatch.setattr(socket, "getaddrinfo", lookup)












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











def test_lm_move_says_plainly_played_when_no_joint_was_driven_past_its_reach(capsys, bridge, at):
    # The team's run: "played move, each joint as far as it reaches" for a 3° move, after a warning
    # about the head's rest pose.
    FakeBody(bridge)
    bridge.kept["body/joint_states"] = dict(STANDING, position=[-0.0138, 0.7731, 0.6765, -0.0092, -0.5384])
    assert lm(capsys, "move", LOOK, "--lamp", at) == (0, "played move\n", "")
















def test_call_on_body_mood_says_at_once_a_gesture_the_body_hasnt(capsys, bridge, at):
    # #9484 (first/kit-drop-why at 9582b16a8f): a name the body hasn't, sent anyway, is dropped as
    # it is read, its reason "not a gesture this body has" (it waited out the whole timeout).
    FakeBody(bridge, limits=dict(LIMITS, gestures=["nod", "wiggle"]))
    started = time.monotonic()
    code, out, err = lm(capsys, "call", "body/mood", '{"gesture": "nosuchgesture"}', "--lamp", at)
    assert (code, out, err) == (1, "sent: true\n", "lamp: the body dropped nosuchgesture: not a gesture this body has\n")
    assert time.monotonic() - started < 2


def test_pub_a_refusal_is_never_sent(capsys, bridge, at, monkeypatch):
    # sim-2's run of sync9: the door refused a 16 KB+ message with a status that names no topic,
    # and the CLI printed "sent" with exit 0. Over 16384 bytes is said before sending; any
    # refusal the door says on this connection fails the command with its words.
    code, out, err = lm(capsys, "pub", "demo/mine/big", json.dumps({"s": "x" * 16384}), "--lamp", at)
    assert code != 0 and out == ""
    assert err == "lamp: demo/mine/big: a message of 16392 bytes: 16384 at most on demo/ and app/ topics\n"
    rate = "60 messages a second for a pairing, in all: again in 400 ms"
    monkeypatch.setattr(bridge, "_kind_refused", lambda channel: rate if channel["topic"] == "demo/mine/fast" else None)
    assert lm(capsys, "pub", "demo/mine/fast", '{"n": 1}', "--lamp", at) == (1, "", f"lamp: the bridge refused it: {rate}\n")


def test_pub_latest_makes_a_topic_that_keeps_its_value(capsys, bridge, at):
    # #9491: lamp pub --latest, said on the advertise; refused where the bus declares an event.
    assert lm(capsys, "pub", "team/score", '{"n": 1}', "--latest", "--lamp", at) == (0, "sent on team/score\n", "")
    advertised = [each["channels"][0] for each in bridge.ops if each.get("op") == "advertise"]
    assert advertised[-1]["topic"] == "team/score" and advertised[-1]["lamp_kind"] == "latest"
    code, _, err = lm(capsys, "pub", "voice/heard", '{"text": "hi"}', "--latest", "--lamp", at)
    assert (code, err) == (1, "lamp: the bridge refused it: voice/heard is declared event: it keeps no value\n")



def test_move_refuses_a_frame_past_a_joints_move_reach(capsys, bridge, at):
    # #9484: where body/limits gives a joint's move reach, a frame past it is refused before
    # anything is sent (exit 2), naming the joint and the degrees; the body would refuse it.
    FakeBody(bridge, limits=LIMITS_WITH_REACH)
    code, out, err = lm(capsys, "move", "[[0,0,0,0,0],[0,0,-25,0,0],[0,0,0,0,0]]", "--step-ms", "750", "--lamp", at)
    assert (code, out) == (2, "")
    assert err == (
        "lamp: frame 1 asks base_yaw for 25.0° left, farther than a move may take it on this lamp (22.0° left to "
        "22.0° right from standing): the body refuses such a move, so it wasn't sent\n"
    )
    assert [service for service, _ in bridge.calls] == []



def test_lm_call_fails_a_say_the_lamp_didnt_make(capsys, bridge, at):
    # The RC2 auditor: lamp call voice/say exited 0 when the answer said dropped. The answer is
    # printed as it came, and a say not spoken is a failure (exit 1), saying why.
    for outcome in ({"outcome": "dropped", "why": "busy, conversation"}, {"outcome": "muted"}, {"outcome": "expired"}):
        bridge.remove_service("voice/say")
        bridge.add_service("voice/say", lambda request, outcome=outcome: outcome)
        code, out, err = lm(capsys, "call", "voice/say", '{"text": "Hi", "exact": true}', "--lamp", at)
        why = f" ({outcome['why']})" if "why" in outcome else ""
        assert (code, err) == (1, f"lamp: the lamp didn't say it: {outcome['outcome']}{why}\n"), err
        assert out.startswith(f"outcome: {outcome['outcome']}")
    code, out, _ = lm(capsys, "call", "voice/say", '{"text": "Hi"}', "--json", "--lamp", at)  # JSON Lines: the answer, then why
    assert code == 1 and [json.loads(line) for line in out.splitlines()] == [
        {"outcome": "expired"}, {"error": "the lamp didn't say it: expired", "exit": 1},
    ]
    bridge.remove_service("voice/say")
    bridge.add_service("voice/say", lambda request: {"outcome": "spoken"})
    assert lm(capsys, "call", "voice/say", '{"text": "Hi", "exact": true}', "--lamp", at) == (0, "outcome: spoken\n", "")


@pytest.mark.parametrize('target', ['ws://[oops', 'ws://host:nope', 'http://host:65536', 'ftp://host', 'ws://'])
def test_bad_url_gives_a_usable_address_hint(capsys, target):
    code, out, err = lm(capsys, 'ls', '--lamp', target)
    assert (code, out) == (2, '')
    assert "use a name or an IP, with :port" in err


def test_connection_failure_has_a_recovery_step(capsys):
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        target = f'127.0.0.1:{sock.getsockname()[1]}'
    code, out, err = lm(capsys, 'ls', '--lamp', target, '--json')
    assert code == 3 and json.loads(out)['exit'] == 3
    assert 'is this computer paired with it (lamp pair)' in err



@pytest.mark.parametrize('command,what', [('pub', 'message'), ('call', 'request')])
@pytest.mark.parametrize('value', ['NaN', '{"n":Infinity}', '{"n":[-Infinity]}', '{"n":1e9999}'])
def test_nonfinite_json_fails_before_connecting(capsys, monkeypatch, command, what, value):
    monkeypatch.delenv('LAMP', raising=False)
    code, out, err = lm(capsys, command, 'demo/test', value, '--json')
    assert code == 2 and json.loads(out)['exit'] == 2
    assert f'the {what} must be JSON: use finite numbers or null' in err
    assert 'Traceback' not in err


@pytest.mark.parametrize('command', ['pub', 'call'])
def test_deep_json_is_a_usage_error_with_a_fix(capsys, monkeypatch, command):
    monkeypatch.delenv('LAMP', raising=False)
    code, out, err = lm(capsys, command, 'demo/test', '[' * 10000 + '0' + ']' * 10000)
    assert (code, out) == (2, '')
    assert 'use fewer nested arrays or objects' in err
    assert 'Traceback' not in err
