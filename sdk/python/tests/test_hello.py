"""A chosen robot nods and speaks once. Discovery alone does neither."""

from __future__ import annotations

import json
import socket
import sys
import threading
from contextlib import closing

import pytest
from conftest import FakeBody, lamp_bridge

from pai import cli


def run_cli(capsys, *argv: str) -> tuple[int, str, str]:
    code = cli.main(list(argv))
    out, err = capsys.readouterr()
    return code, out, err


@pytest.fixture(autouse=True)
def no_lamp_set(monkeypatch):
    monkeypatch.delenv("ROBOT", raising=False)


@pytest.fixture
def body():
    bridge = lamp_bridge()
    yield bridge, FakeBody(bridge), f"127.0.0.1:{bridge.port}"
    bridge.close()
    assert bridge.violations == []


def nods(bridge) -> list:
    return [request for service, request in bridge.calls if service == "body/mood"]


def test_the_one_lamp_here_is_named_and_not_moved(capsys, monkeypatch, body):
    bridge, _, at = body
    monkeypatch.setattr(cli, "_lamps_here", lambda: [("lamp-1a2b.local", at)])
    code, out, err = run_cli(capsys, "hello")
    assert code == 2
    assert err == "Saying hello... failed\n\n  No robot moved.\n  Match the name on your label:\n  lamp-1a2b\n\nTry:\n  pai hello lamp-1a2b\n"
    assert "export ROBOT" not in out + err
    assert not bridge.calls
    code, out, _ = run_cli(capsys, "hello", "--json")
    assert code == 2 and json.loads(out)["exit"] == 2 and nods(bridge) == []


def test_installer_discovery_does_not_select_or_move_a_robot(capsys, monkeypatch, body):
    bridge, _, at = body
    monkeypatch.setenv("ROBOT", at)
    monkeypatch.setattr(cli, "_lamps_here", lambda: [("lamp-1a2b.local", at)])
    monkeypatch.setattr(cli.robots, "save", lambda *_: pytest.fail("discovery saved a choice"))
    code, out, err = run_cli(capsys, "robots", "--json")
    assert code == 0 and not err
    assert [robot["name"] for robot in json.loads(out)] == ["lamp-1a2b.local"]
    assert not bridge.calls


def test_plain_hello_nods_the_robot_chosen_with_use(capsys, monkeypatch, body):
    bridge, _, at = body
    monkeypatch.setattr(cli, "_lamps_here", lambda: pytest.fail("looked along the network"))
    assert run_cli(capsys, "use", at)[0] == 0
    assert not nods(bridge)
    code, out, err = run_cli(capsys, "hello")
    assert code == 0 and not err and "Saying hello" in out
    assert [request["gesture"] for request in nods(bridge)] == ["nod"]
    assert [request for service, request in bridge.calls if service == "voice/say"] == [{"text": "Hi!", "exact": True}]
    assert 'Try your own words:\n  pai say "Hello, world"\n' in out
    assert "pai mirror" not in out and "pai call" not in out


def test_a_lamp_named_nods_once(capsys, monkeypatch, body):
    bridge, _, at = body
    monkeypatch.setattr(cli, "_lamps_here", lambda: pytest.fail("looked along the network"))
    code, out, _ = run_cli(capsys, "hello", at)
    assert code == 0
    assert out.splitlines()[:2] == ["Saying hello to your virtual lamp... done", ""]
    assignment = f"$env:ROBOT = '{at}'" if sys.platform == "win32" else f"export ROBOT={at}"
    assert assignment in out
    assert f'pai say "Hello, world" --robot {at}' in out
    assert len(nods(bridge)) == 1 and nods(bridge)[0]["gesture"] == "nod"


def test_a_lamp_named_is_not_looked_for(capsys, monkeypatch, body):
    bridge, _, at = body
    monkeypatch.setattr(cli, "_lamps_here", lambda: pytest.fail("looked along the network"))
    code, out, _ = run_cli(capsys, "hello", at, "--json")
    assert code == 0 and json.loads(out) == {"robot": at, "address": at, "moved": True}
    monkeypatch.setenv("ROBOT", at)
    assert run_cli(capsys, "hello")[0] == 0
    assert len(nods(bridge)) == 2


def test_several_lamps_and_none_moves(capsys, monkeypatch, body):
    bridge, _, at = body
    monkeypatch.setattr(cli, "_lamps_here", lambda: [("lamp-1a2b.local", at), ("lamp-3c4d.local", at)])
    code, _, err = run_cli(capsys, "hello")
    assert code == 2
    assert err == ("Saying hello... failed\n\n  No robot moved.\n  Match the name on your label:\n"
                   "  lamp-1a2b\n  lamp-3c4d\n\nTry:\n  pai hello lamp-xxxx\n")
    assert not bridge.calls


def test_no_lamp_points_to_the_network_and_simulator(capsys, monkeypatch):
    monkeypatch.setattr(cli, "_lamps_here", lambda: [])
    code, _, err = run_cli(capsys, "hello")
    assert code == 3
    assert "robot's Wi-Fi" in err and err.endswith("Try:\n  pai sim --background\n")
    assert "Connect SDK" not in err


