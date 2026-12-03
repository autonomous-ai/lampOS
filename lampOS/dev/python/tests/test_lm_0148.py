"""0.1.48, from the product owner's walk through the guide (3 Dec, evening): think fast says its answer only
when asked; the lamp as a plain argument wherever a command takes nothing else; a group of services lists
itself; and a Mac shell under tmux or SSH is told the SSH tunnel round Local Network."""

from __future__ import annotations

import errno
import logging

import lamp
from lamp import cli


def lm(capsys, *argv: str) -> tuple[int, str, str]:
    code = cli.main(list(argv))
    out, err = capsys.readouterr()
    return code, out, err


def answers(bridge, text: str = "Rest your eyes for a minute.", outcome: str = "spoken") -> list[dict]:
    """think/fast answering ``text``; voice/say answering ``outcome``: what it was asked to say."""
    said: list[dict] = []
    for service in ("think/fast", "voice/say"):
        bridge.remove_service(service)
    bridge.add_service("think/fast", lambda request: {"text": text})
    bridge.add_service("voice/say", lambda request: said.append(request) or {"outcome": outcome, **({"why": "the lamp is muted"} if outcome != "spoken" else {})})
    return said


def test_think_fast_says_its_answer_only_when_asked(bridge, caplog):
    said: list[dict] = []
    voice = {"outcome": "spoken"}
    for service in ("think/fast", "voice/say"):
        bridge.remove_service(service)
    bridge.add_service("think/fast", lambda request: {"text": "Rest your eyes for a minute."})
    bridge.add_service("voice/say", lambda request: said.append(request) or dict(voice))
    with lamp.connect(f"127.0.0.1:{bridge.port}"):
        assert lamp.think_fast("A tip for a tired developer") == "Rest your eyes for a minute."
        assert said == []  # text only, as ever
        assert lamp.think_fast("A tip for a tired developer", say=True) == "Rest your eyes for a minute."
        assert said == [{"text": "Rest your eyes for a minute.", "exact": True}]  # word for word
        voice.update(outcome="muted", why="the lamp is muted")
        with caplog.at_level(logging.WARNING, logger="lamp"):
            assert lamp.think_fast("Another", say=True) == "Rest your eyes for a minute."  # the text all the same
    assert "think fast's answer wasn't said" in caplog.text and "muted" in caplog.text


def test_lm_fast_says_it_with_say_and_fails_when_the_lamp_doesnt(bridge, capsys):
    at = f"127.0.0.1:{bridge.port}"
    said = answers(bridge)
    assert lm(capsys, "fast", "A tip", "--lamp", at) == (0, "Rest your eyes for a minute.\n", "")
    assert said == []
    assert lm(capsys, "fast", "A tip", "--say", "--lamp", at) == (0, "Rest your eyes for a minute.\n", "")
    assert said == [{"text": "Rest your eyes for a minute.", "exact": True}]
    answers(bridge, outcome="muted")
    assert lm(capsys, "fast", "A tip", "--say", "--lamp", at) == (
        1, "Rest your eyes for a minute.\n", "lm: the lamp didn't say it: muted (the lamp is muted)\n")


def test_a_command_that_takes_nothing_else_takes_the_lamp_plainly(bridge, capsys):
    at = f"127.0.0.1:{bridge.port}"
    for command in (["doctor"], ["ls"], ["apps"], ["mirror", "--no-open"]):
        bridge.add_service("apps/list", lambda request: [])
        assert lm(capsys, *command, at) == lm(capsys, *command, "--lamp", at), command
    code, _, err = lm(capsys, "doctor", at, "--lamp", "lamp-1a2b.local")
    assert (code, err) == (2, f"lm: two lamps: {at} and --lamp lamp-1a2b.local; name one\n")


def test_lm_call_on_a_group_lists_its_services(bridge, capsys):
    at = f"127.0.0.1:{bridge.port}"
    for service in ("skills/call", "skills/list", "skills/push"):
        bridge.add_service(service, lambda request: {"ok": True})
    code, out, _ = lm(capsys, "call", "skills", "--lamp", at)
    assert (code, out.splitlines()) == (0, [
        "skills/call", "skills/list", "skills/push",
        "skills is a group of services, not one: call one by its whole name, as lm call skills/call",
    ])
    code, out, _ = lm(capsys, "call", "skills/", "--json", "--lamp", at)
    assert (code, out) == (0, '{"namespace": "skills", "services": ["skills/call", "skills/list", "skills/push"]}\n')
    code, _, err = lm(capsys, "call", "nothing", "--lamp", at)  # neither a service nor a group: as before
    assert code == 1 and "nothing" in err


def test_doctor_under_tmux_or_ssh_on_a_mac_gives_the_ssh_tunnel(bridge, capsys, monkeypatch):
    at = f"127.0.0.1:{bridge.port}"

    def no_route(*args, **kwargs):
        raise OSError(errno.EHOSTUNREACH, "No route to host")

    monkeypatch.setattr(cli.socket, "create_connection", no_route)
    monkeypatch.setattr(cli, "_on_macos", lambda: True)
    for shell in ("TMUX", "SSH_CONNECTION", "SSH_TTY"):
        monkeypatch.setenv(shell, "set")
        code, out, _ = lm(capsys, "doctor", at)
        assert code == 3 and f"FAIL  {at} is out of reach: No route to host" in out
        assert ("fix: this shell runs under tmux or SSH, which macOS's Local Network can't be allowed for: in another "
                f"terminal run ssh -N -L {bridge.port}:127.0.0.1:{bridge.port} <user>@127.0.0.1, then here "
                f"export LAMP=127.0.0.1:{bridge.port}") in out, out  # its own port at both ends (0.1.49)
        monkeypatch.delenv(shell)
    code, out, _ = lm(capsys, "doctor", at)  # a terminal of its own: allow it in Local Network, as before
    assert "fix: allow your terminal (or IDE) in System Settings > Privacy & Security > Local Network" in out


def test_think_slow_asks_the_lamp_to_say_its_answer_only_when_asked(bridge, capsys):
    # #9418's contract (3 Dec, evening): think/slow takes {task, say?}; say true has the lamp say the finished
    # answer as its task news does. Sent only when asked; lm sim's agent takes and keeps it.
    from lamp.testing import FakeAgent

    agent = FakeAgent(bridge)
    at = f"127.0.0.1:{bridge.port}"
    with lamp.connect(at):
        assert lamp.think_slow("Check tomorrow's weather", timeout=10) == "Sunny tomorrow, 24 C."
        assert lamp.think_slow("Check tomorrow's weather", timeout=10, say=True) == "Sunny tomorrow, 24 C."
    assert agent.says == [False, True]
    capsys.readouterr()
    assert lm(capsys, "slow", "Check tomorrow's weather", "--say", "--lamp", at)[0] == 0
    assert lm(capsys, "slow", "Check tomorrow's weather", "--lamp", at)[0] == 0
    assert agent.says == [False, True, True, False]


def test_think_slow_say_on_a_bridge_from_before_it_asks_again_without(bridge):
    # A bridge before {task, say} refuses the field before handing anything over, and its lamp says the
    # answer anyway: the task goes again as {task}, once. Without say, nothing changes.
    from lamp.testing import FakeAgent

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
    with lamp.connect(f"127.0.0.1:{bridge.port}"):
        assert lamp.think_slow("Check tomorrow's weather", timeout=10, say=True) == "Sunny tomorrow, 24 C."
    assert asked == [{"task": "Check tomorrow's weather", "say": True}, {"task": "Check tomorrow's weather"}]
