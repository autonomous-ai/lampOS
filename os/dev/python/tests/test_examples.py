"""The examples import cleanly, and each does what the guide says, against the fake bridge."""

from __future__ import annotations

import importlib.util
import threading
import time
from pathlib import Path

import pytest

import lamp
from lamp.testing import ANSWER, JOINTS, FakeAgent, FakeBody

EXAMPLES = Path(__file__).resolve().parents[1] / "examples"
NAMES = sorted(path.stem for path in EXAMPLES.glob("*.py"))


def load(name: str):
    spec = importlib.util.spec_from_file_location(f"lamp_example_{name}", EXAMPLES / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_there_are_the_guides_examples():
    assert NAMES == ["joint_states", "sitting_nudge", "think_fast", "think_slow"]


@pytest.mark.parametrize("name", NAMES)
def test_each_example_imports_cleanly(name):
    assert callable(load(name).main)


@pytest.fixture
def reached(bridge, monkeypatch):
    """lamp.connect(address) in an example reaches the fake bridge's port."""
    real = lamp.connect
    monkeypatch.setattr(lamp, "connect", lambda address, **options: real(address, bridge.port, **options))
    return bridge


def test_sitting_nudge_stretches_and_speaks_after_the_sitting_time(reached, monkeypatch):
    # The second Mac 3 team: it called body/mood and voice/say by hand; lamp.gesture and lamp.say now.
    FakeBody(reached)
    nudge = load("sitting_nudge")
    monkeypatch.setattr(nudge, "SIT_S", 0.2)
    ended = []
    thread = threading.Thread(target=lambda: ended.append(_raises(lambda: nudge.main("127.0.0.1"))))
    thread.start()
    reached.wait_for(lambda: reached.subscribed() == ["room/presence"])  # kept: someone is there
    time.sleep(0.25)
    reached.emit("room/presence", {"someone": True, "nobody_s": 0})
    reached.wait_for(lambda: len(reached.calls) == 2)
    assert reached.calls == [
        ("body/mood", {"gesture": "stretching"}),
        ("voice/say", {"text": "Two hours already. Time to stand up and stretch?", "exact": True}),
    ]
    reached.drop_clients()
    thread.join(3)
    assert isinstance(ended[0], lamp.NotConnected)


def test_think_fast_says_the_line(reached, capsys):
    load("think_fast").main("127.0.0.1")
    assert [service for service, _ in reached.calls] == ["think/fast", "voice/say"]
    assert reached.calls[0][1] == {"prompt": "Say something kind to someone who has worked all afternoon.", "system": "Answer in one short sentence."}
    assert reached.calls[1][1] == {"text": "This is a stand-in answer: no model runs on the simulated lamp.", "exact": True}
    assert "This is a stand-in answer: no model runs on the simulated lamp." in capsys.readouterr().out


def test_think_slow_shows_the_steps_and_says_the_answer(reached, capsys):
    FakeAgent(reached)
    load("think_slow").main("127.0.0.1")
    out = capsys.readouterr().out
    assert "step 1: call web_search" in out and "step 2: reply" in out and ANSWER in out
    assert reached.calls[-1] == ("voice/say", {"text": ANSWER, "exact": True})


def test_joint_states_prints_each_joint(reached, capsys):
    example = load("joint_states")
    thread = threading.Thread(target=lambda: example.main("127.0.0.1", seconds=0.5))
    thread.start()
    reached.wait_for(lambda: reached.subscribed() == ["body/joint_states"])
    reached.emit("body/joint_states", JOINTS)
    thread.join(3)
    assert "base_yaw +0.10  shoulder -0.20  elbow +0.30" in capsys.readouterr().out


def _raises(do):
    try:
        do()
    except Exception as e:
        return e
    return None


def test_think_slow_shows_the_agents_progress_words_safely(reached, capsys, monkeypatch):
    agent = FakeAgent(reached)
    monkeypatch.setattr(agent, "_step", lambda n, kind, tool="", **more: {
        "task": 42, "n": n, "run": 100, "kind": "progress", "tool": "", "about": f"\x1b[31mReading\nsource {n}",
    })
    load("think_slow").main("127.0.0.1")
    out = capsys.readouterr().out
    assert "step 1: [31mReading source 1" in out and "step 2: [31mReading source 2" in out and "\x1b" not in out
