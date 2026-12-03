"""Run each CLI lesson on a loopback bridge; no lamp, browser or real model.

Fixed output is compared literally. Presence, rate and discovery examples are checked
by shape: their real values vary. Synthetic actions replies check the CLI contract;
they do not qualify physical light or motion. SDK 0.1.37 is the initial check target.
"""
from __future__ import annotations

import doctest
import re
import shlex
import threading
from pathlib import Path

import lamp
import pytest
from lamp import cli
from lamp.testing import LIMITS_WITH_REACH, STANDING, FakeAgent, FakeBody, lamp_bridge

PAGES = Path(__file__).resolve().parents[2] / "tutorials" / "cli"
NAMES = (
    "01-at-a-glance.md", "02-topics.md", "03-services.md", "04-your-topic.md",
    "05-move-and-light.md", "06-think.md", "07-mirror.md",
)
ADDRESS = "192.168.1.42"


def commands(page):
    for block in re.findall(r"^```console\n(.*?)^```$", page.read_text(), re.MULTILINE | re.DOTALL):
        for step in re.split(r"^\$ ", block, flags=re.MULTILINE)[1:]:
            command, _, output = step.partition("\n")
            yield shlex.split(command), output


@pytest.fixture
def tutorial_bridge(monkeypatch):
    bridge = lamp_bridge(metadata={"library": "lampos-kit", "library_version": lamp.__version__}, rescan=0.05)
    FakeBody(bridge, limits=LIMITS_WITH_REACH)
    FakeAgent(bridge, answer="Group your tools, clear a writing space, and route cables together.")
    bridge.kept["room/presence"] = {"someone": False, "nobody_s": 4410}
    bridge.add_topic("demo/team_event", "json", kind="event")
    bridge.remove_service("think/fast")

    def fast(request):
        if not request.get("prompt"):
            return {"error": "invalid_request"}  # doctor's probe asks no model question
        return {"text": "Stand up and stretch your shoulders."}

    def action(request):
        assert request == {"name": "light_colour", "args": {"colour": "blue"}}
        return {"ok": True, "result": {"result": "My light is blue now."}}

    bridge.add_service("think/fast", fast)
    bridge.add_service("actions/call", action)
    stop = threading.Event()

    def joints():
        while not stop.wait(0.05):
            bridge.emit("body/joint_states", STANDING)

    worker = threading.Thread(target=joints, daemon=True)
    worker.start()
    monkeypatch.setenv("LAMP", f"127.0.0.1:{bridge.port}")
    # Exercise find's rendering without mDNS or LAN access. Other calls reach loopback.
    resolve, connect = cli.socket.getaddrinfo, cli.socket.create_connection

    class Reached:
        def close(self):
            pass

    def getaddrinfo(host, port, *args, **kwargs):
        if host == "lamp-1a2b.local":
            return [(cli.socket.AF_INET, cli.socket.SOCK_STREAM, 6, "", (ADDRESS, port))]
        return resolve(host, port, *args, **kwargs)

    def create_connection(address, *args, **kwargs):
        return Reached() if address[0] == ADDRESS else connect(address, *args, **kwargs)

    monkeypatch.setattr(cli.socket, "getaddrinfo", getaddrinfo)
    monkeypatch.setattr(cli.socket, "create_connection", create_connection)
    opened = []
    monkeypatch.setattr(cli.webbrowser, "open", lambda page: opened.append(page))
    try:
        yield bridge, opened
    finally:
        stop.set()
        worker.join(timeout=1)
        bridge.close()
    assert bridge.violations == []


@pytest.mark.parametrize("name", NAMES)
def test_cli_lesson(name, tutorial_bridge, capsys):
    bridge, opened = tutorial_bridge
    page = PAGES / name
    text = page.read_text()
    background = text.split("## Background\n\n", 1)[1].split("\n\n", 1)[0]
    assert 2 <= len(background.splitlines()) <= 3
    assert text.rstrip().splitlines()[-1].startswith("Next → ")
    steps = list(commands(page))
    assert steps
    checker = doctest.OutputChecker()
    for argv, expected in steps:
        assert argv[0] == "lm"
        # Subscribe before publishing the event; test that a listener actually sees it.
        if argv[1:3] == ["pub", "demo/team_event"]:
            with (
                lamp.connect(f"127.0.0.1:{bridge.port}") as listener,
                listener.listen("demo/team_event", timeout=2) as events,
            ):
                code = cli.main(argv[1:])
                assert code == 0
                assert next(events) == {"button": "pressed"}
        else:
            code = cli.main(argv[1:])
        out, err = capsys.readouterr()
        assert code == 0, f"{argv}: {out}\n{err}"
        assert not err, f"{argv}: {err}"
        out = out.replace(f"127.0.0.1:{bridge.port}", f"{ADDRESS}:8765")
        if argv[1] == "doctor":
            assert "all good: lm ls lists what the lamp has" in out
        elif argv[1] == "ls":
            assert all(part in out for part in ("topics:", "services:", "room/presence", "body/joint_states", "voice/say", "body/mood"))
        elif argv[1] == "hz":
            assert re.search(r"average rate: \d+\.\d{2} a second \(window: \d+\)", out)
        elif argv[1] == "slow":
            assert "queued\n" in out and "working\n" in out
            assert "step 1:" in out
            assert out.endswith("Group your tools, clear a writing space, and route cables together.\n")
        else:
            assert checker.check_output(expected, out, 0), f"{argv}\nexpected: {expected!r}\nactual: {out!r}"
    assert len(opened) == sum(argv[1] == "mirror" and "--no-open" not in argv for argv, _ in steps)
