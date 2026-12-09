"""Think fast (think/fast), and think slow (think/slow, followed on the bridge's think/slow/events,
in the shapes of #9433)."""

from __future__ import annotations

import time

import pytest

import lamp
from lamp.testing import ANSWER, EVENTS, STORE, FakeAgent
from conftest import STALL


def test_think_fast_returns_the_text(bridge, conn):
    assert conn.think_fast("A warm one-line hello", system="You are a desk lamp.") == "This is a stand-in answer: no model runs on the simulated lamp."
    assert bridge.calls == [("think/fast", {"prompt": "A warm one-line hello", "system": "You are a desk lamp."})]


def test_think_fast_raises_on_an_error_answer(bridge, conn):
    bridge.remove_service("think/fast")
    _until(lambda: "think/fast" not in conn.services())  # the old one's id is gone here too
    bridge.add_service("think/fast", lambda request: {"error": "no such socket"})
    _until(lambda: "think/fast" in conn.services())
    with pytest.raises(lamp.ServiceError, match="think/fast: no such socket"):
        conn.think_fast("Hi")


def test_think_slow_follows_its_events_and_returns_the_finished_answer(bridge, conn):
    agent = FakeAgent(bridge)
    _until(lambda: "think/slow" in conn.services())
    steps = []
    assert conn.think_slow("Check tomorrow's weather", on_step=steps.append, timeout=5) == ANSWER
    # Builder #3's probe (#9418, #9429): it listens to think/slow/events before the call (the
    # fake bridge counts a call before it as a violation), and asks with {"task", "say"}: say false
    # unless asked (Tests' HOLD on #9566: an older bridge refuses it, and is told apart).
    assert agent.requests == [{"task": "Check tomorrow's weather", "say": False}]
    # Its own task's steps, each the lamp's tasks/step message, not another task's.
    assert [(step["task"], step["n"], step["kind"], step["tool"]) for step in steps] == [
        (42, 1, "call", "web_search"),
        (42, 2, "reply", ""),
    ]
    bridge.wait_for(lambda: bridge.subscribed() == [])
    # It follows think/slow/events alone: no tasks/step or tasks/status of its own any more.
    named = {channel["id"]: channel["topic"] for channel in bridge.channels.values()}
    asked = {named[each["channelId"]] for message in bridge.ops if message["op"] == "subscribe" for each in message["subscriptions"]}
    assert asked == {EVENTS}


def test_think_slow_never_takes_another_stores_task_of_the_same_number(bridge, conn):
    # Builder #3's probe (#9418): a store made again counts its tasks from 1 again. Both task_id
    # and store must match: another store's finished task 42 is never this one's answer.
    FakeAgent(bridge, other_store_first=True)
    _until(lambda: "think/slow" in conn.services())
    assert conn.think_slow("Check tomorrow's weather", timeout=5) == ANSWER


def test_think_slow_times_out_on_another_stores_answer_alone(bridge, conn):
    FakeAgent(bridge, other_store_first=True, ends=False)
    _until(lambda: "think/slow" in conn.services())
    with pytest.raises(lamp.Timeout, match="did not finish task 42 within 0.4 s"):
        conn.think_slow("Check tomorrow's weather", timeout=0.4)


@pytest.mark.parametrize(
    ("end", "error", "said"),
    [
        ("failed", "not_sent", "the lamp's agent failed on task 42: not_sent"),
        ("stopped", "cancelled", "the lamp's agent stopped on task 42: cancelled"),
        ("needs_input", None, "stopped on task 42 to ask for more"),
        ("unknown", "tracking timed out; the agent may still be working", "lost track of task 42: tracking timed out; .* don't hand it over again"),
    ],
)
def test_think_slow_says_each_end_that_is_not_an_answer(bridge, conn, end, error, said):
    FakeAgent(bridge, end=end, error=error)
    _until(lambda: "think/slow" in conn.services())
    with pytest.raises(lamp.ServiceError, match=said):
        conn.think_slow("Check tomorrow's weather", timeout=5)
    bridge.wait_for(lambda: bridge.subscribed() == [])


def test_think_slow_keeps_the_callers_deadline_while_the_agent_works(bridge, conn):
    FakeAgent(bridge, delay=1.0 + 2 * STALL)
    _until(lambda: "think/slow" in conn.services())
    started = time.monotonic()
    with pytest.raises(lamp.Timeout, match="did not finish task 42 within 0.3 s; it goes on on the lamp"):
        conn.think_slow("Check tomorrow's weather", timeout=0.3)
    assert time.monotonic() - started < 0.6 + STALL
    bridge.wait_for(lambda: bridge.subscribed() == [])


