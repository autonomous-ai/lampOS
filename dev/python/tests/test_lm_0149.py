"""0.1.49, from tonight's dry runs on pai sim and the holds on #9566 (3 Dec): the simulated robot's body
holds a move to the robot's reach; a program deployed on it has the robot library alone; pai skill says it
runs no Physical Skills; its pages have one Content-Type; its actions/call answers the light's seven
functions; a forked process takes light claims of its own and refuses its parent's connection without a
fork callback; a silent think slow on an older bridge says first that the robot will say the answer; and
the SSH tunnel hint keeps the robot's own port."""

from __future__ import annotations

import base64
import errno
import http.client
import json
import os
import re
import select
import signal
import threading
import time
import warnings
from pathlib import Path
from typing import Any

import pytest

import pai
from pai import cli, skills
from pai.testing import ANSWER, LIGHT_OFF_SAID, NO_ANSWER, FakeAgent, FakeBody, FakeRing, SimApps, lamp_bridge

TASK = "Check tomorrow's weather"


def run_cli(capsys, *argv: str) -> tuple[int, str, str]:
    code = cli.main(list(argv))
    out, err = capsys.readouterr()
    return code, out, err


def until(ready, timeout: float = 10.0) -> None:
    deadline = time.monotonic() + timeout
    while not ready():
        assert time.monotonic() < deadline, "waited in vain"
        time.sleep(0.02)


# 1. The body holds a move to the robot's reach.


def test_the_simulated_body_refuses_a_move_past_the_lamps_reach_in_its_words(bridge, capsys):
    # The dry run's repro (3 Dec): a yaw of 30 degrees, 341 counts, past the 250 a robot's body takes, played
    # on pai sim. Dropped now as the body drops it (crates/body check_reach, lamp-body's Heard::Refused): at
    # once, no began, why in its words; a move within the reach plays.
    body = FakeBody(bridge)
    at = f"127.0.0.1:{bridge.port}"
    heard: list[dict[str, Any]] = []
    with pai.connect(at) as conn:
        body.known_to(conn)
        conn.subscribe("body/gesture", heard.append)
        with pytest.raises(pai.ServiceError) as far:
            pai.move([[0] * 5, [0, 0, 30, 0, 0], [0] * 5], step_ms=1000, name="far")
        assert str(far.value) == (
            'the body dropped far: a move this body cannot play: move "far": frame 1 asks base_yaw for 30.0° right, '
            "farther than 250 counts, which is 22.0° right, this robot's yaw reach"
        )
        for frames, said in (
            ([[0] * 5, [0, 0, 0, 31, 0], [0] * 5], "frame 1 asks shoulder for +31.0°, farther than 350 counts, which is +30.8°, this robot's reach"),
            ([[0] * 5, [5, 0, 0, 0, 0], [18, 0, 0, 0, 0], [0] * 5], "frame 2 asks head_pitch for 18.0° up, farther than 200 counts, which is 17.6° up, this robot's reach"),
        ):
            with pytest.raises(pai.ServiceError, match=re.escape(said)):
                pai.move(frames, step_ms=1000, name="far")
        assert pai.move([[0] * 5, [0, 0, 20, 0, 0], [0] * 5], step_ms=1000, name="near") == {"name": "near", "state": "over"}
        until(lambda: any(each.get("name") == "near" and each.get("state") == "over" for each in heard))
    far_said = [each for each in heard if each.get("name") == "far"]
    assert [each["state"] for each in far_said] == ["dropped"] * 3  # as it is read: never began
    assert far_said[0]["why"].startswith('dropped: a move this body cannot play: move "far": frame 1 takes joint 2')
    assert re.fullmatch(r"[0-9a-f]{16}", far_said[0]["mark"])
    code, _, err = run_cli(capsys, "move", "[[0,0,0,0,0],[0,0,30,0,0],[0,0,0,0,0]]", "--step-ms", "1000", "--name", "far", "--robot", at)
    assert code == 1 and "the body dropped far: a move this body cannot play" in err and "farther than 250 counts, which is 22.0° right" in err


# 2. A program deployed on the simulated robot has the robot library alone.


