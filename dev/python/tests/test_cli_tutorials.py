"""Run each CLI lesson on a loopback bridge; no robot, browser or real model.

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

import pai
import pytest
from pai import cli
from pai.testing import LIMITS_WITH_REACH, STANDING, FakeAgent, FakeBody, lamp_bridge
from conftest import STALL

PAGES = Path(__file__).resolve().parents[2] / "tutorials" / "cli"
NAMES = (
    "01-at-a-glance.md", "02-topics.md", "03-services.md", "04-your-topic.md",
    "05-move-and-light.md", "06-think-fast.md", "07-think-slow.md", "08-mirror.md",
)
ADDRESS = "192.168.1.42"


FENCE = re.compile(r"^```(\w*)\n(.*?)^```$", re.MULTILINE | re.DOTALL)


def commands(page):
    """Each command in the page's ```sh blocks, with what the ```text block after it shows.

    A block's commands run in order. Its output block, if any, comes right after an "It prints:"
    line and is its last command's output, so every line of an ```sh block can be copied and
    pasted as it stands (no "$ ", no output), and a reader sees which block is the answer."""
    text = page.read_text()
    fences = list(FENCE.finditer(text))
    for i, fence in enumerate(fences):
        if fence.group(1) != "sh":
            continue
        after = fences[i + 1] if i + 1 < len(fences) else None
        shown = after is not None and after.group(1) == "text" and text[fence.end():after.start()].strip() == "It prints:"
        lines = [line for line in fence.group(2).splitlines() if line.strip()]
        for j, line in enumerate(lines):
            yield shlex.split(line), (after.group(2) if shown and j == len(lines) - 1 else "")


@pytest.fixture
def tutorial_bridge(monkeypatch):
    bridge = lamp_bridge(metadata={"library": "physical-ai", "library_version": pai.__version__}, rescan=0.05)
    FakeBody(bridge, limits=LIMITS_WITH_REACH)
    FakeAgent(bridge)  # pai sim's agent: its states, three progress steps, then its answer
    bridge.kept["room/presence"] = {"someone": False, "nobody_s": 4410}
    bridge.add_topic("light/state", "lamp_msgs/Light", kept={"on": False, "colour": "warm", "level": 1}, kind="latest")
    bridge.add_topic("demo/team_event", "json", kind="event")
    bridge.remove_service("think/fast")

    def fast(request):
        if not request.get("prompt"):
            return {"error": "invalid_request"}  # doctor's probe asks no model question
        return {"text": "Time for a short walk."}  # the simulated robot's answer (crates/sim kit_stand_ins.rs)

    # Lesson 5: the colour asked, the person's own put back, then off; as e82d answered (3 Dec), and
    # off in the executive's own words (crates/actions light.rs OFF), as pai sim says it.
    said = {
        ("light_colour", "blue"): "My light is blue now.",
        ("light_colour", "warm"): "My light is warm white now.",
        ("light_off", None): "My light is off. The faint glow that is left shows I am still listening.",
    }

    def action(request):
        key = (request.get("name"), (request.get("args") or {}).get("colour"))
        assert key in said, request
        return {"ok": True, "result": {"result": said[key]}}

    bridge.add_service("think/fast", fast)
    bridge.add_service("actions/call", action)
    stop = threading.Event()

    def joints():
        while not stop.wait(0.05):
            bridge.emit("body/joint_states", STANDING)

    worker = threading.Thread(target=joints, daemon=True)
    worker.start()
    monkeypatch.setenv("ROBOT", f"127.0.0.1:{bridge.port}")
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
        worker.join(timeout=1 + STALL)
        bridge.close()
    assert bridge.violations == []


@pytest.mark.parametrize("name", NAMES)
def test_cli_lesson(name, tutorial_bridge, capsys, monkeypatch):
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
        assert argv[0] == "pai"
        monkeypatch.setenv("ROBOT", "lamp-1a2b.local" if argv[1] == "find" else f"127.0.0.1:{bridge.port}")
        # Subscribe before publishing the event; test that a listener actually sees it.
        if argv[1:3] == ["pub", "demo/team_event"]:
            with (
                pai.connect(f"127.0.0.1:{bridge.port}") as listener,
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
        out = re.sub(r"^step \d+: .*\n", "", out, flags=re.M)  # a robot, real or simulated, sends no steps
        if argv[1] == "doctor":
            assert "all good: pai ls lists what the robot has" in out
        elif argv[1] == "ls":
            assert all(part in out for part in ("topics:", "services:", "room/presence", "body/joint_states", "voice/say", "body/mood"))
        elif argv[1] == "hz":
            assert re.search(r"average rate: \d+\.\d{2} a second \(window: \d+\)", out)
        else:  # pai slow too: the page shows the whole run, states and answer
            assert checker.check_output(expected, out, 0), f"{argv}\nexpected: {expected!r}\nactual: {out!r}"
    assert len(opened) == sum(argv[1] == "mirror" and "--no-open" not in argv for argv, _ in steps)
