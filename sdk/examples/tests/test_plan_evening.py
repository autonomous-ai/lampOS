"""plan-evening on the fake lamp: think slow's steps, the warm glow and sway, the answer said, a nod; the glow
held all through a long think, the moves one after another, the words within the voice's bytes, no nod for an
answer not heard, and a quiet Ctrl-C that gives the light back."""

import time

import pytest

from program_lamp import calls, moves, published, states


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
    assert calls(fake, "think/slow") == [{"task": "Plan my evening in two short sentences.", "say": False}]  # it says it itself
    assert program.said("step 1: call web_search") and program.said("step 3: reply")  # each step, no words
    lights = published(fake, "light/request")  # a warm glow on the robot's clock, then given back
    assert lights[0]["light"] == {"on": True, "colour": "warm", "level": 3}
    assert lights[0]["claim"]["clock_id"] == fake.clock_id and lights[0]["claim"]["source"].startswith("skill:plan-evening#")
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


def test_the_glow_is_held_all_through_a_long_think(fake, run):
    # The reviewer's case: the glow was asked again only between moves, so a long move let it lapse. The
    # kit holds it now, asked again every 4 s on a thread of its own, each time for 10 s, while moves play.
    fake.slow_delay = 14.0
    program = run("plan-evening")
    assert program.ends() == 0, "\n".join(program.lines)
    glow = published(fake, "light/request")[0]["claim"]["source"]  # its one light, by its claim
    lights = [r for r in published(fake, "light/request") if r["claim"]["source"] == glow]
    held, given_back = lights[:-1], lights[-1]
    assert len(held) >= 4, held  # 14 s of thinking: asked at 0, 4, 8 and 12 s at least
    untils = [r["claim"]["until_us"] for r in held]
    asked_at = [until - 10e6 for until in untils]  # each asked for 10 s from when it was asked
    assert all(next_at < until for until, next_at in zip(untils, asked_at[1:])), untils  # never lapsed
    assert given_back["claim"]["until_us"] <= (time.monotonic() - fake.boot) * 1e6
    assert len(moves(fake, "plan-evening")) >= 3  # sways while it thought (each step's, 8 s apart), and the nod


@pytest.mark.fast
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
    fake.say_outcome = {"outcome": "refused", "why": "the robot is muted"}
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


def test_ctrl_c_while_it_thinks_ends_quietly_and_gives_the_light_back(fake, run):
    fake.slow_delay = 30.0
    program = run("plan-evening")
    program.wait_for(lambda: program.said("thinking:") and published(fake, "light/request"), timeout=10, what="thinking")
    time.sleep(1)
    assert program.interrupt() == 130  # interrupted, as a shell says it
    assert not program.said("Traceback") and not program.said("KeyboardInterrupt"), program.lines
    assert published(fake, "light/request")[-1]["claim"]["until_us"] <= (time.monotonic() - fake.boot) * 1e6