def test_a_program_on_the_simulated_lamp_has_only_the_lamp_library():
    # The dry run (3 Dec): `import pip` worked on pai sim and fails on a robot, whose Python 3.11 has none of
    # this computer's packages. Run as the bridge runs it, python -I -S with the robot library alone on its
    # path; exit() there as a robot's Python has it.
    program = (
        "import sys\n"
        "for name in ('pytest', 'pip'):\n"
        "    try:\n"
        "        __import__(name)\n"
        "        print(name, 'imported')\n"
        "    except ImportError:\n"
        "        print(name, 'missing')\n"
        "import pai, websockets\n"
        "print('lamp', pai.__version__, '.python' in pai.__file__, '.python' in websockets.__file__)\n"
        "print('site', sys.flags.no_site, sys.flags.isolated, any('site-packages' in each for each in sys.path))\n"
        "exit(0)\n"
    )
    bridge = lamp_bridge(fast=True)
    SimApps(bridge)
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as conn:
            files = {"main.py": base64.b64encode(program.encode()).decode()}
            conn.call("apps/deploy", {"name": "probe", "entry": "main.py", "files": files})

            def lines() -> list[str]:
                return [each["line"] for each in conn.call("apps/logs", {"name": "probe"})["lines"]]

            until(lambda: any(line.startswith("finished (exit 0)") for line in lines()))
            said = lines()
    finally:
        bridge.close()
    assert "pytest missing" in said and "pip missing" in said, said
    assert f"lamp {pai.__version__} True True" in said and "site 1 1 False" in said, said
    assert Path(pai.__file__).is_file()  # the library's own files untouched: only the link went


# 3. pai skill on the simulated robot.


def test_lm_skill_on_the_simulated_lamp_says_it_runs_no_physical_skills(bridge, capsys):
    # The dry run (3 Dec): pai skill ls on pai sim said "no service 'skills/list'... did you mean 'apps/list'?".
    at = f"127.0.0.1:{bridge.port}"
    for argv in (("skill", "ls"), ("skill", "rm", "pep-talk")):
        code, _, err = run_cli(capsys, *argv, "--robot", at)
        assert code == 1 and skills.NOT_ON_THE_SIMULATED_LAMP in err and "did you mean" not in err, err
    with pai.connect(at) as conn:
        with pytest.raises(pai.ServiceError, match="the simulated robot doesn't run Physical Skills: push them to a robot"):
            skills.list_skills(lamp=conn)


# 4. One Content-Type.


def test_the_simulated_lamps_pages_are_sent_with_one_content_type():
    # The dry run (3 Dec): curl -si showed pai sim's page with two, text/plain and text/html.
    bridge = lamp_bridge(fast=True, pip_page="<p>wheels</p>")
    bridge.front_page = "<p>the simulated robot</p>"
    try:
        for path in ("/", "/pip/"):
            page = http.client.HTTPConnection("127.0.0.1", bridge.port, timeout=5)
            try:
                page.request("GET", path)
                answer = page.getresponse()
                assert answer.status == 200 and answer.read().startswith(b"<p>")
                assert answer.msg.get_all("Content-Type") == ["text/html; charset=utf-8"], (path, answer.msg.items())
            finally:
                page.close()
    finally:
        bridge.close()


# 5. The light's seven functions on actions/call.


def test_the_simulated_lamps_light_answers_its_seven_functions_as_a_lamp_does(bridge):
    # The dry run (3 Dec): the guide's Part 1 step 5 calls light_off, and pai sim said "I can't do that.".
    # Each as the executive answers it (crates/actions light.rs), on the person's own light.
    FakeRing(bridge)
    bridge.kept["light/state"] = {"on": False, "colour": "warm", "level": 1}  # off, as the guide's lamp was
    with pai.connect(f"127.0.0.1:{bridge.port}") as conn:

        def act(name: str, **args: Any) -> str:
            answer = conn.call("actions/call", {"name": name, "args": args})
            return answer["result"]["result"] if answer["ok"] else answer["error"]

        # The guide's step 5: a colour, the person's own put back, then off.
        assert act("light_colour", colour="blue") == "My light is blue now."
        assert act("light_colour", colour="warm") == "My light is warm white now."
        assert act("light_off") == LIGHT_OFF_SAID == "My light is off. The faint glow that is left shows I am still listening."
        assert bridge.kept["light/state"] == {"on": False, "colour": "warm", "level": 1}
        for name, said in (
            ("light_off", "My light is already off."),
            ("light_dimmer", "My light is already off."),
            ("light_brighter", "My light is on, at level 1 of 5."),
            ("light_on", "My light is already on."),
            ("light_brighter", "My light is a step brighter, at level 2 of 5."),
            ("light_dimmer", "My light is a step dimmer, at level 1 of 5."),
            ("light_dimmer", "My light is already at its dimmest. I can switch it off if you like."),
            ("light_warmer", "My light is a step warmer, from warm white to orange."),
            ("light_warmer", "My light is already as warm as it goes, orange."),
            ("light_cooler", "My light is a step cooler, from orange to warm white."),
            ("light_cooler", "My light is a step cooler, from warm white to white."),
            ("light_cooler", "My light is already as cool as it goes, white."),
        ):
            assert act(name) == said, name
        assert act("light_colour", colour="blue") == "My light is blue now."
        assert act("light_warmer") == "My light is warm white now."  # off the scale: warm, said as a colour
        assert act("light_off") == LIGHT_OFF_SAID and act("light_on") == "My light is on, warm white."
        assert bridge.kept["light/state"] == bridge.kept["light/drawn"] == {"on": True, "colour": "warm", "level": 1}
        # As the executive takes them: a step given arguments, a colour not among the ten, anything else.
        assert act("light_off", now=True) == "I can't do that."
        assert act("light_colour", colour="magenta") == "That is not a colour my light can show."
        assert act("volume_up") == "I can't do that."
        assert [tool["name"] for tool in conn.call("actions/tools", {})["tools"]] == [
            "light_on", "light_off", "light_colour", "light_brighter", "light_dimmer", "light_warmer", "light_cooler",
        ]


