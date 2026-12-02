"""plan-evening on the fake lamp: think slow's steps, the breathing light and sway, the answer said, a nod."""

import time

from conftest import calls, moves, published, states


def test_it_thinks_visibly_then_says_the_answer_and_nods(fake, run):
    fake.slow_delay = 4.0
    program = run("plan-evening", "Plan my evening in two short sentences.")
    program.wait_for(lambda: program.process.poll() is not None, timeout=40, what="the program to end")
    assert program.process.returncode == 0, "\n".join(program.lines)
    assert calls(fake, "think/slow") == [{"task": "Plan my evening in two short sentences."}]
    # Each step printed, without words.
    assert program.said("step 1: call web_search") and program.said("step 3: reply")
    # The breath: a warm breathing light on the lamp's clock, then given back (a time already passed).
    lights = published(fake, "light/request")
    assert lights[0]["pattern"] == {"kind": "breathe", "period_ms": 6000, "low": 1}
    assert lights[0]["claim"]["clock_id"] == fake.clock_id and lights[0]["claim"]["source"] == "skill:plan-evening"
    assert lights[-1]["claim"]["until_us"] <= (time.monotonic() - fake.boot) * 1e6  # already passed
    # A slow sway at the first step, played whole (the fake body holds it to the real rules).
    assert len(moves(fake, "plan-evening")) >= 1 and "over" in states(fake, "plan-evening")
    assert "dropped" not in states(fake, "plan-evening")
    # The answer, said as it is, then a nod.
    assert fake.says == [fake.slow_answer]
    assert len(moves(fake, "plan-evening")) >= 2  # the sway, and after the answer a nod, under one name
    say_at = next(i for i, (name, _) in enumerate(fake.calls) if name == "voice/say")
    nod_at = max(i for i, (name, r) in enumerate(fake.calls) if name == "body/mood" and r.get("move", {}).get("name") == "plan-evening")
    assert say_at < nod_at


def test_a_failed_task_says_nothing_and_gives_the_light_back(fake, run):
    fake.slow_answer = ""  # finished with no words
    program = run("plan-evening")
    program.wait_for(lambda: program.process.poll() is not None, timeout=40, what="the program to end")
    assert fake.says == []
    assert published(fake, "light/request")[-1]["claim"]["until_us"] <= (time.monotonic() - fake.boot) * 1e6


def test_no_nod_for_an_answer_the_voice_refused(fake, run):
    fake.say_outcome = {"outcome": "refused", "why": "not rendered: not within 6 s"}  # seen on a real lamp, 2 Dec 23:20
    program = run("plan-evening")
    program.wait_for(lambda: program.process.poll() is not None, timeout=40, what="the program to end")
    assert program.process.returncode == 0, program.lines
    assert calls(fake, "voice/say") and program.said("refused")
    assert len(moves(fake, "plan-evening")) == 1  # the thinking sway only, no nod
