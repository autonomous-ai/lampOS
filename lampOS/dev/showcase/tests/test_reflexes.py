"""hello-nod and clap-light on the fake lamp: the nod, its glow and a nod the body drops; claps in pairs."""

import time

from conftest import calls, published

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
    assert 7e6 < glow["claim"]["until_us"] - lamp_now_us <= 10e6  # about 10 s, on the lamp's clock
    program.wait_for(lambda: program.said("welcome back"), timeout=6, what="the nod played (3.1 s)")
    time.sleep(2)
    assert len(calls(fake, "body/mood")) == 1 and len(published(fake, "light/request")) == 1  # once, not every second
    assert program.alive()


def test_hello_nod_says_why_the_body_dropped_its_nod(fake, run):
    fake.drop_why = "dropped: the lamp is asleep"
    program = run("hello-nod")
    time.sleep(2.5)
    fake.arrive("face")
    program.wait_for(lambda: program.said("no nod:"), timeout=5, what="the drop said")
    assert program.said("the lamp is asleep") and not program.said("welcome back")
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


def test_clap_light_toggles_on_a_pair_of_claps_only(fake, run):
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