# 6. A forked process: claims of its own, its parent's connection refused, nothing at the fork.

forking = pytest.mark.skipif(not hasattr(os, "fork"), reason="no os.fork here")


def in_a_child(work, within: float = 15.0) -> dict[str, Any]:
    """work() in a process forked from this one, its result back as JSON ({"ok": ...} or {"error": ...});
    a child that says nothing within ``within`` s hung, and is killed."""
    read, write = os.pipe()
    with warnings.catch_warnings():
        warnings.simplefilter("ignore", DeprecationWarning)  # 3.12 says a process with threads forks
        pid = os.fork()
    if pid == 0:  # the child: never back into pytest
        try:
            os.close(read)
            try:
                result: dict[str, Any] = {"ok": work()}
            except BaseException as error:  # noqa: BLE001 - said to the parent
                result = {"error": f"{type(error).__name__}: {error}"}
            os.write(write, json.dumps(result, default=str).encode())
        finally:
            os._exit(0)
    os.close(write)
    try:
        if not select.select([read], [], [], within)[0]:
            os.kill(pid, signal.SIGKILL)
            pytest.fail(f"the forked child said nothing within {within:g} s: it hung")
        data = b""
        while chunk := os.read(read, 65536):
            data += chunk
        return json.loads(data)
    finally:
        os.close(read)
        os.waitpid(pid, 0)


@forking
def test_two_children_forked_from_one_program_take_light_claims_of_their_own(bridge):
    # Reviewer-three's hold on #9566: two children of a parent that imported lamp both claimed
    # skill:shared#1730d1-1, and the first's release named the second's light. Each process has its own run
    # and count now, found by its pid where a light is named; nothing runs at the fork.
    FakeBody(bridge)
    url = f"ws://127.0.0.1:{bridge.port}"

    def child() -> str:
        with pai.Lamp(url) as own:  # its own connection: the parent's light of the same source is the parent's
            glow = own.light("warm", 3, source="skill:shared", wait=False)
            own.flush(timeout=2)
            glow.release()
            own.flush(timeout=2)
            return glow._claim["source"]

    with pai.Lamp(url) as conn:
        held = conn.light("warm", 3, source="skill:shared", wait=False)  # the parent's, held as it forks
        conn.flush(timeout=2)
        first, second = in_a_child(child), in_a_child(child)
        held.release()
    assert "ok" in first and "ok" in second, (first, second)
    claims = [held._claim["source"], first["ok"], second["ok"]]
    assert claims[0] == "skill:shared#a1b2c3-1"  # this process's, as the tests pin it
    assert len(set(claims)) == 3 and all(re.fullmatch(r"skill:shared#[0-9a-f]{6}-1", each) for each in claims), claims
    sources = [payload["claim"]["source"] for topic, payload in bridge.published if topic == "light/request"]
    assert set(sources) == set(claims)  # each asked for and given back under its own claim


