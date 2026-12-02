"""see-you on the fake lamp: think fast's line for the moment, a look, said once."""

import time

from conftest import calls, moves, states


def test_now_thinks_a_line_turns_and_says_it(fake, run):
    fake.co2 = 1500  # stuffy
    program = run("see-you", "--now")
    program.wait_for(lambda: program.process.poll() is not None, timeout=20, what="the program to end")
    assert program.process.returncode == 0, program.lines
    prompt = calls(fake, "think/fast")[0]
    assert "50 minutes" in prompt["prompt"] and "stuffy" in prompt["prompt"] and "system" in prompt
    assert fake.says == [fake.think_fast_text]
    assert calls(fake, "voice/say")[0] == {"text": fake.think_fast_text, "exact": True, "quiet": True, "expires_in_ms": 8000}
    assert moves(fake, "see-you")[0]["frames"][1][2] < 0  # toward the left: base yaw to the lamp's left
    program.wait_for(lambda: "over" in states(fake, "see-you"), timeout=5, what="the look, played whole")


def test_it_says_goodbye_once_after_a_long_sitting_only(fake, run):
    program = run("see-you")
    time.sleep(1.5)
    fake.stood_up(10 * 60)  # a short sitting: nothing
    time.sleep(1.5)
    assert calls(fake, "think/fast") == []
    fake.stood_up(45 * 60, side="right")
    program.wait_for(lambda: fake.says, timeout=10, what="a goodbye")
    assert moves(fake, "see-you")[0]["frames"][1][2] > 0  # toward the right
    fake.stood_up(90 * 60)  # again within two hours: not again
    time.sleep(2)
    assert len(fake.says) == 1 and len(calls(fake, "think/fast")) == 1
