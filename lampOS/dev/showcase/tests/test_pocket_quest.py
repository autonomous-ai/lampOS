"""A complete quest, late readers, and failures without repeating a move."""

import time

import lamp
import pytest
from lamp.testing import FakeRing

from conftest import calls, moves, published


def final_state(fake):
    with lamp.connect(fake.address) as reader:
        return reader.latest("pocket_quest/state", timeout=2)


def test_a_quest_survives_its_program_and_returns_the_light(fake, run):
    FakeRing(fake)
    program = run("pocket-quest", "underwater explorer")
    assert program.ends() == 0, program.lines
    state = final_state(fake)
    assert state == {"phase": "ready", "theme": "underwater explorer",
                     "quest": fake.think_fast_text, "move": "over", "light": True}
    assert len(calls(fake, "think/fast")) == 1
    assert len(moves(fake, "pocket-quest")) == 1
    assert fake.says == []
    lights = published(fake, "light/request")
    assert {r["light"]["colour"] for r in lights} == {"purple", "green"}
    assert lights[-1]["claim"]["until_us"] <= (time.monotonic() - fake.boot) * 1e6


@pytest.mark.parametrize("failure", ["empty", "unavailable"])
def test_no_quest_means_no_move_and_no_restart(fake, run, failure):
    fake.think_fast_text = " \n "
    if failure == "unavailable":
        fake.remove_service("think/fast")
        fake.add_service("think/fast", lambda request: {"error": "model is off"})
    program = run("pocket-quest")
    assert program.ends() == 0, program.lines
    assert final_state(fake)["phase"] == "unavailable"
    assert not moves(fake, "pocket-quest") and not fake.says
    assert program.said("No retry.")


def test_a_dropped_move_is_not_retried_or_reported_ready(fake, run):
    fake.drop_why = "held by a hand"
    program = run("pocket-quest")
    assert program.ends() == 0, program.lines
    state = final_state(fake)
    assert state["phase"] == "unavailable" and "held by a hand" in state["why"]
    assert len(moves(fake, "pocket-quest")) == 1
    assert not program.said("ready:")


def test_ctrl_c_during_thinking_returns_the_light(fake, run):
    def slow_model(request):
        time.sleep(3)
        return {"text": "Imagine a tiny moon."}

    fake.remove_service("think/fast")
    fake.add_service("think/fast", slow_model)
    program = run("pocket-quest")
    program.wait_for(lambda: calls(fake, "think/fast"), what="thinking")
    assert program.interrupt() == 130
    assert not moves(fake, "pocket-quest")
    lights = published(fake, "light/request")
    assert lights[-1]["claim"]["until_us"] <= (time.monotonic() - fake.boot) * 1e6
