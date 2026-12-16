"""The start page (sdk/README.md) and the library's page (sdk/python/README.md), run
as a newcomer runs them, against a fake bridge that acts like a robot: every `$ pai ...` line in the
start page's console blocks, its one install line, and the library page's first program (its
first Python block: presence, a nod, a light and a hello).

A console block's marker says how it is checked: `<!-- checked: fake -->` blocks speak, move or
publish, so they run on the fake bridge only, and print exactly what the guide shows;
`<!-- checked: read-only -->` blocks only read, so they also run on a real robot, whose values are
its own:

    python tests/test_guide.py 127.0.0.1:18765    # the read-only commands' output from a robot
"""

from __future__ import annotations

import doctest
import os
import re
import shlex
import sys
import threading
import time
from pathlib import Path
from typing import Any

import pytest

import pai
from pai.testing import STANDING, FakeAgent, FakeBody, FakeBridge, FakeRing, lamp_bridge
from pai import _version, cli
from conftest import STALL

GUIDE = Path(__file__).resolve().parents[2] / "README.md"  # the start page
LIBRARY = Path(__file__).resolve().parents[1] / "README.md"  # the library's page, with the first program
NAME = re.compile(r"lamp-[0-9a-z]{4}\.local")  # the guide's lamp, whatever its example name
SEEN = {"name": "lamp-1a2b.local", "address": "192.168.1.42"}  # the guide's lamp, as pai find finds it


def first_program() -> str:
    found = re.search(r"^```python\n(.*?)^```$", LIBRARY.read_text(), re.S | re.M)
    assert found, "the library's page has no Python program"
    return found.group(1)


FENCE = re.compile(r"^```(\w*)\n(.*?)^```$", re.MULTILINE | re.DOTALL)


def console_steps(page: Path) -> list[tuple[str, str, str]]:
    """Each command in the page's checked ```sh blocks: (how it is checked, command, its output).

    A checked block has `<!-- checked: fake -->` or `<!-- checked: read-only -->` on the line
    before it. Its commands run in order, and the ```text block after its "It prints:" line, if
    any, is its last command's output; so a reader copies an ```sh block and pastes it as it
    stands, and sees which block is the answer."""
    text = page.read_text()
    fences = list(FENCE.finditer(text))
    steps: list[tuple[str, str, str]] = []
    for i, fence in enumerate(fences):
        if fence.group(1) != "sh":
            continue
        before = text[: fence.start()].rstrip().splitlines()
        marker = re.fullmatch(r"<!-- checked: (fake|read-only) -->", before[-1].strip()) if before else None
        after = fences[i + 1] if i + 1 < len(fences) else None
        shown = after is not None and after.group(1) == "text" and text[fence.end():after.start()].strip() == "It prints:"
        if not marker:
            assert not shown, f"a command block with output in {page.name} says nothing of how it is checked"
            continue
        lines = [line for line in fence.group(2).splitlines() if line.strip()]
        for j, line in enumerate(lines):
            steps.append((marker.group(1), line, after.group(2) if shown and j == len(lines) - 1 else ""))
    return steps


def guide_bridge() -> tuple[FakeBridge, threading.Event]:
    """A fake bridge with what the guide uses: presence and the joints saying something, the body
    nodding and moving, the ring's word on a light, think fast's line, and think slow's task
    (#9433's shapes)."""
    bridge = lamp_bridge(fast=True)
    FakeBody(bridge)
    FakeRing(bridge)
    bridge.kept["room/presence"] = {"someone": False, "nobody_s": 4410}
    bridge.remove_service("think/fast")
    bridge.add_service("think/fast", lambda request: {"text": "Welcome back! Your desk missed you."})
    FakeAgent(bridge)
    stop = threading.Event()

    def alive() -> None:  # presence once a second and the joints twelve times on a robot; faster here
        nobody, tick = 4410, 0
        while not stop.wait(0.05):
            tick += 1
            bridge.emit("body/joint_states", STANDING)
            if tick % 5 == 0:
                nobody += 1
                bridge.emit("room/presence", {"someone": False, "nobody_s": nobody}, keep=True)

    threading.Thread(target=alive, daemon=True).start()
    return bridge, stop


