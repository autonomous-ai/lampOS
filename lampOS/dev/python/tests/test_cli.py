"""lm (and lampctl), the command line, against the fake bridge: what each command prints, and its
exit code: 0 ok, 1 the call failed, 2 usage, 3 can't connect."""

from __future__ import annotations

import errno
import json
import socket
import struct
import threading
import time

import pytest
from conftest import ANSWER, JOINTS, PRESENCE, FakeAgent
from fake_bridge import FakeBridge

import lamp
from lamp import cli


def test_doctor_checks_each_step_on_the_way_to_the_lamp(capsys, at):
    code, out, _ = lm(capsys, "doctor", "--lamp", at)
    lines = out.splitlines()
    assert code == 0
    assert lines[0].startswith("ok    python ") and ", websockets " in lines[0] and f", lamp {lamp.__version__}" in lines[0]
    assert lines[1:] == [
        f"ok    the lamp: {at}",
        "ok    the address is 127.0.0.1",
        f"ok    {at} takes connections",
        "ok    the bridge answers: fake lamp-bridge, foxglove.websocket.v1, 5 topics, 3 services",
        "all good: lm ls lists what the lamp has",
    ]
    code, out, _ = lm(capsys, "doctor", "--json", "--lamp", at)
    assert code == 0 and all(each["ok"] for each in json.loads(out))


def test_doctor_says_how_to_fix_a_name_that_doesnt_resolve(capsys, monkeypatch):
    def nowhere(*args, **kwargs):
        raise socket.gaierror(8, "nodename nor servname provided, or not known")

    monkeypatch.setattr(cli.socket, "getaddrinfo", nowhere)
    code, out, _ = lm(capsys, "doctor", "--lamp", "lamp-0000.local")
    assert code == 3
    assert "FAIL  lamp-0000.local doesn't resolve ([Errno 8] nodename nor servname provided, or not known)" in out
    assert "      fix: use the lamp's IP address, from lm find or your router's list of devices" in out


def test_doctor_on_a_mac_says_to_allow_local_network(capsys, at, monkeypatch):
    def no_route(*args, **kwargs):
        raise OSError(errno.EHOSTUNREACH, "No route to host")

    monkeypatch.setattr(cli.socket, "create_connection", no_route)
    monkeypatch.setattr(cli, "_on_macos", lambda: True)
    code, out, _ = lm(capsys, "doctor", "--lamp", at)
    assert code == 3
    assert f"FAIL  {at} is out of reach: No route to host" in out
    assert "fix: allow your terminal (or IDE) in System Settings > Privacy & Security > Local Network" in out


def test_doctor_says_a_closed_port_is_the_bridge_off(capsys):
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        closed = probe.getsockname()[1]
    code, out, _ = lm(capsys, "doctor", "--lamp", f"127.0.0.1:{closed}")
    assert code == 3
    assert f"FAIL  127.0.0.1:{closed} refuses connections: nothing listens there" in out
    assert "fix: the bridge is off: it runs in developer mode" in out


def test_doctor_says_a_server_that_isnt_the_bridge(capsys):
    other = FakeBridge(subprotocol=None)  # a WebSocket server, but not a Foxglove one
    try:
        code, out, _ = lm(capsys, "doctor", "--lamp", f"127.0.0.1:{other.port}")
    finally:
        other.close()
    assert code == 3
    assert "FAIL  the bridge doesn't answer:" in out and "foxglove.websocket.v1" in out
    assert "fix: port 8765 must be the lamp's bridge: lm mirror opens its page" in out


def test_doctor_without_a_lamp_says_lm_find(capsys, monkeypatch):
    monkeypatch.delenv("LAMP", raising=False)
    code, out, _ = lm(capsys, "doctor")
    assert code == 2
    assert "FAIL  no lamp given\n      fix: lm find lists the lamps here" in out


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
    assert (code, out, err) == (1, "", "lm: no message on voice/heard within 0.3 s\n")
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
    # RD-4: `lm echo rosdev/mirror --timeout 25` said "no topic" after 2.8 s; lm hz after 0.2 s.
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
    assert (code, err) == (1, "lm: no topic 'qq/zz' on this lamp; lm ls --topics lists them\n")