@forking
def test_a_child_forked_during_a_call_goes_on_at_once_and_refuses_its_parents_connection(bridge):
    # Reviewer-three's P2 on #9548: with a call pending, its lock held as the program forked, a fork callback
    # failing that call hung the child before fork() returned. No callback runs now: the child goes on at
    # once; the parent's connection is refused there, saying so (checked by pid at use), and closed there
    # without a word on it, its descriptor let go (their P3); the child's own connection works, and the
    # parent's call comes back.
    release, entered = threading.Event(), threading.Event()

    def pending(request: Any) -> dict[str, Any]:
        entered.set()
        assert release.wait(10)
        return {"ok": True}

    bridge.add_service("audit/pending", pending)
    url = f"ws://127.0.0.1:{bridge.port}"
    conn = pai.Lamp(url)
    came: list[Any] = []
    caller = threading.Thread(target=lambda: came.append(conn.call("audit/pending", {}, timeout=15)))
    caller.start()

    def child() -> dict[str, Any]:
        said: dict[str, Any] = {}
        started = time.monotonic()
        try:
            conn.call("voice/say", {"text": "from the child"}, timeout=2)
        except pai.NotConnected as error:
            said["use"] = str(error)
        said["refused_within"] = time.monotonic() - started
        said["closed"] = conn.closed
        fd = conn._ws.socket.fileno()
        conn.close()  # this process's copy of the socket only
        try:
            os.fstat(fd)
            said["fd_open"] = True
        except OSError:
            said["fd_open"] = False
        with pai.Lamp(url) as own:
            said["own"] = own.call("voice/say", {"text": "from the child", "exact": True}, timeout=5)
        return said

    try:
        assert entered.wait(5)
        held = next(iter(conn._calls.values()))._done._cond  # the pending call's own lock
        with held:  # held as the program forks: nothing in the child may wait for it
            result = in_a_child(child)
    finally:
        release.set()
        caller.join(15)
    assert "ok" in result, result
    said = result["ok"]
    assert said["use"].startswith(f"this connection to {url} is the process's that made it (pid {os.getpid()}), not this one's (pid "), said
    assert said["use"].endswith("forked from it: connect again in this process, with pai.connect() or pai.Lamp(url)"), said
    assert said["refused_within"] < 1 and said["closed"] is True and said["fd_open"] is False, said
    assert said["own"] == {"outcome": "spoken"}
    assert came == [{"ok": True}] and not conn.closed  # the parent's call came back, its connection whole
    assert conn.call("voice/say", {"text": "the parent's", "exact": True}) == {"outcome": "spoken"}
    conn.close()


@forking
def test_a_forked_child_connects_on_its_own_and_its_parents_default_stays_the_parents(bridge):
    at = f"127.0.0.1:{bridge.port}"
    parent = pai.connect(at)

    def child() -> dict[str, Any]:
        said: dict[str, Any] = {}
        try:
            pai.say("from the child")
        except pai.NotConnected as error:
            said["default"] = str(error)
        own = pai.connect(at)  # its own, and its default
        said["own_is_default"] = pai._default is own and own is not parent
        said["say"] = pai.say("from the child")
        pai.close()
        return said

    result = in_a_child(child)
    assert "ok" in result, result
    said = result["ok"]
    assert said["default"].startswith("this connection to ws://127.0.0.1:") and f"is the process's that made it (pid {os.getpid()})" in said["default"], said
    assert said["own_is_default"] is True and said["say"] == {"outcome": "spoken"}
    assert pai._default is parent and pai.say("the parent's") == {"outcome": "spoken"}


# 7. A silent think slow on an older bridge.


def older_bridge(bridge, agent: FakeAgent, seen: list[list[Any]]) -> list[tuple[dict[str, Any], int]]:
    """think/slow as a bridge from before {task, say} takes it (dev/bridge/src/slow.rs on lamp-voice:
    deny_unknown_fields, struct Request { task: String }): exactly {"task": "<text>"}, else refused in its
    parser's words before anything is handed over. Each request kept with how many warnings the program
    had seen as it came."""
    asked: list[tuple[dict[str, Any], int]] = []
    taken = agent._start

    def older(request: Any) -> dict[str, Any]:
        asked.append((request, len(seen[0]) if seen else 0))
        if not (isinstance(request, dict) and set(request) == {"task"} and isinstance(request["task"], str)):
            raise RuntimeError("expected {task: string}")
        return taken(request)

    bridge.remove_service("think/slow")
    bridge.add_service("think/slow", older)
    return asked


