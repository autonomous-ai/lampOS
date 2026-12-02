"""focus-buddy on the fake lamp, with its minutes made seconds: settle, focus, stretch, break, pride; its
moves asked as a skill's; rounds asked from the laptop taken in order, checked and never piled up."""

import time

import lamp

from conftest import moves, published, requests, states

SHORT = {"SETTLE_MIN, FOCUS_MIN, BREAK_MIN": "0.05, 0.15, 0.05",  # 3 s, 9 s, 3 s
         "BREAK_WAIT_MIN, LONG_AWAY_MIN, GONE_S": "0.25, 0.5, 4"}   # 15 s, 30 s, 4 s


def phases(fake):
    return [p["phase"] for p in published(fake, "focus/state")]


def rounds(fake):
    """The minutes of each round begun, in order."""
    return [p.get("minutes") for p in published(fake, "focus/state") if p["phase"] == "focus"]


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
    assert {(r["source"], r["priority"]) for r in requests(fake, "focus-buddy")} == {("skill:focus-buddy", "skill")}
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


def test_no_stretch_while_the_lamp_talks(fake, run):
    program = run("focus-buddy", constants=SHORT)
    fake.arrive("face")
    program.wait_for(lambda: "focus" in phases(fake), timeout=10, what="focus")
    fake.set_voice("speaking")
    time.sleep(12)  # the round is over, but someone is talking with the lamp
    assert moves(fake, "focus-buddy") == []
    fake.set_voice("resting")
    program.wait_for(lambda: moves(fake, "focus-buddy"), timeout=5, what="the stretch once the talk ends")


def test_its_stretch_gives_way_when_someone_starts_talking(fake, run):
    program = run("focus-buddy", constants=SHORT)
    time.sleep(3)
    with lamp.connect(fake.address) as laptop:
        laptop.publish("focus/start", {"minutes": 0.1})
    program.wait_for(lambda: states(fake, "focus-buddy") == ["began"], timeout=15, what="the stretch under way")
    fake.set_voice("listening")
    program.wait_for(lambda: "dropped" in states(fake, "focus-buddy"), timeout=3, what="the stretch giving way")
    assert "over" not in states(fake, "focus-buddy")
    assert program.alive()


def test_a_round_asked_from_the_laptop(fake, run):
    program = run("focus-buddy", constants=SHORT)
    time.sleep(3)
    with lamp.connect(fake.address) as laptop:  # as a developer's lm pub focus/start '{"minutes": 0.1}' does
        laptop.publish("focus/start", {"minutes": 0.1})
        program.wait_for(lambda: "focus" in phases(fake), timeout=5, what="a round started")
        program.wait_for(lambda: moves(fake, "focus-buddy"), timeout=12, what="its stretch, nobody needed")


def test_rounds_asked_are_taken_in_order_the_newest_last(fake, run):
    # The reviewer's case: 10 then 25 began 25 and then 10.
    program = run("focus-buddy", constants=SHORT)
    time.sleep(3)
    with lamp.connect(fake.address) as laptop:
        laptop.publish("focus/start", {"minutes": 10})
        laptop.publish("focus/start", {"minutes": 25})
        program.wait_for(lambda: rounds(fake), timeout=5, what="a round begun")
        time.sleep(2.5)
    assert rounds(fake)[-1] == 25 and rounds(fake) in ([25], [10, 25]), rounds(fake)


def test_a_wrong_round_is_said_and_let_go(fake, run):
    program = run("focus-buddy", constants=SHORT)
    time.sleep(3)
    with lamp.connect(fake.address) as laptop:
        for wrong in ({"minutes": "oops"}, {"minutes": -1}, {"minutes": 0}, {"minutes": True}, {"minutes": 1e9},
                      {"minutes": None}, {"seconds": 30}, ["minutes", 5], "25"):
            laptop.publish("focus/start", wrong)
        time.sleep(2.5)
        assert rounds(fake) == [] and program.alive(), program.lines
        assert sum("focus/start takes" in line for line in program.lines) == 9
        laptop.publish("focus/start", {"minutes": 0.1})  # and a right one still works
        program.wait_for(lambda: rounds(fake) == [0.1], timeout=5, what="the right round")


def test_a_thousand_rounds_asked_keep_only_the_newest(fake, run):
    program = run("focus-buddy", constants=SHORT)
    time.sleep(3)
    with lamp.connect(fake.address) as laptop:
        for n in range(1000):
            laptop.publish("focus/start", {"minutes": 1 + n % 50})
        laptop.publish("focus/start", {"minutes": 0.2})
        program.wait_for(lambda: rounds(fake) and rounds(fake)[-1] == 0.2, timeout=10, what="the newest round")
        time.sleep(2.5)
    assert rounds(fake)[-1] == 0.2 and len(rounds(fake)) < 20, rounds(fake)  # not one round for each asked
    assert program.alive()


def check_rules(fake, name):
    from fake_lamp import check_move

    move = moves(fake, name)[-1]
    deadline = time.monotonic() + 8
    while "over" not in states(fake, name) and time.monotonic() < deadline:
        time.sleep(0.1)
    return check_move(name, move["frames"], move["step_ms"]) is None and "over" in states(fake, name)