def test_usage_errors_are_one_line_and_exit_2_before_anything_connects(capsys, monkeypatch):
    # RD-3: `lm move ... --step-ms 0` and `lm slow ''` crashed with a traceback, after connecting.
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
        assert err == f"lm: {said}\n" or (err.startswith("lm: ") and said in err and err.count("\n") == 1), (argv, err)


def test_a_value_the_library_refuses_is_usage_not_a_traceback(capsys, bridge, at):
    # Any ValueError is a usage error: here a message JSON can't carry (NaN), refused unsent.
    code, out, err = lm(capsys, "pub", "my/hello", "NaN", "--lamp", at)
    assert (code, out) == (2, "") and err.startswith("lm: the message must be JSON") and err.count("\n") == 1
    assert bridge.published == []


def test_a_timeout_or_seconds_not_above_0_is_usage(capsys):
    for argv in (["echo", "a/b", "--timeout", "0"], ["hz", "a/b", "--seconds", "-1"], ["call", "a/b", "--timeout", "nan"]):
        with pytest.raises(SystemExit) as raised:
            cli.main(argv)
        assert raised.value.code == 2
        assert "is not a number of seconds above 0" in capsys.readouterr().err


def test_pub_puts_a_message_on_the_bus_and_bad_json_is_usage(capsys, bridge, at):
    assert lm(capsys, "pub", "my/hello", '{"n": 1}', "--lamp", at) == (0, "sent on my/hello\n", "")
    bridge.wait_for(lambda: bridge.published == [("my/hello", {"n": 1})])
    code, out, err = lm(capsys, "pub", "my/hello", "{n: 1}", "--lamp", at)
    assert (code, out) == (2, "") and err.startswith("lm: the message is not JSON")


def test_call_prints_the_answer_and_says_what_failed(capsys, bridge, at):
    assert lm(capsys, "call", "voice/say", '{"text": "Hi"}', "--lamp", at) == (0, "outcome: spoken\n", "")
    assert lm(capsys, "call", "voice/say", '{"text": "Hi"}', "--json", "--lamp", at) == (0, '{"outcome": "spoken"}\n', "")
    assert bridge.calls == [("voice/say", {"text": "Hi"})] * 2

    def no_socket(request):
        raise RuntimeError("no such socket")

    bridge.add_service("lamp/socket", no_socket)
    code, _, err = lm(capsys, "call", "lamp/socket", '{"path": "/run/x.sock"}', "--lamp", at)
    assert (code, err) == (1, "lm: lamp/socket failed: no such socket\n")
    code, _, err = lm(capsys, "call", "voice/sya", "--lamp", at)
    assert code == 1 and "did you mean 'voice/say'" in err
    code, _, err = lm(capsys, "call", "voice/say", '"Hi"', "--lamp", at)
    assert code == 2 and "a JSON object" in err


def test_fast_and_slow_think(capsys, bridge, at):
    assert lm(capsys, "fast", "A warm hello", "--lamp", at) == (0, "Time for a short walk.\n", "")
    FakeAgent(bridge)
    code, out, _ = lm(capsys, "slow", "Check tomorrow's weather", "--lamp", at)
    assert (code, out) == (0, f"step 1: call web_search\nstep 2: reply\n{ANSWER}\n")


def test_slow_says_a_failed_task_with_exit_1(capsys, bridge, at):
    FakeAgent(bridge, end="failed", error="not_sent")
    code, _, err = lm(capsys, "slow", "Check tomorrow's weather", "--lamp", at)
    assert (code, err) == (1, "lm: the lamp's agent failed on task 42: not_sent\n")


def test_move_sends_degrees_as_the_bodys_counts(capsys, bridge, at):
    code, out, _ = lm(capsys, "move", "[[0,0,0,0,0],[12,0,0,0,0],[0,0,0,0,0]]", "--step-ms", "750", "--name", "look-up", "--lamp", at)
    assert (code, out) == (0, "sent: true\n")
    frames = [[0, 0, 0, 0, 0], [-137, 0, 0, 0, 0], [0, 0, 0, 0, 0]]
    assert bridge.calls == [("body/mood", {"move": {"name": "look-up", "step_ms": 750, "frames": frames}})]