def found_here(monkeypatch: Any) -> None:
    """The guide's lamp, lamp-1a2b.local, is 192.168.1.42 here, and its port answers."""
    resolve, connect = cli.socket.getaddrinfo, cli.socket.create_connection

    class Reached:
        def close(self) -> None:
            pass

    def getaddrinfo(host: str, port: int, *args: Any, **kwargs: Any) -> Any:
        if host == SEEN["name"]:
            return [(cli.socket.AF_INET, cli.socket.SOCK_STREAM, 6, "", (SEEN["address"], port))]
        return resolve(host, port, *args, **kwargs)

    def create_connection(address: Any, *args: Any, **kwargs: Any) -> Any:
        return Reached() if address[0] == SEEN["address"] else connect(address, *args, **kwargs)

    monkeypatch.setattr(cli.socket, "getaddrinfo", getaddrinfo)
    monkeypatch.setattr(cli.socket, "create_connection", create_connection)


def test_the_one_install_line_pins_the_pypi_release():
    blocks = re.findall(r"^```sh\n(.*?)^```$", GUIDE.read_text(), re.S | re.M)
    lines = [
        line.removeprefix("uv ")  # step 1 installs with uv, which fetches its own Python
        for block in blocks
        for line in block.splitlines()
        if line.startswith(("pip install", "uv pip install"))
    ]
    # Preparing an unpublished build must not direct a first-time user to a missing wheel.
    log = GUIDE.with_name("CHANGELOG.md").read_text()
    headings = re.findall(r"^## (0\.1\.\d+(?:rc\d+)?) (.*)$", log, re.M)
    assert headings[0][0] == _version.__version__
    published = next(version for version, status in headings if "not released" not in status)
    assert lines == [f"pip install {_version.DISTRIBUTION}=={published}"]


def test_every_output_block_says_it_is_what_the_command_prints():
    # The owner, 3 Dec: an output block right under a command block looked like one more command.
    # Each one now follows an "It prints:" line, on every page of the guide.
    unlabelled = []
    for page in sorted(GUIDE.parent.rglob("*.md")):
        if "vendor" in page.parts:
            continue
        text = page.read_text()
        fences = list(FENCE.finditer(text))
        for block, after in zip(fences, fences[1:]):
            if block.group(1) == "sh" and after.group(1) == "text" and not text[block.end():after.start()].strip():
                unlabelled.append(f"{page.relative_to(GUIDE.parent)}: {block.group(2).splitlines()[-1]}")
    assert not unlabelled, unlabelled


def test_the_repository_front_page_is_this_start_page():
    # The owner, 3 Dec: whoever finds the repository lands in the guide, under the robot's video.
    import importlib.util

    spec = importlib.util.spec_from_file_location("root_readme", GUIDE.parent / "root_readme.py")
    front = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(front)
    page = (GUIDE.parents[1] / "README.md").read_text()
    assert page == front.build(GUIDE.read_text()), "the front page is behind the start page: run python3 sdk/root_readme.py"
    # The top, in the product owner's order of 16 Dec 2026: the demo video before all else, its bare
    # address alone on the first line, where GitHub puts a player; then the project's name and one paragraph.
    top = page.split("\n")[:6]
    assert top[0] == front.VIDEO and top[2] == "# PhysicalAI"
    assert top[4].startswith('**The "Android" for physical AI agents.**') and top[1] == top[3] == top[5] == ""
    # The page ends with the two robots' video, alone between blank lines, then one line of links.
    end = page.rstrip("\n").split("\n")[-4:]
    assert end[1] == front.ROBOTS_VIDEO != front.VIDEO and end[0] == end[2] == "" and end[3].startswith("**More:** ")
    assert end[3].endswith(front.ABOUT) and page.endswith("\n") and not page.endswith("\n\n")
    for video in (front.VIDEO, front.ROBOTS_VIDEO):
        assert video.startswith("https://github.com/user-attachments/assets/") and page.count(video) == 1
    # The banner before it, a GIF, stays in the repository.
    assert (GUIDE.parents[1] / front.GIF).stat().st_size < 10_000_000
    for target in re.findall(r"\]\((sdk/[^)#]*)", page):
        assert (GUIDE.parents[1] / target).exists(), target


