"""lamp.move(): degrees from standing in, the body's encoder counts out, on body/mood."""

from __future__ import annotations

import re

import pytest

import lamp

# Each pose and the counts lamp-school's toCounts (lamp-school/src/lamp/body.ts) gives for it, worked
# out by Node from its own expression, Math.round((deg * WAY[i]) / (360 / 4096)) with WAY
# [-1, 1, 1, 1, 1]: the same pose is the same counts on Mirror and here.
LAMP_SCHOOL = [
    ([10, -5, 2.5, 45, -90], [-114, -57, 28, 512, -1024]),
    # Half a count each way: a half goes up (Python's round() would give 0, 0, 0, 2, -2).
    ([45 / 1024, 45 / 1024, -45 / 1024, 2.5 * 45 / 512, -2.5 * 45 / 512], [0, 1, 0, 3, -2]),
    ([-15, 7.3, -22, 30.05, 0.04], [171, 83, -250, 342, 0]),
]


@pytest.mark.parametrize(("degrees", "counts"), LAMP_SCHOOL)
def test_degrees_become_the_bodys_counts_as_lamp_school_makes_them(degrees, counts):
    assert lamp.move_counts([degrees]) == [counts]


def test_the_heads_pitch_is_up_and_the_rest_go_with_their_counts():
    assert lamp.MOVE_JOINTS == ("head_pitch", "head_roll", "base_yaw", "shoulder", "elbow")
    turn = 4096 / 360
    up, right = lamp.move_counts([[90, 0, 0, 0, 0], [0, 0, 90, 0, 0]])
    assert up == [round(-90 * turn), 0, 0, 0, 0]  # the head up is fewer counts
    assert right == [0, 0, round(90 * turn), 0, 0]  # the base to the lamp's right is more


def test_move_sends_exactly_the_bodys_move_on_body_mood(bridge, conn):
    nod_up = [[0, 0, 0, 0, 0], [10, 0, 0, 0, 0], [0, 0, 0, 0, 0]]
    assert conn.move(nod_up, step_ms=750, name="nod-up") == {"sent": True}
    assert bridge.calls == [
        (
            "body/mood",
            {"move": {"name": "nod-up", "step_ms": 750, "frames": [[0, 0, 0, 0, 0], [-114, 0, 0, 0, 0], [0, 0, 0, 0, 0]]}},
        )
    ]


def test_the_module_moves_its_default_lamp_with_the_defaults(bridge):
    lamp.connect("127.0.0.1", bridge.port)
    frames = [(0, 0, 0, 0, 0), (0, 0, 0, 45, -45), (0, 0, 0, 45, -45), (0, 0, 0, 0, 0)]  # tuples are frames too
    assert lamp.move(frames) == {"sent": True}
    leant = [0, 0, 0, 512, -512]
    assert bridge.calls == [("body/mood", {"move": {"name": "move", "step_ms": 600, "frames": [[0] * 5, leant, leant, [0] * 5]}})]


def test_a_frame_of_the_wrong_length_or_kind_is_refused_before_anything_is_sent(bridge, conn):
    with pytest.raises(ValueError, match="frame 1 has 4 values, not 5"):
        conn.move([[0, 0, 0, 0, 0], [1, 2, 3, 4], [0, 0, 0, 0, 0]])
    with pytest.raises(ValueError, match="a move has frames"):
        conn.move([])
    with pytest.raises(TypeError, match="frame 0 is not five numbers"):
        conn.move([5])
    with pytest.raises(TypeError, match="a list of frames"):
        conn.move("nod")
    with pytest.raises(TypeError, match="frame 0's base_yaw is not a number"):
        conn.move([[0, 0, "left", 0, 0]])
    with pytest.raises(TypeError, match="frame 0's head_pitch is not a number"):
        conn.move([[True, 0, 0, 0, 0]])
    with pytest.raises(ValueError, match="frame 0's elbow is nan"):
        conn.move([[0, 0, 0, 0, float("nan")]])
    with pytest.raises(ValueError, match="step_ms 0 is not from 40 to 1000"):
        conn.move([[0, 0, 0, 0, 0]], step_ms=0)
    with pytest.raises(ValueError, match="step_ms is a whole number"):
        conn.move([[0, 0, 0, 0, 0]], step_ms=7.5)  # type: ignore[arg-type]
    assert bridge.calls == []


def test_what_every_move_keeps_is_checked_and_reach_is_left_to_the_body(bridge, conn):
    # What the body asks of every move (moves.rs, check_reach) is refused here, unsent, in its words.
    up = [[0, 0, 0, 0, 0], [5, 0, 0, 0, 0], [0, 0, 0, 0, 0]]
    for bad, said in (
        (dict(frames=up, step_ms=39), "step_ms 39 is not from 40 to 1000"),
        (dict(frames=up, step_ms=1001), "step_ms 1001 is not from 40 to 1000"),
        (dict(frames=up, step_ms=40), "it lasts 80 ms (3 frames, 40 ms apart), not 1500 to 10000"),
        (dict(frames=[[0] * 5] * 12, step_ms=1000), "it lasts 11000 ms"),
        (dict(frames=[[0] * 5, [5, 0, 0, 0, 0]], step_ms=1000, ), "begins and ends standing"),
        (dict(frames=[[1, 0, 0, 0, 0], [5, 0, 0, 0, 0], [0] * 5], step_ms=1000), "begins and ends standing"),
        (dict(frames=up, step_ms=750, name="Look Up"), "'Look Up' is not a move's name"),
        (dict(frames=up, step_ms=750, name="x" * 33), "is not a move's name: 1 to 32 of a-z, 0-9, - and _"),
    ):
        with pytest.raises(ValueError, match=re.escape(said)):
            conn.move(**bad)
    assert bridge.calls == []
    # A sliver of a degree is no count: it still ends standing.
    assert conn.move([[0, 0, 0, 0, 0.01], [5, 0, 0, 0, 0], [0, 0, 0, 0, 0]], step_ms=750, name="look_up-2") == {"sent": True}
    # Past any lamp's reach: still sent; the body judges and says so on body/gesture.
    assert conn.move([[0, 0, 0, 0, 0], [0, 0, 0, 0, 170], [0, 0, 0, 0, 0]], step_ms=750) == {"sent": True}
    assert bridge.calls[1][1]["move"]["frames"][1] == [0, 0, 0, 0, 1934]