def test_a_bad_move_is_usage_before_anything_connects(capsys, monkeypatch):
    monkeypatch.delenv("LAMP", raising=False)  # no lamp is needed to say the frames are wrong
    code, _, err = lm(capsys, "move", "[[0,0,0,0]]")
    assert code == 2 and "frame 0 has 4 values, not 5" in err
    code, _, err = lm(capsys, "move", "nod")
    assert code == 2 and "the frames is not JSON" in err


def test_mirror_opens_the_lamps_page(capsys, at, monkeypatch):
    opened = []
    monkeypatch.setattr(cli.webbrowser, "open", opened.append)
    assert lm(capsys, "mirror", "--lamp", at) == (0, f"http://{at}/\n", "")
    assert opened == [f"http://{at}/"]


def test_cant_connect_is_exit_3_and_no_lamp_is_usage(capsys, monkeypatch):
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        closed = probe.getsockname()[1]
    code, out, err = lm(capsys, "ls", "--lamp", f"127.0.0.1:{closed}")
    assert (code, out) == (3, "") and err.startswith("lm: could not connect to the lamp's bridge at ws://127.0.0.1:")
    assert err.count("\n") == 1  # one sentence
    assert lm(capsys, "mirror", "--lamp", f"127.0.0.1:{closed}")[0] == 3
    monkeypatch.delenv("LAMP", raising=False)
    code, _, err = lm(capsys, "ls")
    assert code == 2 and err == "lm: which lamp? Give --lamp lamp-xxxx.local, or set LAMP; lm find lists the lamps here\n"


def test_a_command_line_argparse_refuses_is_exit_2(capsys):
    with pytest.raises(SystemExit) as raised:
        cli.main(["topic", "list"])  # no such command: it's `lm ls`
    assert raised.value.code == 2
    with pytest.raises(SystemExit) as raised:
        cli.main(["ls", "--topics", "--services"])
    assert raised.value.code == 2


def test_find_lists_what_answers_or_says_how_to_find_a_lamp(capsys, monkeypatch):
    monkeypatch.setattr(cli, "_browse", lambda seconds: [{"name": "lamp-75c9.local", "address": "192.168.1.42"}])
    assert lm(capsys, "find") == (0, "lamp-75c9.local  192.168.1.42\n", "")
    code, out, _ = lm(capsys, "find", "--json")
    assert json.loads(out) == [{"name": "lamp-75c9.local", "address": "192.168.1.42"}]
    monkeypatch.setattr(cli, "_browse", lambda seconds: [])
    code, out, err = lm(capsys, "find")
    assert (code, out) == (1, "") and "lamp-75c9.local" in err and err.count("\n") == 1


def _name(name: str) -> bytes:
    return b"".join(bytes([len(label)]) + label.encode() for label in name.split(".")) + b"\0"


def test_an_mdns_answer_names_the_lamps_host():
    # An answer as avahi gives it for _autonomous._tcp: the PTR to the instance, then its SRV
    # (whose target ends in a pointer back to "local") and the host's address.
    header = struct.pack("!6H", 0, 0x8400, 0, 1, 0, 2)
    service = _name("_autonomous._tcp.local")
    instance = _name("lamp-75c9._autonomous._tcp.local")
    ptr = service + struct.pack("!HHIH", 12, 1, 120, len(instance)) + instance
    local_at = len(header) + service.index(b"\x05local")
    target = bytes([9]) + b"lamp-75c9" + struct.pack("!H", 0xC000 | local_at)
    srv_data = struct.pack("!HHH", 0, 0, 80) + target
    srv = instance + struct.pack("!HHIH", 33, 0x8001, 120, len(srv_data)) + srv_data
    a = _name("lamp-75c9.local") + struct.pack("!HHIH", 1, 0x8001, 120, 4) + bytes([192, 168, 1, 42])
    answer = header + ptr + srv + a
    assert cli._hosts(answer) == {"lamp-75c9.local"}
    # With no SRV, the instance's own name says the host, as avahi names it after the host.
    assert cli._hosts(struct.pack("!6H", 0, 0x8400, 0, 1, 0, 0) + ptr) == {"lamp-75c9.local"}
    assert cli._hosts(b"\x00\x01garbage") == set()
    question = cli._mdns_question("_autonomous._tcp.local")
    assert cli._read_name(question, 12) == ("_autonomous._tcp.local", 12 + len(service))
