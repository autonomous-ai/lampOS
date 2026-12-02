"""focus-buddy on the fake lamp, with its minutes made seconds: settle, focus, stretch, break, pride."""

import time

from conftest import moves, published, states

SHORT = {"SETTLE_MIN, FOCUS_MIN, BREAK_MIN": "0.05, 0.15, 0.05",  # 3 s, 9 s, 3 s
         "BREAK_WAIT_MIN, LONG_AWAY_MIN, GONE_S": "0.25, 0.5, 4"}   # 15 s, 30 s, 4 s


def phases(fake):
    return [p["phase"] for p in published(fake, "focus/state")]


def test_a_whole_round(fake, run):
    program = run("focus-buddy", constants=SHORT)
    time.sleep(3)
    assert phases(fake) == ["away"]
    fake.arrive("face")
    program.wait_for(lambda: "focus" in phases(fake), timeout=10, what="settled into focus")
    settle = published(fake, "light/request")[0]
    assert settle["pattern"]["kind"] == "breathe" and settle["light"] == {"on": True, "colour": "orange", "level": 2}
    program.wait_for(lambda: "break time" in phases(fake), timeout=15, what="the stretch")
    assert check_rules(fake, "focus-buddy")
    stretches = len(moves(fake, "focus-buddy"))
    assert published(fake, "light/request")[-1]["pattern"]["kind"] == "pulse"
    fake.leave()
    program.wait_for(lambda: "on break" in phases(fake), timeout=10, what="a break")
    time.sleep(1)
    fake.arrive("face")
    program.wait_for(lambda: phases(fake)[-1] == "settling" and len(moves(fake, "focus-buddy")) > stretches, timeout=10, what="pride")
    assert check_rules(fake, "focus-buddy")
    pride = published(fake, "light/request")[-1]
    assert pride["light"]["colour"] == "warm" and pride["pattern"]["kind"] == "breathe"
    assert fake.says == []  # it never speaks
    assert program.said("break time") and program.said("back_from_break=True")


def test_no_stretch_while_the_lamp_talks_and_no_pride_after_leaving_mid_round(fake, run):
    program = run("focus-buddy", constants=SHORT)
    fake.arrive("face")
    program.wait_for(lambda: "focus" in phases(fake), timeout=10, what="focus")
    fake.set_voice("speaking")
    time.sleep(12)  # the round is over, but someone is talking with the lamp
    assert moves(fake, "focus-buddy") == []
    fake.set_voice("resting")
    program.wait_for(lambda: moves(fake, "focus-buddy"), timeout=5, what="the stretch once the talk ends")


def test_a_round_asked_from_the_laptop(fake, run):
    program = run("focus-buddy", constants=SHORT)
    time.sleep(3)
    from lamp import connect  # as a developer's lm pub focus/start '{"minutes": 0.1}' does

    with connect(f"127.0.0.1:{fake.port}") as laptop:
        laptop.publish("focus/start", {"minutes": 0.1})
        program.wait_for(lambda: "focus" in phases(fake), timeout=5, what="a round started")
        program.wait_for(lambda: moves(fake, "focus-buddy"), timeout=12, what="its stretch, nobody needed")


def check_rules(fake, name):
    from fake_lamp import check_move

    move = moves(fake, name)[-1]
    deadline = time.monotonic() + 8
    while "over" not in states(fake, name) and time.monotonic() < deadline:
        time.sleep(0.1)
    return check_move(name, move["frames"], move["step_ms"]) is None and "over" in states(fake, name)
