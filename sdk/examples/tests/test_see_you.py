"""see-you on the fake lamp: think fast's line for the moment, said word for word as the robot looks their way
(a look asked as a skill's, its head lifting), once; a plain goodbye when think fast writes nothing; the
goodbye still said when the body drops the look."""

import time

from program_lamp import calls, moves, requests, states

# The voice's quiet gate (os/crates/voice/src/say.rs, quiet_for and URGENT_FROM; task_news.rs, QUIET_US):
# a say asked "quiet" waits, before it begins, for this long with no talk since the last turn.
QUIET_GATE_MS, URGENT_QUIET_GATE_MS, URGENT_FROM, NORMAL_PRIORITY = 15_000, 1_000, 8, 5


def test_now_thinks_a_line_turns_and_says_it(fake, run):
    fake.co2 = 1500  # stuffy
    program = run("see-you", "--now")
    assert program.ends(20) == 0, program.lines
    prompt = calls(fake, "think/fast")[0]
    assert "50 minutes" in prompt["prompt"] and "stuffy" in prompt["prompt"] and "system" in prompt
    assert fake.says == [fake.think_fast_text]
    assert calls(fake, "voice/say")[0] == {"text": fake.think_fast_text, "exact": True, "expires_in_ms": 8000}
    assert moves(fake, "see-you")[0]["frames"][1][2] < 0  # toward the left: base yaw to the robot's left
    request = requests(fake, "see-you")[0]
    assert (request["source"], request["priority"]) == ("skill:see-you", "skill")
    assert "over" in states(fake, "see-you")  # the look, played whole before it ended
    look_over = next(at for at, name, state, _ in fake.gestures if name == "see-you" and state == "over")
    assert program.said("'outcome': 'spoken'") and fake.said_at[0] < look_over  # said as it looks, not after


def test_a_dropped_look_still_says_goodbye(fake, run):
    fake.drop_why = "dropped: someone is talking"
    program = run("see-you", "--now")
    assert program.ends(20) == 0, program.lines
    assert program.said("no look:") and program.said("someone is talking")
    assert fake.says == [fake.think_fast_text]


def test_a_blank_line_from_think_fast_is_a_plain_goodbye(fake, run):
    # The reviewer's case: think fast answers with only white space.
    for blank in ("   \n  ", '""'):
        fake.think_fast_text, fake.says = blank, []
        program = run("see-you", "--now")
        assert program.ends(20) == 0, program.lines
        assert fake.says == ["See you later."]


def test_it_says_goodbye_once_after_a_long_sitting_only(fake, run):
    program = run("see-you")
    time.sleep(1.5)
    fake.stood_up(10 * 60)  # a short sitting: nothing
    time.sleep(1.5)
    assert calls(fake, "think/fast") == []
    assert program.alive()
    fake.stood_up(45 * 60, side="right")
    program.wait_for(lambda: fake.says, timeout=10, what="a goodbye")
    assert moves(fake, "see-you")[0]["frames"][1][2] > 0  # toward the right
    fake.stood_up(90 * 60)  # again within two hours: not again
    time.sleep(2)
    assert len(fake.says) == 1 and len(calls(fake, "think/fast")) == 1
    assert program.alive()


def test_the_goodbye_can_begin_before_it_expires(fake, run):
    # The lead's walk on a robot, 3 Dec: --now printed "See you later. {'outcome': 'expired'}". Asked
    # quiet, under priority 8, it waited for the voice's 15 s quiet gate, past its own 8 s to begin.
    program = run("see-you", "--now")
    assert program.ends(20) == 0, program.lines
    request = calls(fake, "voice/say")[0]
    gate = 0  # not quiet: an exact line waits only while someone talks with the robot
    if request.get("quiet"):
        gate = URGENT_QUIET_GATE_MS if request.get("priority", NORMAL_PRIORITY) >= URGENT_FROM else QUIET_GATE_MS
    assert request["expires_in_ms"] > gate, request
