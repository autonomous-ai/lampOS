"""hello-nod and clap-light on the fake lamp: the nod, its glow and a nod the body drops; claps in pairs, heard
as ears/sudden says them (a loud clap, a knock, pai sim's) and in the room's level, where talk and the robot's own
voice are no claps, and a clap heard both ways counts once."""

import time

import pytest

from program_lamp import calls, published

NOD = {"gesture": "nod", "source": "skill:hello-nod", "priority": "skill"}


def test_hello_nod_greets_a_face_back_after_a_minute(fake, run):
    program = run("hello-nod")  # the desk has been empty for 10 minutes
    time.sleep(2.5)
    assert calls(fake, "body/mood") == []  # the kept "nobody" is no arrival
    fake.arrive("face")
    program.wait_for(lambda: calls(fake, "body/mood"), timeout=5, what="a nod")
    assert calls(fake, "body/mood") == [NOD]  # asked as a skill's, so a conversation beginning ends it
    glow = published(fake, "light/request")[0]  # asked as the nod was: together
    assert glow["light"] == {"on": True, "colour": "warm", "level": 3}
    assert glow["claim"]["clock_id"] == fake.clock_id and glow["claim"]["priority"] == "skill"
    assert glow["claim"]["source"].startswith("skill:hello-nod#")  # the program's own claim on the ring
    lamp_now_us = (time.monotonic() - fake.boot) * 1e6
    assert 7e6 < glow["claim"]["until_us"] - lamp_now_us <= 10e6  # about 10 s, on the robot's clock
    program.wait_for(lambda: program.said("welcome back"), timeout=6, what="the nod played (3.1 s)")
    time.sleep(2)
    assert len(calls(fake, "body/mood")) == 1 and len(published(fake, "light/request")) == 1  # once, not every second
    assert program.alive()


def test_hello_nod_says_why_the_body_dropped_its_nod(fake, run):
    fake.drop_why = "dropped: the robot is asleep"
    program = run("hello-nod")
    time.sleep(2.5)
    fake.arrive("face")
    program.wait_for(lambda: program.said("no nod:"), timeout=5, what="the drop said")
    assert program.said("the robot is asleep") and not program.said("welcome back")
    assert published(fake, "light/request")  # the glow still asked: a light is no move
    assert program.alive()


def test_hello_nod_lets_short_absences_and_voices_pass(fake, run):
    fake.arrive("face")
    program = run("hello-nod")
    time.sleep(2)
    fake.leave()
    time.sleep(3)  # a few seconds away: you never really left
    fake.arrive("face")
    time.sleep(2.5)
    fake.someone, fake.nobody_since = False, time.monotonic() - 300
    time.sleep(2)
    fake.arrive("voice")  # heard, not seen: no nod at a voice in the room
    time.sleep(2.5)
    assert calls(fake, "body/mood") == [], program.lines
    assert program.alive()  # it listened all along, not crashed at its start


def test_clap_light_toggles_on_a_pair_of_sudden_claps_only(fake, run):
    program = run("clap-light")
    time.sleep(1.5)
    fake.clap()
    time.sleep(2)  # one clap alone
    fake.clap(peak_db=-45)  # a soft knock
    time.sleep(0.4)
    fake.clap(peak_db=-45)
    time.sleep(1.5)
    assert published(fake, "light/command") == []
    assert program.alive()
    fake.clap()
    time.sleep(0.4)
    fake.clap()
    program.wait_for(lambda: published(fake, "light/command"), timeout=3, what="the light")
    assert published(fake, "light/command") == [{"on": False, "colour": "orange", "level": 2}]
    time.sleep(1.5)
    fake.clap()
    time.sleep(0.5)
    fake.clap()
    program.wait_for(lambda: len(published(fake, "light/command")) == 2, timeout=3, what="the light back on")
    assert published(fake, "light/command")[-1] == {"on": True, "colour": "orange", "level": 2}
    assert program.said("light off") and program.said("light on")


