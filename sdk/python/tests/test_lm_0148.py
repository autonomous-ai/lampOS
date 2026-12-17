"""0.1.48, from the product owner's walk through the guide (3 Dec, evening): think fast says its answer only
when asked; the robot as a plain argument wherever a command takes nothing else; a group of services lists
itself; and a Mac shell under tmux or SSH is told the SSH tunnel round Local Network."""

from __future__ import annotations

import errno
import logging

import pai
from pai import cli
from pai.testing import ANSWER


def run_cli(capsys, *argv: str) -> tuple[int, str, str]:
    code = cli.main(list(argv))
    out, err = capsys.readouterr()
    return code, out, err


def answers(bridge, text: str = "Rest your eyes for a minute.", outcome: str = "spoken") -> list[dict]:
    """think/fast answering ``text``; voice/say answering ``outcome``: what it was asked to say."""
    said: list[dict] = []
    for service in ("think/fast", "voice/say"):
        bridge.remove_service(service)
    bridge.add_service("think/fast", lambda request: {"text": text})
    bridge.add_service("voice/say", lambda request: said.append(request) or {"outcome": outcome, **({"why": "the robot is muted"} if outcome != "spoken" else {})})
    return said


def test_think_fast_says_its_answer_only_when_asked(bridge, caplog):
    said: list[dict] = []
    voice = {"outcome": "spoken"}
    for service in ("think/fast", "voice/say"):
        bridge.remove_service(service)
    bridge.add_service("think/fast", lambda request: {"text": "Rest your eyes for a minute."})
    bridge.add_service("voice/say", lambda request: said.append(request) or dict(voice))
    with pai.connect(f"127.0.0.1:{bridge.port}"):
        assert pai.think_fast("A tip for a tired developer") == "Rest your eyes for a minute."
        assert said == []  # text only, as ever
        assert pai.think_fast("A tip for a tired developer", say=True) == "Rest your eyes for a minute."
        assert said == [{"text": "Rest your eyes for a minute.", "exact": True}]  # word for word
        voice.update(outcome="muted", why="the robot is muted")
        with caplog.at_level(logging.WARNING, logger="pai"):
            assert pai.think_fast("Another", say=True) == "Rest your eyes for a minute."  # the text all the same
    assert "think fast's answer wasn't said" in caplog.text and "muted" in caplog.text


def test_lm_fast_says_it_with_say_and_fails_when_the_lamp_doesnt(bridge, capsys):
    at = f"127.0.0.1:{bridge.port}"
    said = answers(bridge)
    assert run_cli(capsys, "fast", "A tip", "--robot", at) == (0, "Rest your eyes for a minute.\n", "")
    assert said == []
    assert run_cli(capsys, "fast", "A tip", "--say", "--robot", at) == (0, "Rest your eyes for a minute.\n", "")
    assert said == [{"text": "Rest your eyes for a minute.", "exact": True}]
    answers(bridge, outcome="muted")
    assert run_cli(capsys, "fast", "A tip", "--say", "--robot", at) == (
        1, "Rest your eyes for a minute.\n", "pai: the robot didn't say it: muted (the robot is muted)\n")


def test_a_command_that_takes_nothing_else_takes_the_lamp_plainly(bridge, capsys):
    at = f"127.0.0.1:{bridge.port}"
    for command in (["doctor"], ["ls"], ["apps"], ["mirror", "--no-open"]):
        bridge.add_service("apps/list", lambda request: [])
        assert run_cli(capsys, *command, at) == run_cli(capsys, *command, "--robot", at), command
    code, _, err = run_cli(capsys, "doctor", at, "--robot", "lamp-1a2b.local")
    assert (code, err) == (2, f"Checking your robot... failed\n\n  two robots: {at} and --robot lamp-1a2b.local\n\nTry:\n  pai robots\n")