def test_think_slow_says_an_uncertain_handover_and_not_to_send_it_again(bridge, conn):
    FakeAgent(bridge, uncertain=True)
    _until(lambda: "think/slow" in conn.services())
    with pytest.raises(lamp.ServiceError, match="confirmation outcome unknown for .*listen for its events before resubmitting"):
        conn.think_slow("Check tomorrow's weather", timeout=5)


def test_think_slow_on_a_bridge_without_its_events(bridge, conn, monkeypatch):
    monkeypatch.setattr(lamp.client, "_RESCAN_WAIT", 0.05)
    bridge.add_service("think/slow", lambda request: {"task_id": "42", "store": STORE})
    _until(lambda: "think/slow" in conn.services())
    with pytest.raises(lamp.ServiceError, match=f"has no {EVENTS}"):
        conn.think_slow("Check tomorrow's weather", timeout=5)
    assert bridge.calls == []  # nothing handed over that couldn't be followed


@pytest.mark.parametrize("late", [None, 0.3], ids=["never", "advertised-late"])
def test_think_slow_keeps_its_deadline_while_its_events_channel_is_looked_for(bridge, conn, late):
    # The Reviewer's P2 on #9427 at f7dca162: think_slow(timeout=0.05) waited 2.51 s for a missing
    # think/slow/events and 0.409 s for a late one; the bridge's rescan grace ignored its deadline.
    import threading

    bridge.add_service("think/slow", lambda request: {"task_id": "42", "store": STORE})
    _until(lambda: "think/slow" in conn.services())
    if late is not None:
        threading.Timer(late + STALL, lambda: bridge.add_topic(EVENTS, "json", kind="event")).start()
    started = time.monotonic()
    with pytest.raises(lamp.Timeout, match=f"{EVENTS} wasn't there within 0.05 s; nothing was handed over"):
        conn.think_slow("Check tomorrow's weather", timeout=0.05)
    assert time.monotonic() - started < 0.25 + STALL
    assert bridge.calls == []


def test_think_slow_on_a_bridge_whose_think_slow_is_not_in_yet(bridge, conn):
    bridge.add_topic(EVENTS, "json", kind="event")

    def not_yet(request):
        raise RuntimeError("not yet")

    bridge.add_service("think/slow", not_yet)
    _until(lambda: "think/slow" in conn.services())
    with pytest.raises(lamp.ServiceError, match="think/slow failed: not yet"):
        conn.think_slow("Check tomorrow's weather", timeout=5)


def _until(ready, timeout: float = 3.0) -> None:
    deadline = time.monotonic() + timeout
    while not ready():
        assert time.monotonic() < deadline, "waited in vain"
        time.sleep(0.005)


def test_think_fast_answers_as_the_lamp_unless_told_not_to(bridge, conn):
    # The owner's call (3 Dec): think fast speaks as the lamp by default (#9464's think/fast takes
    # "persona", default true). "persona" is sent only when turned off, so an older bridge or
    # Tasks answers as it did.
    assert conn.think_fast("A warm hello") == "This is a stand-in answer: no model runs on the simulated lamp."
    assert bridge.calls[-1] == ("think/fast", {"prompt": "A warm hello"})
    conn.think_fast("Label this: tea", system="Answer with one word.", persona=False)
    assert bridge.calls[-1] == ("think/fast", {"prompt": "Label this: tea", "system": "Answer with one word.", "persona": False})
    conn.think_fast("A warm hello", system="One sentence.", persona=True)
    assert bridge.calls[-1] == ("think/fast", {"prompt": "A warm hello", "system": "One sentence."})
    with pytest.raises(TypeError, match="persona is True"):
        conn.think_fast("A warm hello", persona="no")  # type: ignore[arg-type]
    lamp.connect("127.0.0.1", bridge.port)
    lamp.think_fast("Label this: tea", persona=False)
    assert bridge.calls[-1] == ("think/fast", {"prompt": "Label this: tea", "persona": False})


def test_think_slows_answer_is_a_str_that_says_its_task(bridge, conn):
    # The team's ask (3 Dec): which task answered, for its news on the lamp; old code keeps working.
    FakeAgent(bridge)
    until(lambda: "think/slow" in conn.services())
    answer = conn.think_slow("Check tomorrow's weather")
    assert answer == ANSWER and isinstance(answer, str) and isinstance(answer, lamp.SlowAnswer)
    assert (answer.task_id, answer.store) == ("42", STORE) and answer.upper() == ANSWER.upper()


def until(ready, timeout: float = 3.0) -> None:
    deadline = time.monotonic() + timeout
    while not ready():
        assert time.monotonic() < deadline, "waited in vain"
        time.sleep(0.01)