def test_clap_light_hears_claps_in_the_rooms_level(fake, run):
    # The lead's walk on a real robot, 3 Dec: claps beside it never reached ears/sudden's 30 dB in 20 ms. In the
    # room's level, 10 a second, a clap is a tenth well over the quiet with quiet on both sides.
    program = run("clap-light")
    time.sleep(2)  # listening
    fake.clap_level(18)
    time.sleep(0.5)
    fake.clap_level(14, tenths=2)  # a softer one, across two tenths
    program.wait_for(lambda: published(fake, "light/command"), timeout=3, what="the light")
    assert published(fake, "light/command") == [{"on": False, "colour": "orange", "level": 2}]
    time.sleep(1.5)
    fake.clap_level(20)
    time.sleep(0.6)
    fake.clap_level(20)
    program.wait_for(lambda: len(published(fake, "light/command")) == 2, timeout=3, what="the light back on")
    assert published(fake, "light/command")[-1] == {"on": True, "colour": "orange", "level": 2}


def test_talk_the_lamps_own_voice_and_lone_or_soft_claps_switch_nothing(fake, run):
    program = run("clap-light")
    time.sleep(2)
    fake.talk(5)  # five seconds of talk beside the robot: loud tenths, never quiet between them
    time.sleep(5.5)
    fake.talk(3, own_voice=True)  # the robot's own voice, louder
    time.sleep(3.5)
    for _ in range(2):  # clap-like tenths in the robot's own voice
        fake.clap_level(22, own_voice=True)
        time.sleep(0.5)
    time.sleep(1)
    for _ in range(2):  # too soft: under 13 dB over the quiet
        fake.clap_level(10)
        time.sleep(0.5)
    time.sleep(1)
    fake.clap_level(18, tenths=3)  # three loud tenths: no clap is that long
    time.sleep(0.5)
    fake.clap_level(18, tenths=3)
    time.sleep(1)
    fake.clap_level(18)  # two claps too far apart
    time.sleep(2)
    fake.clap_level(18)
    time.sleep(1.5)
    assert published(fake, "light/command") == [], program.lines
    assert program.alive()


def test_typing_beside_the_lamp_switches_nothing(fake, run):
    # Key clicks: a tenth each, up to 12 dB over the quiet, in typing's rhythm (pairs a clap's distance apart),
    # then a word's burst. At the default rise, 13 dB, none is a clap.
    program = run("clap-light")
    time.sleep(2)
    for over in (12, 11, 12, 10, 12, 11):
        fake.clap_level(over)
        time.sleep(0.3)
    fake.tenths.extend((over, False) for over in (9, 12, 8, 11, 10, 12, 9))
    time.sleep(2)
    assert published(fake, "light/command") == [], program.lines
    assert program.alive()


def test_clap_light_takes_softer_claps_with_its_knob(fake, run, monkeypatch):
    # The owner's walk, 3 Dec: a recording's softer claps, 8 to 13 dB over the quiet, were missed. CLAP_RISE_DB
    # lowers the rise for a quiet room, with no edit to the program.
    monkeypatch.setenv("CLAP_RISE_DB", "9")
    program = run("clap-light")
    time.sleep(2)
    fake.clap_level(10)
    time.sleep(0.5)
    fake.clap_level(10)
    program.wait_for(lambda: published(fake, "light/command"), timeout=3, what="the light, for two soft claps")
    assert published(fake, "light/command") == [{"on": False, "colour": "orange", "level": 2}]


@pytest.mark.parametrize("queued_quiet", [0, 4])
def test_a_loud_clap_heard_both_ways_counts_once(fake, run, queued_quiet):
    program = run("clap-light")
    time.sleep(2)
    # A backlog delays the loud window. Both reports must still describe that same clap.
    fake.tenths.extend([(0.0, False)] * queued_quiet)
    fake.loud_clap()  # in the level, and as ears/sudden 300 ms after it began: one clap, not a pair
    time.sleep(2)
    assert published(fake, "light/command") == [], program.lines
    fake.loud_clap()
    time.sleep(0.5)
    fake.loud_clap()
    program.wait_for(lambda: published(fake, "light/command"), timeout=3, what="the light")
    time.sleep(1.5)
    assert published(fake, "light/command") == [{"on": False, "colour": "orange", "level": 2}]  # once, not twice
