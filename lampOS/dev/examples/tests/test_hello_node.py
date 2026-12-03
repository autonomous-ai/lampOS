"""hello.mjs, the program without the library, against the kit's loopback bridge."""
import json
from pathlib import Path
import shutil
import subprocess

import pytest

HELLO = Path(__file__).resolve().parents[1] / "hello.mjs"
node = shutil.which("node")


def node_major():
    return int(subprocess.run([node, "-p", "process.versions.node"], capture_output=True, text=True).stdout.split(".")[0])


@pytest.mark.skipif(not node or node_major() < 22, reason="needs Node 22 or newer")
def test_hello_lists_listens_calls_and_publishes(bridge):
    said = []
    bridge.add_service("voice/say", lambda request: said.append(request) or {"outcome": "spoken"})
    run = subprocess.run(
        [node, str(HELLO)], env={"LAMP": f"127.0.0.1:{bridge.port}"}, capture_output=True, text=True, timeout=20
    )
    assert run.returncode == 0, run.stderr
    assert run.stderr == ""
    lines = run.stdout.splitlines()
    assert lines[0].startswith("topics: ") and "room/presence" in lines[0].split()
    assert lines[1].startswith("services: ") and "voice/say" in lines[1].split()
    assert lines[2:] == [
        'room/presence: {"someone":false,"nobody_s":30}',
        'voice/say: {"outcome":"spoken"}',
        'demo/hello: {"text":"hi","from":"node"}',
    ]
    assert said == [{"text": "Hello from Node"}]
    assert not bridge.violations


@pytest.mark.skipif(not node or node_major() < 22, reason="needs Node 22 or newer")
def test_hello_says_so_when_no_lamp_answers():
    run = subprocess.run([node, str(HELLO)], env={"LAMP": "127.0.0.1:1"}, capture_output=True, text=True, timeout=20)
    assert run.returncode == 1
    assert run.stderr == "no lamp at ws://127.0.0.1:1: run lm doctor\n"
