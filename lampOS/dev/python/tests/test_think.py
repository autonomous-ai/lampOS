"""Think fast (think/fast) and think slow (think/slow, followed on tasks/step and tasks/status)."""

from __future__ import annotations

import time

import pytest
from conftest import ANSWER, FakeAgent

import lamp


def test_think_fast_returns_the_text(bridge, conn):
    assert conn.think_fast("A warm one-line hello", system="You are a desk conn.") == "Time for a short walk."
    assert bridge.calls == [("think/fast", {"prompt": "A warm one-line hello", "system": "You are a desk conn."})]


def test_think_fast_raises_on_an_error_answer(bridge, conn):
    bridge.remove_service("think/fast")
    _until(lambda: "think/fast" not in conn.services())  # the old one's id is gone here too
    bridge.add_service("think/fast", lambda request: {"error": "no such socket"})
    _until(lambda: "think/fast" in conn.services())
    with pytest.raises(lamp.ServiceError, match="think/fast: no such socket"):
        conn.think_fast("Hi")


def test_think_slow_follows_the_steps_and_returns_the_agents_answer(bridge, conn):
    FakeAgent(bridge)
    _until(lambda: "think/slow" in conn.services())
    steps = []
    assert conn.think_slow("Check tomorrow's weather", on_step=steps.append, timeout=5) == ANSWER
    assert bridge.calls[0] == ("think/slow", {"task": "Check tomorrow's weather"})
    # Its own steps only, without step 0 (the task as handed over).
    assert [(step["task"], step["n"], step["kind"]) for step in steps] == [(7, 1, "call"), (7, 2, "reply")]
    bridge.wait_for(lambda: bridge.subscribed() == [])


def test_think_slow_keeps_the_callers_deadline_after_the_task_settles(bridge, conn):
    # Reviewer-three's P2 on #9427: settled with no words, the 1 s grace and two 5 s reads
    # outran timeout=0.05. Here lamp-tasks answers too late for it.
    FakeAgent(bridge, words_on_bus=False, answer_delay=0.5)
    _until(lambda: "think/slow" in conn.services())
    started = time.monotonic()
    with pytest.raises(lamp.Timeout, match="finished task 7, but its answer did not come within 0.05 s"):
        conn.think_slow("Synthetic test", timeout=0.05)
    assert time.monotonic() - started < 0.3


def test_think_slow_waits_for_a_trailing_reply_only_within_its_deadline(bridge, conn):
    FakeAgent(bridge, reply_step=False, answer_delay=0.5)  # settles with no reply step at all
    _until(lambda: "think/slow" in conn.services())
    started = time.monotonic()
    with pytest.raises(lamp.Timeout, match="finished task 7"):
        conn.think_slow("Synthetic test", timeout=0.4)
    assert 0.35 < time.monotonic() - started < 0.7


def test_think_slow_asks_lamp_tasks_at_once_when_the_reply_came_without_words(bridge, conn):
    FakeAgent(bridge, words_on_bus=False)  # as the bus carries steps (#9231): no reply's words
    _until(lambda: "think/slow" in conn.services())
    started = time.monotonic()
    assert conn.think_slow("Check tomorrow's weather", timeout=5) == ANSWER
    assert time.monotonic() - started < 0.5  # not the 1 s grace for words that never come


@pytest.mark.parametrize("names_store", [True, False])
def test_think_slow_never_takes_another_stores_answer(bridge, conn, names_store):
    # Builder #3's probe (#9418): the task settled as task 7 in store A, and the reads of its
    # answer came from store B, made again since. Its store comes from think/slow (#9419's
    # "store") or from its settled status.
    FakeAgent(bridge, words_on_bus=False, names_store=names_store, reads_from="f" * 32)
    _until(lambda: "think/slow" in conn.services())
    with pytest.raises(lamp.ServiceError, match="made again before task 7's answer was read"):
        conn.think_slow("Check tomorrow's weather", timeout=5)


def test_think_slow_asks_lamp_tasks_when_the_bus_carries_no_words(bridge, conn):
    FakeAgent(bridge, words_on_bus=False)
    _until(lambda: "think/slow" in conn.services())
    started = time.monotonic()
    assert conn.think_slow("Check tomorrow's weather", timeout=5) == ANSWER
    assert time.monotonic() - started < 3
    asked = [request["op"] for service, request in bridge.calls if service == "tasks/call"]
    assert asked == ["get_task", "get_observation"]


def test_think_slow_follows_a_step_topic_that_appears_after_it_starts(bridge, conn):
    FakeAgent(bridge, step_topic_later=True)
    _until(lambda: "think/slow" in conn.services())
    steps = []
    assert conn.think_slow("Check tomorrow's weather", on_step=steps.append, timeout=5) == ANSWER
    assert [step["n"] for step in steps] == [1, 2]


def test_think_slow_raises_when_the_task_failed(bridge, conn):
    FakeAgent(bridge, state="failed", words_on_bus=False)
    _until(lambda: "think/slow" in conn.services())
    with pytest.raises(lamp.ServiceError, match="failed on task 7"):
        conn.think_slow("Check tomorrow's weather", timeout=5)


def test_think_slow_times_out_and_lets_its_topics_go(bridge, conn):
    FakeAgent(bridge, settles=False)
    _until(lambda: "think/slow" in conn.services())
    with pytest.raises(lamp.Timeout, match="did not finish task 7"):
        conn.think_slow("Check tomorrow's weather", timeout=0.5)
    bridge.wait_for(lambda: bridge.subscribed() == [])


def _until(ready, timeout: float = 3.0) -> None:
    deadline = time.monotonic() + timeout
    while not ready():
        assert time.monotonic() < deadline, "waited in vain"
        time.sleep(0.005)
