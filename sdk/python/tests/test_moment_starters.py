"""Every moment's starter code, or its answer, earns every goal on a running simulator.

Mirror's card copies each moment's `starter` (Python) and `starter_js` (JavaScript). A starter
may leave a TODO for the learner; then the moment carries `answer` / `answer_js`, the complete
program Mirror shows after three tries, and that is what runs here. Each program is played the
way a learner does: watch the example first (it leaves its last messages kept, as a real room
would), start the program, wait for its "Ready" line, then play the moment.
It needs a free port and takes a few minutes, so it runs only with PAI_STARTERS=1 (set
PAI_STARTERS=<room or moment> for one, and PAI_STARTERS_SPEED to play faster than 2×). The JavaScript runs need
Node 22 or newer.
"""

from __future__ import annotations

import json
import os
import select
import shutil
import subprocess
import sys
import time
from pathlib import Path

import pytest

import pai
from pai import sim_files

HERE = Path(__file__).resolve().parents[1]
JS_KIT = HERE.parent / "js"
WANTED = os.environ.get("PAI_STARTERS", "")
# Spoken lines take real seconds, so a faster run would squeeze a reply out of its goal's window.
SPEED = float(os.environ.get("PAI_STARTERS_SPEED", 2))

pytestmark = pytest.mark.skipif(not WANTED, reason="set PAI_STARTERS=1 to run every moment's starter code")


def starters():
    cases = []
    for room, file in sim_files.catalog().items():
        for moment in file["moments"]:
            if WANTED not in ("1", room, moment["name"]):
                continue
            for language, key in (("python", "starter"), ("js", "starter_js")):
                if moment.get(key):
                    cases.append(pytest.param(room, moment, language, id=f"{room}/{moment['name']}/{language}"))
    return cases


def program_lines(moment, language):
    """The complete program for a moment: its answer, or a starter that leaves nothing to fill in."""
    suffix = "" if language == "python" else "_js"
    answer, starter = moment.get("answer" + suffix), moment["starter" + suffix]
    assert answer or not any("TODO" in line for line in starter), (
        f"the {language} starter leaves a TODO: add answer{suffix}, the complete program, to the moment"
    )
    return answer or starter


@pytest.fixture(scope="module")
def robot(tmp_path_factory):
    home = tmp_path_factory.mktemp("home")
    env = dict(os.environ, XDG_CONFIG_HOME=str(home), XDG_STATE_HOME=str(home), PYTHONPATH=str(HERE / "src"))
    sim = subprocess.Popen(
        [sys.executable, "-m", "pai", "sim", "--json", "--port", "0"], env=env, stdout=subprocess.PIPE, text=True
    )
    try:
        address = json.loads(sim.stdout.readline())["robot"]
        yield address
    finally:
        sim.terminate()
        sim.wait(10)


@pytest.fixture(scope="module")
def node_project(tmp_path_factory):
    """A folder where `import "@autonomous-ai/physical-ai"` finds this checkout's JavaScript kit."""
    node = shutil.which("node")
    if not node:
        return None
    folder = tmp_path_factory.mktemp("node")
    (folder / "package.json").write_text('{"type": "module"}\n')
    scope = folder / "node_modules" / "@autonomous-ai"
    scope.mkdir(parents=True)
    (scope / "physical-ai").symlink_to(JS_KIT, target_is_directory=True)
    return folder


@pytest.mark.parametrize("room, moment, language", [case for case in starters() if case.values[2] == "python"])
def test_no_code_after_the_connection_block(room, moment, language):
    """A newcomer's code after `with pai.connect():`, at the left margin, never runs or runs disconnected."""
    for key in ("starter", "answer"):
        lines = moment.get(key) or []
        opened = next((i for i, line in enumerate(lines) if line.startswith("with ") and "pai.connect(" in line), None)
        if opened is not None:
            after = [line for line in lines[opened + 1 :] if line.strip() and not line[0].isspace()]
            assert not after, f"{key}: code after the with pai.connect() block: {after}"


@pytest.mark.parametrize("room, moment, language", starters())
def test_starter_earns_every_goal(robot, node_project, tmp_path, room, moment, language):
    env = dict(os.environ, ROBOT=robot, PYTHONPATH=str(HERE / "src"))
    if language == "python":
        program = tmp_path / f"{moment['name'].replace('-', '_')}.py"
        program.write_text("\n".join(program_lines(moment, language)) + "\n")
        command = [sys.executable, str(program)]
    else:
        if node_project is None:
            pytest.skip("Node is not installed")
        program = node_project / f"{moment['name']}.mjs"
        program.write_text("\n".join(program_lines(moment, language)) + "\n")
        command = ["node", str(program)]
    with pai.connect(robot) as lamp:
        lamp.call("sim/scene", {"scene": room})
        if moment.get("example"):
            # Watch the example first, in the same room: the program must not act on what it left behind.
            watched = lamp.call("sim/play", {"moment": moment["name"], "speed": 10, "example": True})
            deadline = time.monotonic() + watched["duration_s"] / 10 + 5
            while lamp.latest("sim/stage")["playing"] and time.monotonic() < deadline:
                time.sleep(0.2)
        child = subprocess.Popen(command, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        try:
            # A learner starts the program, sees it is ready, then presses Try my program.
            ready = select.select([child.stdout], [], [], 15)[0] and child.stdout.readline()
            if not ready:
                child.kill()
            assert ready and ready.startswith("Ready"), f"no ready line in 15 s: {ready!r} {child.stderr.read()[-400:]}"
            stage = lamp.call("sim/play", {"moment": moment["name"], "speed": SPEED})
            deadline = time.monotonic() + stage["duration_s"] / SPEED + 5
            while time.monotonic() < deadline:
                stage = lamp.latest("sim/stage")
                if not stage["playing"]:
                    break
                time.sleep(0.25)
        finally:
            child.kill()
            child.wait(5)
    missed = [goal["say"] for goal in stage["goals"] if goal["status"] != "met"]
    assert not stage["playing"] and not missed, f"{language} starter missed {missed}"