def test_lm_call_on_a_group_lists_its_services(bridge, capsys):
    at = f"127.0.0.1:{bridge.port}"
    for service in ("skills/call", "skills/list", "skills/push"):
        bridge.add_service(service, lambda request: {"ok": True})
    code, out, _ = run_cli(capsys, "call", "skills", "--robot", at)
    assert (code, out.splitlines()) == (0, [
        "skills/call", "skills/list", "skills/push",
        "skills is a group of services, not one: call one by its whole name, as pai call skills/call",
    ])
    code, out, _ = run_cli(capsys, "call", "skills/", "--json", "--robot", at)
    assert (code, out) == (0, '{"namespace": "skills", "services": ["skills/call", "skills/list", "skills/push"]}\n')
    code, _, err = run_cli(capsys, "call", "nothing", "--robot", at)  # neither a service nor a group: as before
    assert code == 1 and "nothing" in err


def test_doctor_under_tmux_or_ssh_on_a_mac_gives_the_ssh_tunnel(bridge, capsys, monkeypatch):
    at = f"127.0.0.1:{bridge.port}"

    def no_route(*args, **kwargs):
        raise OSError(errno.EHOSTUNREACH, "No route to host")

    monkeypatch.setattr(cli.socket, "create_connection", no_route)
    monkeypatch.setattr(cli, "_on_macos", lambda: True)
    for shell in ("TMUX", "SSH_CONNECTION", "SSH_TTY"):
        monkeypatch.setenv(shell, "set")
        code, out, _ = run_cli(capsys, "doctor", at)
        assert code == 3 and f"  {at} is out of reach: No route to host" in out
        assert ("  this shell runs under tmux or SSH, which macOS's Local Network can't be allowed for: in another "
                f"terminal run ssh -N -L {bridge.port}:127.0.0.1:{bridge.port} <user>@127.0.0.1, then here "
                f"export ROBOT=127.0.0.1:{bridge.port}") in out, out  # its own port at both ends (0.1.49)
        monkeypatch.delenv(shell)
    code, out, _ = run_cli(capsys, "doctor", at)  # a terminal of its own: allow it in Local Network, as before
    assert "  allow your terminal (or IDE) in System Settings > Privacy & Security > Local Network" in out


def test_think_slow_asks_the_lamp_to_say_its_answer_only_when_asked(bridge, capsys):
    # #9418's contract (3 Dec, evening): think/slow takes {task, say?}; say true has the robot say the finished
    # answer as its task news does. Sent only when asked; pai sim's agent takes and keeps it.
    from pai.testing import FakeAgent

    agent = FakeAgent(bridge)
    at = f"127.0.0.1:{bridge.port}"
    with pai.connect(at):
        assert pai.think_slow("Check tomorrow's weather", timeout=10) == ANSWER
        assert pai.think_slow("Check tomorrow's weather", timeout=10, say=True) == ANSWER
    assert agent.says == [False, True]
    capsys.readouterr()
    assert run_cli(capsys, "slow", "Check tomorrow's weather", "--say", "--robot", at)[0] == 0
    assert run_cli(capsys, "slow", "Check tomorrow's weather", "--robot", at)[0] == 0
    assert agent.says == [False, True, True, False]


def test_think_slow_say_on_a_bridge_from_before_it_asks_again_without(bridge):
    # A bridge before {task, say} refuses the field before handing anything over, and its lamp says the
    # answer anyway: the task goes again as {task}, once. Without say, nothing changes.
    from pai.testing import FakeAgent

    agent = FakeAgent(bridge)
    taken = agent._start
    asked: list[dict] = []

    def older(request):
        asked.append(dict(request))
        if set(request) != {"task"}:
            raise RuntimeError("expected {task: string}")
        return taken(request)

    bridge.remove_service("think/slow")
    bridge.add_service("think/slow", older)
    with pai.connect(f"127.0.0.1:{bridge.port}"):
        assert pai.think_slow("Check tomorrow's weather", timeout=10, say=True) == ANSWER
    assert asked == [{"task": "Check tomorrow's weather", "say": True}, {"task": "Check tomorrow's weather"}]
