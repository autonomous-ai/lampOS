"""plan-evening on the fake lamp: think slow's steps, the breathing light and sway, the answer said, a nod;
the moves one after another, the words within the voice's bytes, and no nod for an answer not heard."""

import time

from conftest import calls, moves, published, states


def one_after_another(fake):
    """Every move played whole, each beginning only after the one before it was over."""
    events = [(at, state) for at, gesture, state, _ in fake.gestures if gesture == "plan-evening"]
    began = [at for at, state in events if state == "began"]
    over = [at for at, state in events if state == "over"]
    return len(began) == len(over) == len(events) // 2 >= 1 and all(o < b for o, b in zip(over, began[1:]))


def test_it_thinks_visibly_then_says_the_answer_and_nods(fake, run):
    fake.slow_delay = 4.0
    program = run("plan-evening", "Plan my evening in two short sentences.")
    assert program.ends() == 0, "\n".join(program.lines)
    assert calls(fake, "think/slow") == [{"task": "Plan my evening in two short sentences."}]
    assert program.said("step 1: call web_search") and program.said("step 3: reply")  # each step, no words
    lights = published(fake, "light/request")  # a warm breath on the lamp's clock, then given back
    assert lights[0]["pattern"] == {"kind": "breathe", "period_ms": 6000, "low": 1}
    assert lights[0]["claim"]["clock_id"] == fake.clock_id and lights[0]["claim"]["source"] == "skill:plan-evening"
    assert lights[-1]["claim"]["until_us"] <= (time.monotonic() - fake.boot) * 1e6  # already passed
    assert fake.says == [fake.slow_answer]  # the answer, said as it is
    assert "dropped" not in states(fake, "plan-evening")  # every move played whole, one after another
    assert states(fake, "plan-evening")[-2:] == ["began", "over"] and one_after_another(fake)
    say_at = next(i for i, (name, _) in enumerate(fake.calls) if name == "voice/say")
    nod_at = max(i for i, (name, r) in enumerate(fake.calls) if name == "body/mood")
    assert say_at < nod_at


def test_a_quick_answer_still_gets_its_nod(fake, run):
    # The reviewer's probe: the answer lands 150 ms into the first sway (3 s), which still plays.
    fake.slow_delay, fake.answer_mid_move = 0.15, True
    program = run("plan-evening")
    assert program.ends() == 0, "\n".join(program.lines)
    assert len(moves(fake, "plan-evening")) == 2  # one sway, one nod, under one name
    assert "dropped" not in states(fake, "plan-evening")  # the nod was not refused as "another gesture plays"
    assert states(fake, "plan-evening") == ["began", "over", "began", "over"] and one_after_another(fake), fake.gestures


def test_an_answer_past_the_voices_bytes_is_cut_to_fit(fake, run):
    # The reviewer's probe: 400 characters, 1,200 bytes of UTF-8: past the voice's 900, so refused whole.
    fake.slow_answer = "好" * 400
    program = run("plan-evening")
    assert program.ends() == 0, "\n".join(program.lines)
    assert all(len(request["text"].encode()) <= 900 for request in calls(fake, "voice/say"))  # on the wire
    assert len(fake.says) == 1 and 0 < len(fake.says[0].encode()) <= 900
    assert fake.slow_answer.startswith(fake.says[0])
    assert states(fake, "plan-evening")[-1] == "over"  # then the nod


def test_a_say_not_made_in_time_is_tried_again(fake, run):
    fake.not_rendered = 1  # a slow speech service refuses the first try
    program = run("plan-evening")
    assert program.ends() == 0, "\n".join(program.lines)
    assert len(calls(fake, "voice/say")) == 2 and fake.says == [fake.slow_answer]
    assert states(fake, "plan-evening")[-1] == "over"


def test_no_nod_for_an_answer_the_voice_refused(fake, run):
    fake.say_outcome = {"outcome": "refused", "why": "the lamp is muted"}
    program = run("plan-evening")
    assert program.ends() == 1, program.lines  # not done: nobody heard it
    assert calls(fake, "voice/say") and program.said("refused")
    assert len(moves(fake, "plan-evening")) == 1  # the thinking sway only, no nod


def test_a_task_with_no_answer_says_nothing_and_gives_the_light_back(fake, run):
    fake.slow_answer = ""  # finished with no words
    program = run("plan-evening")
    assert program.ends() == 1, program.lines
    assert fake.says == []
    assert published(fake, "light/request")[-1]["claim"]["until_us"] <= (time.monotonic() - fake.boot) * 1e6
