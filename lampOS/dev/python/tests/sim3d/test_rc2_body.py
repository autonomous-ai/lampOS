"""RC2 body contract: native 984ca4e500 and the real Python 0.1.32 client."""

import time

import numpy as np
import pytest
from test_sim import running_sim

import lamp
from lamp.sim3d.world import BODY_LIMITS, MOST_REPLACED_BYTES, Desk, move_refusal

NATIVE_NAMES = ["nod", "headshake", "greeting", "laugh", "shy", "stretching", "idle", "acknowledge", "curious", "happy", "caring", "surprised", "confused", "sleepy", "excited", "scanning", "dance_chill", "dance_groove", "dance_hype", "dance_waltz", "dance_jazz"]


def custom(name="custom", joint=2, counts=50):
    peak = [0] * 5
    peak[joint] = counts
    return {"name": name, "step_ms": 750, "frames": [[0] * 5, peak, [0] * 5]}


@pytest.fixture
def desk():
    instance = Desk()
    try:
        yield instance
    finally:
        instance.close()


def test_rc2_reach_is_counts_each_side_not_absolute_bounds(desk):
    joints = desk.body_limits["joints"]
    assert [joint["reach"] for joint in joints] == [
        {"low": value, "high": value} for value in (250, 350, 350, 200, 200)
    ]
    assert joints[0]["min"] == 1564 and joints[0]["max"] == 2524
    assert joints[3]["max"] - joints[3]["min"] == 2
    assert joints[4]["home"] == 2014
    assert desk.pose[4] == 1696  # Keep FT-10's distinct active standing pitch.
    assert desk.body_limits["gestures"] == NATIVE_NAMES


@pytest.mark.parametrize("name", NATIVE_NAMES)
def test_every_advertised_builtin_moves_and_restores_held_pose(desk, name):
    desk.gaze({"face": {"x": 0.1, "y": 0.3, "size": 0.2, "turned": 0}})
    anchor = desk.pose.copy()
    desk.mood({"gesture": name})
    samples = []
    for _ in range(70):  # the longest clip, stretching, is 6.5 s
        desk.advance(0.1)
        samples.append(desk.goal.copy())
    assert any(np.any(np.abs(sample - anchor) > 1) for sample in samples)
    assert desk.events == [{"name": name, "state": "began"}, {"name": name, "state": "over"}]
    assert desk.pose == pytest.approx(anchor)
    assert desk.goal == pytest.approx(anchor)


@pytest.mark.parametrize("joint,reach", list(enumerate((200, 200, 250, 350, 350))))
@pytest.mark.parametrize("sign", [-1, 1])
def test_admission_matches_each_advertised_reach(desk, joint, reach, sign):
    move = custom(joint=joint, counts=sign * reach)
    assert move_refusal(move) is None
    move["frames"][1][joint] += sign
    desk.mood({"move": move})
    event = desk.events[-1]
    assert event["state"] == "dropped"
    assert f"joint {joint} {sign * (reach + 1)} counts, farther than {reach}" in event["reason"]
    assert event["reason"].startswith('a move this body cannot play: move "custom": ')
    assert event["why"] == "dropped: " + event["reason"]
    assert not desk.sent_moves


def test_unknown_names_and_reserved_internal_names_are_not_public(desk):
    desk.mood({"gesture": "nod"})
    active = desk.motion
    for name in ("wave", "called", "tilt_left", "look_up", "settle"):
        desk.mood({"gesture": name})
        assert desk.events[-1] == {
            "name": name, "state": "dropped", "reason": "not a gesture this body has",
            "why": "dropped: not a gesture this body has",
        }
        assert desk.motion is active
    assert "own gestures" in move_refusal(custom("called"))


