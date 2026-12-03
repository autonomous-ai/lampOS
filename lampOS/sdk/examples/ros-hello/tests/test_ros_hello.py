"""ros-hello on the fake lamp: a nod and a glow when someone is back after a minute, one goodbye with a look
after a long sitting, and the quiet in between."""

import time


def waits(ready, seconds: float = 5.0) -> bool:
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if ready():
            return True
        time.sleep(0.02)
    return False


def nods(fake) -> list[dict]:
    return [r for r in fake.body.asked if r.get("gesture") == "nod"]


def moves(fake) -> list[dict]:
    return [r for r in fake.body.asked if isinstance(r.get("move"), dict)]


def test_back_after_a_minute_the_lamp_nods(program, fake):
    fake.present(False, nobody_s=90)
    fake.present(True)
    assert waits(lambda: nods(fake))
    request = nods(fake)[0]
    assert (request["source"], request["priority"]) == ("skill:ros-hello", "skill")


def test_back_after_a_short_while_no_nod(program, fake):
    fake.present(False, nobody_s=20)
    fake.present(True)
    time.sleep(0.5)
    assert nods(fake) == []


def test_someone_who_was_never_away_no_nod(program, fake):
    fake.present(True)
    fake.present(True)
    time.sleep(0.5)
    assert nods(fake) == []


def test_one_nod_for_one_return(program, fake):
    fake.present(False, nobody_s=120)
    fake.present(True)
    fake.present(True)
    assert waits(lambda: nods(fake))
    time.sleep(0.5)
    assert len(nods(fake)) == 1


def test_a_long_sitting_ends_with_a_look_and_a_goodbye(program, fake):
    fake.stood_up(45 * 60, side="left")
    assert waits(lambda: fake.said and moves(fake))
    assert fake.said == [{"text": "See you later.", "exact": True, "quiet": True, "expires_in_ms": 8000}]
    move = moves(fake)[0]
    assert (move["source"], move["priority"]) == ("skill:ros-hello", "skill")
    assert move["move"]["frames"][1][2] < 0  # toward the left


def test_the_right_side_looks_right(program, fake):
    fake.stood_up(45 * 60, side="right")
    assert waits(lambda: moves(fake))
    assert moves(fake)[0]["move"]["frames"][1][2] > 0


def test_a_short_sitting_says_nothing(program, fake):
    fake.stood_up(10 * 60)
    time.sleep(0.5)
    assert fake.said == [] and moves(fake) == []


def test_one_goodbye_in_the_hours_between(program, fake):
    fake.stood_up(45 * 60)
    assert waits(lambda: fake.said)
    fake.stood_up(90 * 60)
    time.sleep(0.7)
    assert len(fake.said) == 1
