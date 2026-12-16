"""What a newcomer's first hour showed: bad numbers and ports say what is wrong, in words."""

from __future__ import annotations

import math
import time

import pytest
from conftest import FakeApps
from test_cli import at, run_cli  # noqa: F401  (the fixture and the runner)

import pai
from pai import cli


@pytest.mark.parametrize("bad", [0, -1, -0.5, math.nan, math.inf, True, "5"])
def test_a_timeout_that_is_no_number_of_seconds_is_a_value_error_naming_it(bridge, bad):
    with pai.connect("127.0.0.1", bridge.port) as robot:
        for ask in (
            lambda: robot.call("voice/say", {"text": "x"}, timeout=bad),
            lambda: robot.say("x", timeout=bad),
            lambda: robot.gesture("nod", timeout=bad),
            lambda: robot.move([[0, 0, 0, 0, 0]] * 2, timeout=bad),
            lambda: robot.latest("room/presence", timeout=bad),
        ):
            with pytest.raises(ValueError, match="timeout is a number of seconds above 0"):
                ask()
    with pytest.raises(ValueError, match="timeout is a number of seconds above 0"):
        pai.connect("127.0.0.1", bridge.port, timeout=bad)


def test_none_still_waits_for_ever_where_it_always_did(bridge):
    with pai.connect("127.0.0.1", bridge.port) as robot:
        pai.client._check_timeout(None)
        with pytest.raises(ValueError):
            pai.connect("127.0.0.1", bridge.port, timeout=None)
        assert robot.closed is False


@pytest.mark.parametrize("port", ["-5", "99999", "abc", "1.5"])
def test_pai_sim_with_a_port_that_is_none_is_a_usage_error_not_a_traceback(capsys, port):
    with pytest.raises(SystemExit) as stopped:
        cli.main(["sim", "--port", port])
    assert stopped.value.code == 2
    assert "is not a port" in capsys.readouterr().err


def test_pai_echo_of_a_topic_nobody_says_yet_says_it_is_waiting(capsys, at):  # noqa: F811
    code, out, err = run_cli(capsys, "echo", "nope/never", "--seconds", "0.5", "--robot", at)
    assert "no topic 'nope/never' on this robot yet" in err
    assert "pai ls --topics lists what there is" in err  # a command that exists


def test_pai_echo_with_a_name_near_it_says_no_topic_once(capsys, caplog, bridge, at):  # noqa: F811
    bridge.add_topic("demo/team", kind="event")
    time.sleep(0.3)
    code, out, err = run_cli(capsys, "echo", "demo/team_event", "--seconds", "0.5", "--robot", at)
    said = err + caplog.text
    assert said.count("no topic 'demo/team_event'") == 1 and "did you mean" in said, said


def test_a_deploy_over_a_program_says_it_replaced_it(capsys, bridge, at, tmp_path):  # noqa: F811
    FakeApps(bridge)
    (tmp_path / "heart_beat.py").write_text("pass\n")
    (tmp_path / "heart-beat.py").write_text("pass\n")
    code, out, err = run_cli(capsys, "deploy", str(tmp_path / "heart_beat.py"), "--robot", at)
    assert code == 0 and "replaced" not in out, (out, err)
    code, out, err = run_cli(capsys, "deploy", str(tmp_path / "heart-beat.py"), "--robot", at)
    assert code == 0 and "replaced the program heart-beat that was there" in out, (out, err)


def test_deploys_name_takes_an_underscore_as_a_file_name_does(capsys, bridge, at, tmp_path):  # noqa: F811
    FakeApps(bridge)
    (tmp_path / "beat.py").write_text("pass\n")
    code, out, err = run_cli(capsys, "deploy", str(tmp_path / "beat.py"), "--name", "my_beat", "--robot", at)
    assert code == 0 and "deployed my-beat" in out, (out, err)
    with pai.connect("127.0.0.1", bridge.port) as robot:
        assert robot.deploy(tmp_path / "beat.py", name="other_beat")["name"] == "other-beat"


@pytest.mark.parametrize("flags", [[], ["--json"]])
def test_pai_call_exits_1_when_the_service_answers_ok_false(capsys, bridge, at, flags):  # noqa: F811
    bridge.add_service("actions/refuses", lambda request: {"ok": False, "error": "That is not a colour my light can show."})
    time.sleep(0.3)
    code, out, err = run_cli(capsys, "call", "actions/refuses", "{}", "--robot", at, *flags)
    assert code == 1 and "not a colour" in out + err


def test_with_robot_set_the_not_connected_error_says_to_call_connect(monkeypatch):
    monkeypatch.setenv("ROBOT", "127.0.0.1:28999")
    with pytest.raises(pai.NotConnected, match=r"call pai.connect\(\) first \(it takes 127.0.0.1:28999 from ROBOT\)"):
        pai.topics()