def test_file_moves_are_advertised_copied_and_distinct_from_sent_moves(desk):
    move = custom("file-move")
    desk.register_move(move)
    move["frames"][1][2] = 999
    assert desk.body_limits["gestures"] == NATIVE_NAMES + ["file-move"]
    assert BODY_LIMITS["gestures"] == NATIVE_NAMES
    desk.mood({"gesture": "file-move"})
    assert desk.motion[0] == "file-move"
    assert desk.motion[3][1, 0] - desk.pose[0] == 50
    desk.mood({"move": custom("file-move")})
    assert "a --moves file's move has the name" in desk.events[-1]["reason"]
    desk.mood({"move": custom("sent-only")})
    assert "sent-only" in desk.sent_moves  # Admission precedes busy refusal.
    assert "sent-only" not in desk.body_limits["gestures"]
    desk.mood({"gesture": "sent-only"})
    assert desk.events[-1]["reason"] == "not a gesture this body has"
    with pytest.raises(ValueError, match="already"):
        desk.register_move(custom("file-move"))


def test_native_sent_name_cap_reuse_and_replacement_budget(desk):
    for n in range(64):
        desk.mood({"move": custom(f"m{n}")})
    assert len(desk.sent_moves) == 64
    desk.mood({"move": custom("one-more")})
    assert desk.events[-1]["reason"] == (
        'a move this body cannot play: move "one-more": 64 moves of other names were '
        'sent already, none of a new name until the body restarts'
    )
    desk.mood({"move": custom("m1", counts=40)})
    assert desk.sent_moves["m1"]["frames"][1][2] == 40
    assert desk.events[-1]["reason"] == "busy, conversation"
    desk.replaced_bytes = MOST_REPLACED_BYTES
    desk.mood({"move": custom("m1", counts=30)})
    assert "changed already hold 4096 KB" in desk.events[-1]["reason"]
    desk.mood({"move": custom("m1", counts=40)})
    assert desk.events[-1]["reason"] == "busy, conversation"


def test_registered_file_names_have_separate_64_cap(desk):
    for n in range(64):
        desk.register_move(custom(f"f{n}"))
    with pytest.raises(ValueError, match="more than 64 moves"):
        desk.register_move(custom("extra"))
    desk.mood({"move": custom("sent")})
    assert desk.events[-1] == {"name": "sent", "state": "began"}


def test_busy_refusal_first_and_repeated_under_100_ms(desk):
    desk.mood({"gesture": "nod", "priority": "person"})
    timings = []
    for _ in range(20):
        started = time.monotonic()
        desk.mood({"move": custom("busy")})
        timings.append(time.monotonic() - started)
        assert desk.events[-1]["reason"] == "busy, person"
        assert desk.events[-1]["why"] == "dropped: busy, person"
    print(f"Desk.mood busy refusal: first={timings[0] * 1000:.3f} ms max={max(timings) * 1000:.3f} ms")
    assert max(timings) < 0.1


def test_sdk_032_gesture_reach_and_busy_refusal_over_wire(tmp_path):
    with running_sim(tmp_path) as (address, _), lamp.connect(address) as client:
        assert client.latest("body/limits")["gestures"] == NATIVE_NAMES
        assert client.gesture("headshake", timeout=8) == {"name": "headshake", "state": "over"}
        with pytest.raises(ValueError, match="did you mean 'headshake'"):
            client.gesture("headshak")
        with pytest.raises(ValueError, match="farther than a move may take it"):
            client.move([[0] * 5, [0, 0, -25, 0, 0], [0] * 5], step_ms=750, name="too-far")
        with client.listen("body/gesture", timeout=3) as events:
            client.think_fast("fence")
            client.gesture("nod", wait=False, priority="person")
            assert next(events) == {"name": "nod", "state": "began"}
            for _ in range(3):
                started = time.monotonic()
                with pytest.raises(lamp.ServiceError, match="busy, person"):
                    client.gesture("greeting", timeout=2)
                elapsed = time.monotonic() - started
                print(f"SDK gesture call to busy ServiceError: {elapsed * 1000:.3f} ms")
                assert elapsed < 0.1
