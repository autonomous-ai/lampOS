"""Think fast (think/fast) and think slow (think/slow, followed on tasks/step and tasks/status)."""

from __future__ import annotations

import time

import pytest
from conftest import ANSWER, FakeAgent

import lampkit


def test_think_fast_returns_the_text(bridge, lamp):
    assert lamp.think_fast("A warm one-line hello", system="You are a desk lamp.") == "Time for a short walk."
    assert bridge.calls == [("think/fast", {"prompt": "A warm one-line hello", "system": "You are a desk lamp."})]


def test_think_fast_raises_on_an_error_answer(bridge, lamp):
    bridge.remove_service("think/fast")
    _until(lambda: "think/fast" not in lamp.services())  # the old one's id is gone here too
    bridge.add_service("think/fast", lambda request: {"error": "no such socket"})
    _until(lambda: "think/fast" in lamp.services())
    with pytest.raises(lampkit.ServiceError, match="think/fast: no such socket"):
        lamp.think_fast("Hi")


def test_think_slow_follows_the_steps_and_returns_the_agents_answer(bridge, lamp):
    FakeAgent(bridge)
    _until(lambda: "think/slow" in lamp.services())
    steps = []
    assert lamp.think_slow("Check tomorrow's weather", on_step=steps.append, timeout=5) == ANSWER
    assert bridge.calls[0] == ("think/slow", {"task": "Check tomorrow's weather"})
    # Its own steps only, without step 0 (the task as handed over).
    assert [(step["task"], step["n"], step["kind"]) for step in steps] == [(7, 1, "call"), (7, 2, "reply")]
    bridge.wait_for(lambda: bridge.subscribed() == [])


def test_think_slow_asks_lamp_tasks_when_the_bus_carries_no_words(bridge, lamp):
    FakeAgent(bridge, words_on_bus=False)
    _until(lambda: "think/slow" in lamp.services())
    started = time.monotonic()
    assert lamp.think_slow("Check tomorrow's weather", timeout=5) == ANSWER
    assert time.monotonic() - started < 3
    asked = [request["op"] for service, request in bridge.calls if service == "tasks/call"]
    assert asked == ["get_task", "get_observation"]


def test_think_slow_follows_a_step_topic_that_appears_after_it_starts(bridge, lamp):
    FakeAgent(bridge, step_topic_later=True)
    _until(lambda: "think/slow" in lamp.services())
    steps = []
    assert lamp.think_slow("Check tomorrow's weather", on_step=steps.append, timeout=5) == ANSWER
    assert [step["n"] for step in steps] == [1, 2]


def test_think_slow_raises_when_the_task_failed(bridge, lamp):
    FakeAgent(bridge, state="failed", words_on_bus=False)
    _until(lambda: "think/slow" in lamp.services())
    with pytest.raises(lampkit.ServiceError, match="failed on task 7"):
        lamp.think_slow("Check tomorrow's weather", timeout=5)


def test_think_slow_times_out_and_lets_its_topics_go(bridge, lamp):
    FakeAgent(bridge, settles=False)
    _until(lambda: "think/slow" in lamp.services())
    with pytest.raises(lampkit.Timeout, match="did not finish task 7"):
        lamp.think_slow("Check tomorrow's weather", timeout=0.5)
    bridge.wait_for(lambda: bridge.subscribed() == [])


def _until(ready, timeout: float = 3.0) -> None:
    deadline = time.monotonic() + timeout
    while not ready():
        assert time.monotonic() < deadline, "waited in vain"
        time.sleep(0.005)