def test_the_front_page_shows_the_agents_marks_and_the_robots_at_the_left():
    # The product owner, 16 Dec 2026: under the paragraph, the agents it works with, each under its
    # mark, and the robots it works with in the order he gave, each a photo over its name and nothing
    # under it; both rows at the left margin. Then the start page's own parts, numbered as before.
    import importlib.util

    spec = importlib.util.spec_from_file_location("root_readme", GUIDE.parent / "root_readme.py")
    front = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(front)
    root = GUIDE.parents[1]
    page = (root / "README.md").read_text()
    for block in (front.AGENTS, front.ROBOTS):  # an HTML block ends at a blank line: one before and after, none inside
        assert f"\n\n{block}\n" in page and "\n\n" not in block and block.endswith(">\n")
        assert 'align="center"' not in block.replace('<td align="center">', "")  # the row itself is not centred
    agents = re.findall(r'<td align="center"><a href="([^"]+)"><img src="([^"]+)" alt="[^"]+" height="(\d+)"><br><b>([^<]+)</b></a></td>', front.AGENTS)
    assert [name for *_, name in agents] == ["Claude Code", "Codex", "OpenClaw", "Hermes"]
    assert len({height for _, _, height, _ in agents}) == 1
    # Each mark is the picture its maker shows on GitHub, loaded from there.
    assert all(re.fullmatch(r"https://github\.com/[A-Za-z0-9-]+\.png\?size=96", mark) for _, mark, _, _ in agents), agents
    robots = re.findall(r'<td align="center"><a href="([^"]+)"><img src="([^"]+)" alt="[^"]+" height="(\d+)"><br><b>([^<]+)</b></a></td>', front.ROBOTS)
    assert [name for *_, name in robots] == ["Lamp", "Intern", "Reachy Mini", "Unitree Go2-W"]
    assert len({height for _, _, height, _ in robots}) == 1 and front.ROBOTS.count("</td>") == 4
    assert [link for link, *_ in robots] == ["robots/lamp", "https://autonomous.ai/intern", "robots/reachy-mini", "robots/unitree-go2w"]
    # Each photo and folder is in the repository. CI tests an export of it that has no robots/
    # (lampos-dev.yml), so there only Intern's photo, kept beside the banner, is looked for.
    for path in [photo for _, photo, _, _ in robots] + [link for link, *_ in robots if not link.startswith("https://")] + ["robots/_template"]:
        assert (root / path).exists() or not (root / path.split("/")[0]).is_dir(), path
    prose = re.sub(r"^```.*?^```$", "", page, flags=re.S | re.M)  # a "#" line in a code block is a comment
    assert [line for line in prose.split("\n") if line.startswith("#") and not line.startswith("###")] == [
        "# PhysicalAI", "## Build for your robot", "## Set up (5 minutes)", "## How your robot works", "## Part 1: CLI",
        "## Part 2: Physical Skills", "## Part 3: Code your robot", "## Part 4: Build full programs", "## Deploy on your robot"]


def test_every_console_block_says_how_it_is_checked():
    # The start page keeps one, pai doctor, which only reads; the rest went with Part 1's pages.
    steps = console_steps(GUIDE)
    assert steps and all(check in ("fake", "read-only") for check, _, _ in steps)
    assert console_steps(LIBRARY) == []  # the library's page is Python only


def test_every_command_in_the_guide_runs_and_prints_what_it_shows(capsys, monkeypatch):
    bridge, stop = guide_bridge()
    monkeypatch.setenv("ROBOT", SEEN["name"])  # the guide's `export ROBOT=...`
    found_here(monkeypatch)
    monkeypatch.setattr(cli.webbrowser, "open", lambda page: True)
    checker = doctest.OutputChecker()
    try:
        for check, command, want in console_steps(GUIDE):
            argv = shlex.split(command)
            if argv[0] == "export":
                continue
            assert argv[0] == "pai", command
            code = cli.main(argv[1:])
            out, err = capsys.readouterr()
            out = out.replace(f"127.0.0.1:{bridge.port}", f"{SEEN['address']}:{pai.DEFAULT_PORT}")  # the robot by its address
            assert code == 0, f"$ {command}\n{err}"
            if check == "fake":
                assert checker.check_output(want, out, doctest.ELLIPSIS), f"$ {command}\n--- the guide shows\n{want}--- it printed\n{out}"
    finally:
        stop.set()
        bridge.close()
    assert bridge.violations == []


def run_first_program(bridge: FakeBridge, monkeypatch: Any) -> float:
    """The guide's first program, as `python hello.py` runs it, its lamp the fake bridge; how long."""
    real = pai.client.connect

    def connect(name: str, port: int = pai.DEFAULT_PORT, *, timeout: float = 5.0) -> pai.Lamp:
        return real("127.0.0.1", bridge.port, timeout=timeout) if NAME.fullmatch(name) else real(name, port, timeout=timeout)

    monkeypatch.setattr(pai.client, "connect", connect)
    monkeypatch.setenv("ROBOT", "lamp-1a2b.local")  # as the guide's step 2 exports it: the program names no robot
    started = time.monotonic()
    exec(compile(first_program(), str(LIBRARY), "exec"), {"__name__": "__main__"})
    return time.monotonic() - started