def test_a_silent_think_slow_on_an_older_bridge_warns_first_then_hands_one_task_over(bridge):
    # Tests' HOLD on #9566: say omitted and say=False sent {task}, which an older bridge takes, and its lamp
    # says the answer, told to nobody until pai's note after it. Both send say false now; refused, the task
    # goes again as {task} (the product owner's call for now), a LampWarning said first, before it starts.
    agent = FakeAgent(bridge)
    seen: list[list[Any]] = []
    asked = older_bridge(bridge, agent, seen)
    with pai.connect(f"127.0.0.1:{bridge.port}"):
        for silent in ({}, {"say": False}):
            with warnings.catch_warnings(record=True) as warned:
                warnings.simplefilter("ignore")
                warnings.simplefilter("always", pai.LampWarning)
                seen[:] = [warned]
                assert pai.think_slow(TASK, timeout=10, **silent) == ANSWER
            assert [each.category for each in warned] == [pai.LampWarning], warned
            assert str(warned[0].message) == pai.client._SAYS_IT_ANYWAY and "it will say this one too" in str(warned[0].message)
            assert Path(warned[0].filename).name == "test_lm_0149.py"  # said at the program's own line
        with warnings.catch_warnings(record=True) as warned:
            warnings.simplefilter("ignore")
            warnings.simplefilter("always", pai.LampWarning)
            seen[:] = [warned]
            assert pai.think_slow(TASK, timeout=10, say=True) == ANSWER  # asked to say it: nothing to warn of
        assert warned == []
    assert asked == [
        ({"task": TASK, "say": False}, 0), ({"task": TASK}, 1),  # the warning came before the task was asked again
        ({"task": TASK, "say": False}, 0), ({"task": TASK}, 1),
        ({"task": TASK, "say": True}, 0), ({"task": TASK}, 0),
    ]
    assert agent.requests == [{"task": TASK}] * 3  # one task each, handed over once


def test_lm_slow_on_an_older_bridge_says_the_note_first(bridge, capsys):
    agent = FakeAgent(bridge)
    older_bridge(bridge, agent, [])
    at = f"127.0.0.1:{bridge.port}"
    code, out, _ = run_cli(capsys, "slow", TASK, "--robot", at)
    lines = out.splitlines()
    assert code == 0 and lines[0] == f"note: {pai.client._SAYS_IT_ANYWAY}" and lines[1] == "queued" and lines[-1] == ANSWER, lines
    code, out, _ = run_cli(capsys, "slow", TASK, "--json", "--robot", at)
    lines = [json.loads(line) for line in out.splitlines()]
    assert code == 0 and lines[0] == {"note": pai.client._SAYS_IT_ANYWAY} and lines[-1] == {"answer": ANSWER}
    code, out, _ = run_cli(capsys, "slow", TASK, "--say", "--robot", at)
    assert code == 0 and "note" not in out and out.splitlines()[-1] == ANSWER
    assert len(agent.requests) == 3


def test_think_slow_asks_again_only_on_the_older_parsers_own_refusal(bridge):
    # Uncertain admission, a newer bridge's refusal, Tasks away, no answer: never sent again, nor warned of.
    FakeAgent(bridge)
    asked: list[Any] = []
    with pai.connect(f"127.0.0.1:{bridge.port}") as conn:
        for refusal in (
            "confirmation outcome unknown for 0123456789abcdef0123456789abcdef:42; listen for its events before resubmitting",
            "expected {task: string, say?: bool}",
            "say is true or false",
            "tasks unavailable: lamp-tasks isn't running",
            "expected {task: string} and more",
        ):
            def refuse(request: Any, refusal: str = refusal) -> Any:
                asked.append(request)
                raise RuntimeError(refusal)

            bridge.remove_service("think/slow")
            new = bridge.add_service("think/slow", refuse)
            until(lambda: conn._service_of.get("think/slow") == new)  # the connection has the new one
            with warnings.catch_warnings():
                warnings.simplefilter("error", pai.LampWarning)
                with pytest.raises(pai.ServiceError, match=re.escape(refusal)):
                    conn.think_slow(TASK, timeout=5)
        bridge.remove_service("think/slow")
        new = bridge.add_service("think/slow", lambda request: asked.append(request) or NO_ANSWER)
        until(lambda: conn._service_of.get("think/slow") == new)
        with pytest.raises(pai.Timeout):
            conn.think_slow(TASK, timeout=1)
    assert asked == [{"task": TASK, "say": False}] * 6


# 8. The SSH tunnel hint keeps the robot's own port.


def test_the_tunnel_hint_keeps_the_lamps_own_port(capsys, monkeypatch):
    # Tests' HOLD on #9566: pai doctor 192.0.2.10:9876 under tmux or SSH said 8765 at both ends.
    def no_route(*args: Any, **kwargs: Any) -> Any:
        raise OSError(errno.EHOSTUNREACH, "No route to host")

    monkeypatch.setattr(cli.socket, "create_connection", no_route)
    monkeypatch.setattr(cli, "_on_macos", lambda: True)
    monkeypatch.setenv("TMUX", "set")
    code, out, _ = run_cli(capsys, "doctor", "192.0.2.10:9876")
    assert code == 3 and "FAIL  192.0.2.10:9876 is out of reach: No route to host" in out, out
    assert ("terminal run ssh -N -L 9876:127.0.0.1:9876 <user>@192.0.2.10, then here export ROBOT=127.0.0.1:9876 "
            "(or run pai forward from a terminal Local Network allows)") in out, out
    assert "8765" not in out
