"""First-run output on a terminal and through a pipe, without a browser or network."""

import io
import json
import sys
from types import SimpleNamespace

import pytest

from pai import cli, robots, sim_background, terminal


@pytest.fixture
def tty(monkeypatch, capsys):
    monkeypatch.delenv("NO_COLOR", raising=False)
    monkeypatch.delenv("SSH_CONNECTION", raising=False)
    monkeypatch.delenv("ROBOT", raising=False)
    monkeypatch.setattr(robots, "selected", lambda: "")
    monkeypatch.setattr(sim_background, "running", lambda: [{"robot": "127.0.0.1:8765"}])
    monkeypatch.setattr(type(sys.stdout), "isatty", lambda self: True)
    monkeypatch.setattr(sim_background, "start", lambda _: ({"robot": "127.0.0.1:8765", "log": "/private/log"}, True))


def test_first_two_commands(tty, monkeypatch, capsys):
    assert cli.main(["sim", "--background"]) == 0
    out, err = capsys.readouterr()
    assert not err
    assert out == ("Starting your virtual lamp... done\n\n"
                   "Watch it in your browser:\n  \033[1mpai mirror\033[0m\n"
                   "\nStop it:\n  \033[1mpai sim stop\033[0m\n")
    monkeypatch.setattr(cli, "_reach", lambda *args: SimpleNamespace(address="127.0.0.1", error=None))
    monkeypatch.setattr(cli.webbrowser, "open", lambda url: True)
    assert cli.main(["mirror"]) == 0
    assert capsys.readouterr() == ("Opening Mirror for your virtual lamp... done\n\nIf your browser didn't open, go to:\n  http://127.0.0.1:8765/\n", "")
    monkeypatch.setattr(cli.webbrowser, "open", lambda url: False)
    for args in (["mirror"], ["mirror", "--no-open"]):
        assert cli.main(args) == 0
        assert capsys.readouterr() == ("Open Mirror in your browser:\n  http://127.0.0.1:8765/\n", "")


def test_no_color_and_json_on_a_terminal(tty, monkeypatch, capsys):
    monkeypatch.setenv("NO_COLOR", "")
    assert cli.main(["sim", "--background"]) == 0
    out, err = capsys.readouterr()
    assert not err and "\033" not in out and "ROBOT" not in out
    assert "Watch it in your browser:\n  pai mirror\n\nStop it:\n  pai sim stop\n" in out
    monkeypatch.delenv("NO_COLOR")
    assert cli.main(["sim", "--background", "--json"]) == 0
    out, err = capsys.readouterr()
    assert not err and json.loads(out) == {"robot": "127.0.0.1:8765", "log": "/private/log"}


def test_names_and_choice(tty, monkeypatch, capsys):
    monkeypatch.setattr(cli, "_lamps_here", lambda: [("lamp-1a2b.local", "192.0.2.5"), ("mini.local", "192.0.2.6")])
    monkeypatch.setattr(robots, "identify", lambda _: "lamp")
    assert cli.main(["robots"]) == 0
    assert capsys.readouterr() == ("Looking for robots... done\n\nFound 2 robots on your network:\n\n"
                                   "  \033[1mlamp-1a2b\033[0m\n  \033[1mmini\033[0m\n\n"
                                   "Connect to yours (its name is on the label):\n  \033[1mpai use lamp-xxxx\033[0m\n", "")
    monkeypatch.setattr(robots, "choose", lambda _: ("mini.local", "lamp"))
    assert cli.main(["use", "mini"]) == 0
    assert capsys.readouterr() == ("Selecting \033[1mmini\033[0m... done\n\n"
                                   "Watch it in your browser:\n  \033[1mpai mirror\033[0m\n", "")


def test_bold_follows_the_stream_and_home_is_short(tty, monkeypatch, capsys, tmp_path):
    monkeypatch.setenv("HOME", str(tmp_path))
    monkeypatch.setenv("USERPROFILE", str(tmp_path))
    monkeypatch.setattr(sys.stdout, "isatty", lambda: False)
    assert cli.main(["sim", "--background"]) == 0
    out, err = capsys.readouterr()
    assert out == cli._robot_line("127.0.0.1:8765") + "\n"
    assert "\033[1mpai mirror\033[0m" in err
    terminal.problem(1, "Starting", f"Cannot read {tmp_path / 'lamp'}", "pai doctor")
    out, err = capsys.readouterr()
    assert not out and "~" in err and str(tmp_path) not in err and err.count("Try:") == 1


def test_legacy_console():
    stream = io.TextIOWrapper(io.BytesIO(), encoding="cp1252")
    terminal.detail("Ready.", stream)
    assert stream.buffer.getvalue().splitlines() == [b"  Ready."]


def test_mirror_shows_the_saved_name_and_resolved_link(tty, monkeypatch, capsys):
    monkeypatch.setattr(robots, "selected", lambda: "lamp-1a2b.local")
    monkeypatch.setattr(cli, "_reach", lambda *args: SimpleNamespace(address="192.0.2.5", error=None))
    monkeypatch.setattr(cli.webbrowser, "open", lambda url: True)
    assert cli.main(["mirror"]) == 0
    assert capsys.readouterr() == ("Opening Mirror for \033[1mlamp-1a2b\033[0m... done\n\n"
                                   "If your browser didn't open, go to:\n  http://192.0.2.5:8765/\n", "")
    assert cli.main(["sim", "--background"]) == 0
    assert "pai mirror 127.0.0.1:8765" in capsys.readouterr().out


def test_sim_failure_has_a_log_and_one_retry(tty, monkeypatch, capsys, tmp_path):
    def fail(_):
        raise sim_background.StartFailed("no simulated robot on port 8765", tmp_path / "sim.log")

    monkeypatch.setattr(sim_background, "start", fail)
    assert cli.main(["sim", "--background"]) == 1
    assert capsys.readouterr() == ("", f"Starting your virtual lamp... failed\n\n  Log: {tmp_path / 'sim.log'}\n\n"
                                   "Try:\n  \033[1mpai sim\033[0m\n")
    assert cli.main(["sim", "--background", "--json"]) == 1
    out, _ = capsys.readouterr()
    assert json.loads(out) == {
        "error": f"no background simulated robot: it did not start: no simulated robot on port 8765 ({tmp_path / 'sim.log'})",
        "exit": 1,
    }