def lights(bridge: FakeBridge) -> list[tuple[str, bool]]:
    """Each light/request: its colour, and whether it asks (a give-back asks until now)."""
    now = bridge.kept["expression/state"]["stamp"]["at_us"]
    return [
        (request["light"]["colour"], request["claim"]["until_us"] > now + 100_000)
        for topic, request in bridge.published
        if topic == "light/request"
    ]


def test_the_guides_first_program_reads_presence_nods_lights_and_says_hello(capsys, monkeypatch):
    bridge, stop = guide_bridge()
    try:
        took = run_first_program(bridge, monkeypatch)
    finally:
        stop.set()
        bridge.close()
    lines = capsys.readouterr().out.splitlines()
    assert lines == ["{'someone': False, 'nobody_s': 4410}", "the ring shows it: True", "{'outcome': 'spoken'}"]
    assert bridge.calls == [("body/mood", {"gesture": "nod"}), ("voice/say", {"text": "Hello from my laptop!", "exact": True})]
    assert lights(bridge) == [("warm", True), ("warm", False)]  # asked, then given back at the block's end
    assert took < 5 + STALL
    assert bridge.violations == []


def test_the_first_program_goes_on_while_the_lamp_says_nothing_of_presence(capsys, monkeypatch):
    # Builder #3's control (#9427), for the program as it is now: a robot whose eyes say nothing
    # yet. It reads no presence and goes on, never waiting for ever.
    bridge, stop = guide_bridge()
    stop.set()  # the joints and presence silent
    del bridge.kept["room/presence"]
    try:
        took = run_first_program(bridge, monkeypatch)
    finally:
        bridge.close()
    assert capsys.readouterr().out.splitlines() == ["None", "the ring shows it: True", "{'outcome': 'spoken'}"]
    assert took < 5 + STALL


def test_the_first_program_never_says_hello_after_a_lost_connection(capsys, monkeypatch):
    # Tests' point (#9427): the connection drops while it waits on the robot; it ends, saying why.
    bridge, stop = guide_bridge()
    bridge.remove_service("body/mood")

    def mood(request):  # the robot goes as the body is asked for the nod
        threading.Timer(0.05, bridge.drop_clients).start()
        return {"sent": True}

    bridge.add_service("body/mood", mood)
    try:
        with pytest.raises(SystemExit) as ended:
            run_first_program(bridge, monkeypatch)
    finally:
        stop.set()
        bridge.close()
    assert str(ended.value.code).startswith("no hello: ")
    assert [service for service, _ in bridge.calls] == ["body/mood"]  # no hello


def test_the_ideas_page_is_linked_once_and_names_only_what_the_lamp_has():
    # The 4 Dec hackathon's 20 ideas (sdk/guide/ideas.md): one line on the start page leads
    # there; each idea's page or program to start from is in the kit, and each topic or service an
    # idea names is one the reference lists, so no team starts from a name the robot hasn't.
    ideas = GUIDE.parent / "guide" / "ideas.md"
    assert GUIDE.read_text().count("](guide/ideas.md)") == 1
    text = ideas.read_text()
    assert len(re.findall(r"^\d+\. \*\*", text, re.M)) == 20
    for target in re.findall(r"\]\(([^)#\s]+)", text):
        assert (ideas.parent / target).exists(), target
    reference = GUIDE.parent / "reference"
    listed = set(re.findall(r"^#{2,3} `([^`]+)`", (reference / "topics.md").read_text() + (reference / "services.md").read_text(), re.M))
    named = set(re.findall(r"`([a-z0-9_]+(?:/[a-z0-9_]+)+)`", text))
    assert named and named <= listed, sorted(named - listed)


if __name__ == "__main__":  # the read-only commands' output from a real robot; nothing that acts
    os.environ["ROBOT"] = sys.argv[1]
    for check, command, _ in console_steps(GUIDE):
        argv = shlex.split(command)
        if check == "read-only" and argv[0] == "pai":
            print(f"$ {command}", flush=True)
            cli.main(argv[1:])
