"""little-dance on the fake lamp: in time with a beat, played whole by a body that keeps the rules."""

import re
import time

from conftest import moves, states

from fake_lamp import check_move


def dance_once(fake, run, beat_s):
    fake.arrive("face")
    fake.music, fake.beat_s, fake.loud_db = True, beat_s, 24.0
    program = run("little-dance")
    program.wait_for(lambda: moves(fake, "little-dance"), timeout=20, what="a dance")
    program.wait_for(lambda: "over" in states(fake, "little-dance") or "dropped" in states(fake, "little-dance"),
                     timeout=15, what="the body's answer")
    return program


def test_it_dances_in_time_with_a_half_second_beat(fake, run):
    program = dance_once(fake, run, 0.5)
    beat = float(re.search(r"a beat of ([\d.]+) s", "\n".join(program.lines)).group(1))
    assert abs(beat - 0.5) <= 0.1, program.lines
    move = moves(fake, "little-dance")[0]
    assert check_move("little-dance", move["frames"], move["step_ms"]) is None
    assert 1.5 <= (len(move["frames"]) - 1) * move["step_ms"] / 1000 <= 10
    assert states(fake, "little-dance") == ["began", "over"]


def test_it_finds_a_slower_beat(fake, run):
    program = dance_once(fake, run, 0.8)
    beat = float(re.search(r"a beat of ([\d.]+) s", "\n".join(program.lines)).group(1))
    assert abs(beat - 0.8) <= 0.1, program.lines
    assert "dropped" not in states(fake, "little-dance")


def test_it_rests_between_bars(fake, run):
    dance_once(fake, run, 0.6)
    time.sleep(12)  # the first move lasts under 10 s; then a rest of 15 to 35 s
    assert len(moves(fake, "little-dance")) == 1


def test_no_dance_without_music_someone_or_quiet(fake, run):
    fake.arrive("face")
    program = run("little-dance")
    time.sleep(10)  # someone there, no music
    fake.music, fake.someone = True, False  # music, nobody there
    time.sleep(10)
    fake.arrive("face")
    fake.set_voice("speaking")  # music while the lamp talks with someone
    time.sleep(10)
    assert moves(fake, "little-dance") == [], program.lines