def test_a_nod_the_body_drops_is_not_said_as_done(capsys, monkeypatch):
    with closing(lamp_bridge()) as bridge:
        FakeBody(bridge, drop=True)
        code, out, err = run_cli(capsys, "hello", f"127.0.0.1:{bridge.port}")
    assert code == 1 and "done" not in out and err.startswith("Saying hello... failed")


def test_muted_hello_does_not_claim_success_or_retry(capsys, body):
    bridge, _, at = body
    bridge.remove_service("voice/say")
    bridge.add_service("voice/say", lambda _: {"outcome": "muted", "why": "quiet time"})
    code, out, err = run_cli(capsys, "hello", at)
    assert code == 1 and "done" not in out
    assert "It nodded" in err and "muted" in err and "quiet time" in err
    assert len(nods(bridge)) == 1
    assert len([s for s, _ in bridge.calls if s == "voice/say"]) == 1


def test_nod_only_hello_does_not_suggest_speech(capsys, body):
    bridge, _, at = body
    bridge.remove_service("voice/say")
    code, out, err = run_cli(capsys, "hello", at)
    assert code == 0 and not err and len(nods(bridge)) == 1
    assert "no voice service" in out and "pai say" not in out


def test_the_neighbours_are_this_computers_own_network_by_its_prefix(monkeypatch):
    prefix = {"192.0.2.42": 24, "198.51.101.8": 23, "10.2.3.4": 8, "100.100.100.100": 32, "203.0.113.6": 32}
    monkeypatch.setattr(cli, "_own_prefix", lambda own: prefix.get(own, 24))
    near = cli._neighbours("192.0.2.42")
    assert len(near) == 253 and "192.0.2.1" in near and "192.0.2.42" not in near
    # A /23: a robot in the other half is a neighbour too.
    both = cli._neighbours("198.51.101.8")
    assert len(both) == 509 and "198.51.100.7" in both
    # A very wide one: a /22 around this computer, no more.
    wide = cli._neighbours("10.2.3.4")
    assert len(wide) == 1021 and "10.2.0.1" in wide and "10.2.4.1" not in wide
    # No network, loopback, link-local, the shared range, and a point-to-point address.
    for none in (None, "127.0.0.1", "169.254.3.4", "100.100.100.100", "203.0.113.6"):
        assert cli._neighbours(none) == [], none


def test_the_prefix_is_read_as_linux_and_a_mac_say_it(monkeypatch):
    def says(text):
        monkeypatch.setattr(cli.subprocess, "run", lambda *a, **k: type("Ran", (), {"stdout": text})())

    says("2: eth0    inet 198.51.101.8/23 brd 198.51.101.255 scope global eth0")
    assert cli._own_prefix("198.51.101.8") == 23
    says("en0: flags=8863<UP>\n\tinet 198.51.101.8 netmask 0xfffffe00 broadcast 198.51.101.255")
    assert cli._own_prefix("198.51.101.8") == 23
    says("nothing of that address")
    assert cli._own_prefix("198.51.101.8") == 24


def test_a_bridge_is_told_from_what_is_not_one(monkeypatch):
    # All on 127.0.0.1, told apart by port: a Mac has no 127.0.0.2.
    monkeypatch.setattr(cli, "_KNOCK_SECONDS", 0.5)
    with socket.socket() as silent, socket.socket() as closed, closing(lamp_bridge()) as bridge:
        silent.bind(("127.0.0.1", 0))
        silent.listen()  # takes connections and says nothing: something else on that port
        closed.bind(("127.0.0.1", 0))  # never listens: the connection is refused
        assert cli._is_bridge("127.0.0.1", bridge.port)
        assert not cli._is_bridge("127.0.0.1", silent.getsockname()[1])
        assert not cli._is_bridge("127.0.0.1", closed.getsockname()[1])


def test_looking_keeps_the_addresses_where_a_bridge_answers(monkeypatch):
    asked = []

    def is_bridge(address: str, port: int) -> bool:
        asked.append((address, port))
        return address == "192.0.2.7"

    monkeypatch.setattr(cli, "_own_address", lambda: "192.0.2.42")
    monkeypatch.setattr(cli, "_neighbours", lambda own: ["192.0.2.6", "192.0.2.7", "192.0.2.8"])
    monkeypatch.setattr(cli, "_is_bridge", is_bridge)
    monkeypatch.setattr(cli, "_lamp_name", lambda address: "lamp-1a2b.local")
    assert cli._lamps_here() == [("lamp-1a2b.local", "192.0.2.7")]
    assert sorted(asked) == [(f"192.0.2.{last}", 8765) for last in (6, 7, 8)]


@pytest.mark.parametrize("says, taken", [(b"\x09lamp-1a2b\x05local\0", "lamp-1a2b.local"), (b"\x07deskbot\x05local\0", "deskbot.local")])
def test_a_lamps_name_is_what_it_answers_over_mdns(says, taken):
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as lamp:
        lamp.bind(("127.0.0.1", 0))
        lamp.settimeout(5)
        asked = []

        def answer() -> None:
            query, who = lamp.recvfrom(1500)
            asked.append(query)
            lamp.sendto(query + says, who)

        answering = threading.Thread(target=answer)
        answering.start()
        assert cli._lamp_name("127.0.0.1", lamp.getsockname()[1]) == (taken or "127.0.0.1")
        answering.join()
    assert b"\x011\x010\x010\x03127\x07in-addr\x04arpa\0\0\x0c\0\1" in asked[0]
