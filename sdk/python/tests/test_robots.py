"""Discovery and selection only talk to local test bridges."""
from contextlib import closing
import json

import pytest

from pai import cli, robots
from pai.testing import lamp_bridge


@pytest.fixture(autouse=True)
def isolated(monkeypatch, tmp_path):
    monkeypatch.setenv("XDG_CONFIG_HOME", str(tmp_path))
    monkeypatch.delenv("ROBOT", raising=False)
    monkeypatch.setenv("LAMP", "ignored.local")


def test_discovery_is_read_only_and_deduplicated(monkeypatch, capsys):
    with closing(lamp_bridge(metadata={"robot_kind": "reachy-mini"})) as bridge:
        addr = f"127.0.0.1:{bridge.port}"
        monkeypatch.setattr(cli, "_lamps_here", lambda: [("mini.local", addr)] * 2)
        assert cli.main(["robots", "--json"]) == 0
        assert json.loads(capsys.readouterr().out) == [
            {"name": "mini.local", "address": addr, "kind": "reachy-mini"}
        ]
        assert not bridge.calls and not robots.selected()


def test_empty_discovery_checks_setup_and_network(monkeypatch, capsys):
    monkeypatch.setattr(cli, "_lamps_here", lambda: [])
    assert cli.main(["robots"]) == 0
    assert capsys.readouterr().err == "Looking for robots... failed\n\n  No robots found on this network.\n  Check setup and Wi-Fi.\n\nTry:\n  pai sim --background\n"


def test_saved_robot_and_explicit_overrides(monkeypatch, capsys):
    def target(*argv):
        args = cli._parser().parse_args(list(argv))
        cli._explicit_target(args)
        return cli._destination(args)

    assert target("ls") == ""
    with closing(lamp_bridge()) as bridge:
        addr = f"127.0.0.1:{bridge.port}"
        assert cli.main(["use", addr, "--json"]) == 0
        assert json.loads(capsys.readouterr().out) == {"robot": addr, "kind": "unknown", "overridden": False}
        assert target("ls") == addr
        monkeypatch.setenv("ROBOT", "desk")
        assert target("ls") == "desk.local"
        assert target("--robot", "mini", "ls") == "mini.local"
        assert target("skill", "ls", "--robot", "mini") == "mini.local"
        assert target("doctor", "other") == "other.local"
        assert robots.selected() == addr
        assert cli.main(["use", "--clear"]) == 0
        assert not robots.selected()


def test_ambiguous_name_keeps_previous_selection(monkeypatch):
    robots.save("old.local")
    monkeypatch.setattr(robots.socket, "getaddrinfo", lambda *a, **kw: [
        (None, None, None, None, (addr, 8765)) for addr in ("192.0.2.1", "192.0.2.2")
    ])
    with pytest.raises(ValueError, match="multiple addresses"):
        robots.choose("mini")
    assert robots.selected() == "old.local"


def test_hello_without_body_never_moves(capsys):
    with closing(lamp_bridge(metadata={"robot_kind": "cart"})) as bridge:
        bridge.remove_service("body/mood")
        assert cli.main(["hello", "--robot", f"127.0.0.1:{bridge.port}", "--json"]) == 0
        assert json.loads(capsys.readouterr().out)["moved"] is False
        assert not bridge.calls


def _bridge_whose_body_socket_is_gone(metadata):
    """A bridge that offers body/mood, as the product's does on every robot, and answers it
    "no such socket", as when the body program's socket isn't there."""
    def no_body(request):
        raise RuntimeError("no such socket")

    bridge = lamp_bridge(metadata=metadata)
    bridge.remove_service("body/mood")
    bridge.add_topic("body/gesture", "pai_msgs/BodyGesture", kind="event")
    bridge.add_service("body/mood", no_body)
    return bridge


def test_hello_on_a_bridge_that_offers_a_body_it_lacks_never_fails(capsys):
    """On a bodiless Intern the product's bridge answers body/mood "no such socket" (#11086):
    connected, nothing moved, not an error."""
    with closing(_bridge_whose_body_socket_is_gone({"robot_kind": "intern"})) as bridge:
        at = f"127.0.0.1:{bridge.port}"
        assert cli.main(["hello", "--robot", at, "--json"]) == 0
        assert json.loads(capsys.readouterr().out) == {"robot": at, "address": at, "moved": False}
        assert cli.main(["hello", "--robot", at]) == 0
        assert "cannot nod" in capsys.readouterr().err


@pytest.mark.parametrize("metadata", [{"robot_kind": "lamp"}, {}])
def test_hello_on_a_lamp_whose_body_is_down_fails(capsys, metadata):
    """A lamp has a body, and a robot that doesn't say its kind may: "no such socket" there means
    its body program has stopped, failed or is restarting, so hello fails and says so, never
    "cannot nod" (#11450's review)."""
    with closing(_bridge_whose_body_socket_is_gone(metadata)) as bridge:
        at = f"127.0.0.1:{bridge.port}"
        assert cli.main(["hello", "--robot", at, "--json"]) != 0
        said = json.loads(capsys.readouterr().out)
        assert said.get("moved") is None and "body program isn't answering" in said["error"]
        assert cli.main(["hello", "--robot", at]) != 0
        err = capsys.readouterr().err
        assert "body program isn't answering" in err and "cannot nod" not in err


@pytest.mark.parametrize("argv", [["--lamp", "desk", "ls"], ["--robot", "a", "ls", "--robot", "b"]])
def test_invalid_targets_are_usage_errors(argv):
    with pytest.raises(SystemExit) as error:
        cli.main(argv)
    assert error.value.code == 2


def test_with_no_robot_named_or_saved_the_one_simulator_here_is_used(monkeypatch, capsys):
    """The front page's first try: pai sim --background, then pai say with no export ROBOT."""
    def target(*argv):
        args = cli._parser().parse_args(list(argv))
        cli._explicit_target(args)
        return cli._destination(args)

    monkeypatch.setattr(robots, "simulator", lambda: "127.0.0.1:8765")
    assert target("ls") == "127.0.0.1:8765"
    assert capsys.readouterr().err == ""
    monkeypatch.setenv("ROBOT", "lamp-1a2b.local")  # ROBOT comes first
    assert target("ls") == "lamp-1a2b.local"
    monkeypatch.delenv("ROBOT")
    robots.save("lamp-3c4d.local")  # then the saved robot
    assert target("ls") == "lamp-3c4d.local"
    assert "simulated" not in capsys.readouterr().err


def test_simulator_is_the_one_running_and_none_when_several_or_none(monkeypatch):
    from pai import sim_background
    for running, expected in (
        ([], ""),
        ([{"robot": "remote.local:8765", "where": "terminal"}], ""),
        ([{"robot": "127.0.0.1:8765", "where": "background"}], "127.0.0.1:8765"),
        ([{"robot": "127.0.0.1:8765", "where": "background"}, {"robot": "127.0.0.1:8765", "where": "terminal"}],
         "127.0.0.1:8765"),
        ([{"robot": "127.0.0.1:8765", "where": "background"}, {"robot": "127.0.0.1:8770", "where": "terminal"}], ""),
    ):
        monkeypatch.setattr(sim_background, "running", lambda port=None, found=running: found)
        assert robots.simulator() == expected

    def starting(port=None):
        raise sim_background.SimFailed("a background pai sim is starting: try again in a moment")
    monkeypatch.setattr(sim_background, "running", starting)
    assert robots.simulator() == ""


def test_no_robot_anywhere_says_how_to_start_the_simulated_one(capsys):
    assert cli.main(["ls"]) != 0
    assert "pai sim --background" in capsys.readouterr().err
