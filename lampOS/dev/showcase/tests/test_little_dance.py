"""little-dance on the fake lamp: in time with a beat, played whole by a body that keeps the rules, given
way to a conversation, and never on stale senses."""

import re
import time

from conftest import moves, requests, states

from fake_lamp import check_move


def dance_once(fake, run, beat_s):
    fake.arrive("face")
    fake.music, fake.beat_s, fake.loud_db = True, beat_s, 24.0
    program = run("little-dance")
    program.wait_for(lambda: moves(fake, "little-dance"), timeout=20, what="a dance")
    return program


def body_said(fake, program):
    program.wait_for(lambda: {"over", "dropped"} & set(states(fake, "little-dance")), timeout=15, what="the body's word")


def test_it_dances_in_time_with_a_half_second_beat(fake, run):
    program = dance_once(fake, run, 0.5)
    body_said(fake, program)
    beat = float(re.search(r"a beat of ([\d.]+) s", "\n".join(program.lines)).group(1))
    assert abs(beat - 0.5) <= 0.1, program.lines
    move = moves(fake, "little-dance")[0]
    assert check_move("little-dance", move["frames"], move["step_ms"]) is None
    assert 1.5 <= (len(move["frames"]) - 1) * move["step_ms"] / 1000 <= 10
    assert states(fake, "little-dance") == ["began", "over"]
    program.wait_for(lambda: program.said("  danced"), timeout=3, what="the dance waited for to its end")


def test_it_finds_a_slower_beat(fake, run):
    program = dance_once(fake, run, 0.8)
    body_said(fake, program)
    beat = float(re.search(r"a beat of ([\d.]+) s", "\n".join(program.lines)).group(1))
    assert abs(beat - 0.8) <= 0.1, program.lines
    assert "dropped" not in states(fake, "little-dance")


def test_a_dance_gives_way_the_moment_someone_talks(fake, run):
    program = dance_once(fake, run, 0.6)
    request = requests(fake, "little-dance")[0]
    assert (request["source"], request["priority"]) == ("skill:little-dance", "skill")  # who asks, on the wire
    program.wait_for(lambda: states(fake, "little-dance") == ["began"], timeout=5, what="the dance under way")
    time.sleep(1.0)
    fake.set_voice("listening")  # someone starts talking to the lamp, mid-dance
    program.wait_for(lambda: "dropped" in states(fake, "little-dance"), timeout=3, what="the dance ending")
    assert [why for _, name, state, why in fake.gestures if name == "little-dance" and state == "dropped"] == [
        "ended: by conversation"]
    program.wait_for(lambda: program.said("the dance stopped:"), timeout=3, what="the drop said")
    assert program.said("ended: by conversation")
    assert "over" not in states(fake, "little-dance")
    time.sleep(3)
    assert len(moves(fake, "little-dance")) == 1  # and no new dance while they talk
    assert program.alive()


def test_it_rests_between_bars(fake, run):
    program = dance_once(fake, run, 0.6)
    time.sleep(12)  # the first move lasts under 10 s; then a rest of 15 to 35 s
    assert len(moves(fake, "little-dance")) == 1
    assert program.alive()


def test_no_dance_without_music_or_while_the_lamp_talks(fake, run):
    fake.arrive("face")
    program = run("little-dance")
    time.sleep(10)  # someone there, no music
    fake.set_voice("speaking")  # music while the lamp talks with someone
    fake.music, fake.beat_s, fake.loud_db = True, 0.5, 24.0
    time.sleep(10)
    assert moves(fake, "little-dance") == [], program.lines
    assert program.alive()


def test_music_alone_is_enough_with_nobody_seen(fake, run):
    # The lead on Kai (3 Dec): a dance needs no person seen, only music and a lamp not talking.
    fake.music, fake.beat_s, fake.loud_db = True, 0.6, 24.0
    assert not fake.someone
    program = run("little-dance")
    program.wait_for(lambda: moves(fake, "little-dance"), timeout=20, what="a dance with nobody seen")
    move = moves(fake, "little-dance")[0]
    assert check_move("little-dance", move["frames"], move["step_ms"]) is None
    assert max(abs(frame[2]) for frame in move["frames"]) >= 12  # a sway big enough to see


def test_no_voice_state_yet_counts_as_resting(fake, run):
    # A quiet lamp may have said no voice/state yet: the dance doesn't wait for one forever.
    fake.no_voice_state = True
    fake.music, fake.beat_s, fake.loud_db = True, 0.6, 24.0
    program = run("little-dance")
    program.wait_for(lambda: moves(fake, "little-dance"), timeout=20, what="a dance with no voice state")


def test_no_dance_on_stale_music_or_presence(fake, run):
    # The reviewer's case: 8.8 s of music and presence while the voice is busy, then the ears and eyes stop
    # for 4 s, and only voice=resting comes. What was heard and seen before is no reason to dance now.
    fake.set_voice("speaking")
    fake.arrive("face")
    fake.music, fake.beat_s, fake.loud_db = True, 0.5, 24.0
    program = run("little-dance")
    time.sleep(8.8)
    fake.senses_quiet = True
    time.sleep(4)
    fake.set_voice("resting")
    time.sleep(6)
    assert moves(fake, "little-dance") == [], program.lines
    assert program.alive()
    fake.senses_quiet = False  # the senses back: a fresh song, so it may dance again
    program.wait_for(lambda: moves(fake, "little-dance"), timeout=20, what="a dance on fresh music")
