"""Reported simulator/native mismatches, with real client wire controls."""

import base64
import logging
import socket
import time
from concurrent.futures import ThreadPoolExecutor

import numpy as np
import pytest
from test_sim import running_sim
from websockets.exceptions import InvalidMessage

import lamp
from lamp.sim3d.ring import Ring
from lamp.sim3d.server import IgnoreEmptyProbe
from lamp.sim3d.world import RAD, STAND, Desk, move_refusal


def move(name, priority="conversation"):
    return {"move": {"name": name, "step_ms": 750,
                     "frames": [[0] * 5, [0, 0, 50, 0, 0], [0] * 5]}, "priority": priority}


def test_equal_priority_refuses_new_move_and_first_finishes():
    desk = Desk()
    try:
        desk.mood(move("first"))
        active = desk.motion
        desk.advance(0.1)
        desk.mood(move("second"))
        assert desk.motion is active
        assert desk.events[-1] == {"name": "second", "state": "dropped", "why": "dropped: busy, conversation", "reason": "busy, conversation"}
        for _ in range(16):
            desk.advance(0.1)
        assert desk.events == [
            {"name": "first", "state": "began"},
            {"name": "second", "state": "dropped", "why": "dropped: busy, conversation", "reason": "busy, conversation"},
            {"name": "first", "state": "over"},
        ]
    finally:
        desk.close()


def test_higher_priority_can_interrupt_lower_priority():
    desk = Desk()
    try:
        desk.mood(move("first", "skill"))
        desk.mood(move("second", "person"))
        assert desk.motion[0] == "second"
        assert desk.events[-2:] == [
            {"name": "first", "state": "dropped", "why": "ended: by person", "reason": "ended by person"},
            {"name": "second", "state": "began"},
        ]
    finally:
        desk.close()


def test_two_waiting_clients_refuse_second_without_cancelling_first(tmp_path):
    with (
        running_sim(tmp_path) as (address, _),
        lamp.connect(address) as first,
        lamp.connect(address) as second,
        first.listen("body/gesture", timeout=3) as events,
        ThreadPoolExecutor(1) as pool,
    ):
        first.think_fast("subscription fence")
        frames = [[0] * 5, [0, 0, 5, 0, 0], [0] * 5]
        played = pool.submit(first.move, frames, step_ms=1000, name="first", wait=True, timeout=4)
        assert next(events) == {"name": "first", "state": "began"}
        start = time.monotonic()
        with pytest.raises(lamp.ServiceError, match="busy, conversation"):
            second.move(frames, step_ms=1000, name="second", wait=True, timeout=3)
        assert time.monotonic() - start < 1  # refusal target: no wait for the active move
        assert played.result(timeout=4) == {"name": "first", "state": "over"}


@pytest.fixture(scope="module")
def parity_sim(tmp_path_factory):
    with running_sim(tmp_path_factory.mktemp("parity-mirror")) as instance:
        yield instance


@pytest.mark.parametrize("value", [{"colour": "blue"}, {"on": False}, {"level": 2}, {}, None])
def test_partial_light_is_rejected_without_mutating_person_setting(value):
    base = {"on": True, "colour": "warm", "level": 4}
    ring = Ring("sim", base)
    with pytest.raises(ValueError):
        ring.command(value)
    assert ring.person == base and ring.order == 0


@pytest.mark.parametrize("missing", ["x", "y", "size", "turned"])
def test_incomplete_gaze_cannot_move_head(missing):
    desk = Desk()
    try:
        face = {"x": 0.8, "y": 0, "size": 0.2, "turned": 0}
        del face[missing]
        initial = desk.goal.copy()
        with pytest.raises(ValueError, match="size and turned"):
            desk.gaze({"face": face})
        assert (desk.goal == initial).all()
    finally:
        desk.close()


def test_wave_is_not_a_native_builtin(parity_sim):
    with lamp.connect(parity_sim[0]) as client, client.listen("body/gesture", timeout=2) as events:
        client.think_fast("fence")
        client.call("body/mood", {"gesture": "wave"})
        assert next(events) == {"name": "wave", "state": "dropped", "why": "dropped: not a gesture this body has", "reason": "not a gesture this body has"}


def test_speech_limit_counts_utf8_bytes_and_rejects_controls(parity_sim):
    with lamp.connect(parity_sim[0]) as client:
        for text in ("x" * 900, "é" * 450):
            assert client.call("voice/say", {"text": text}) == {"outcome": "spoken"}
        for text in ("x" * 901, "é" * 451, "hello\nthere", "hi\x7f", "\x85", " "):
            with pytest.raises(lamp.ServiceError, match="900 speech bytes"):
                client.call("voice/say", {"text": text})


def test_air_repeats_and_synthetic_mic_decodes(parity_sim):
    with lamp.connect(parity_sim[0]) as client, client.listen("air/state", timeout=6) as air:
        assert next(air)["co2_ppm"] == 540
        start = time.monotonic()
        assert next(air)["co2_ppm"] == 540
        assert time.monotonic() - start < 5.5
        for topic in ("mic1/audio", "mic2/audio"):
            with client.listen(topic, timeout=2) as blocks:
                first, second = next(blocks), next(blocks)
            assert first["audio"]["sample_rate"] == 16000
            assert first["audio"]["channels"] == 1
            assert first["audio"]["sample_format"] == "S16LE"
            assert second["audio"]["sequence"] > first["audio"]["sequence"]
            assert base64.b64decode(first["pcm_b64"], validate=True) == bytes(640)


def test_local_thought_depends_on_prompt(parity_sim):
    with lamp.connect(parity_sim[0]) as client:
        hello = client.think_fast("Say hello")
        bye = client.think_fast("Say goodbye")
        assert "Hello" in hello and "later" in bye and hello != bye
        assert client.think_fast("Explain a blue sky").startswith("Simulated reply:")


def test_empty_probe_filter_keeps_other_errors():
    error = InvalidMessage("did not receive a valid HTTP request")
    record = logging.LogRecord("sim", logging.ERROR, "", 0, "opening handshake failed", (),
                               (InvalidMessage, error, None))
    error.__cause__ = EOFError("connection closed while reading HTTP request line")
    assert not IgnoreEmptyProbe().filter(record)
    error.__cause__ = ValueError("malformed request")
    assert IgnoreEmptyProbe().filter(record)


def test_tcp_probe_does_not_print_traceback(tmp_path):
    with (tmp_path / "stderr.log").open("w+") as errors:
        with running_sim(tmp_path, stderr=errors) as (address, _):
            host, port = address.split(":")
            with socket.create_connection((host, int(port)), timeout=2):
                pass
            with lamp.connect(address) as client:
                assert client.think_fast("after probe")
        errors.seek(0)
        assert "InvalidMessage" not in errors.read()


def test_recorded_product_yaw_admission_boundary():
    desk = Desk()
    try:
        request = move("wide")
        request["move"]["frames"][1][2] = 250
        assert move_refusal(request["move"]) is None
        desk.mood(request)
        maximum = STAND[0]
        # Sample every physics step so the 750 ms apex is not skipped by 100 ms reads.
        for _ in range(900):
            desk.advance(0.002)
            maximum = max(maximum, round(desk.joints()["commanded"][0] / RAD + 2048))
        assert maximum == STAND[0] + 250
        assert desk.events[-1] == {"name": "wide", "state": "over"}
        # 251 is the boundary; 341 is the real lamp's refused 30-degree request.
        for counts in (251, 341):
            request["move"]["frames"][1][2] = counts
            desk.mood(request)
            why = f"frame 1 takes joint 2 {counts} counts, farther than 250, this lamp's yaw reach (--reach)"
            assert move_refusal(request["move"]) == why
            reason = f'a move this body cannot play: move "wide": {why}'
            assert desk.events[-1] == {"name": "wide", "state": "dropped",
                                       "why": f"dropped: {reason}", "reason": reason}
            assert desk.motion is None
    finally:
        desk.close()


def test_repeated_nods_restore_pose_and_keep_person_visible():
    desk = Desk()
    try:
        for _ in range(60):
            desk.advance(0.1)
        before = desk.joints()["commanded"]
        assert desk.faces()["faces"]
        for _ in range(2):
            desk.mood({"gesture": "nod"})
            for _ in range(12):
                desk.advance(0.1)
            assert desk.joints()["commanded"] == pytest.approx(before, abs=RAD / 2)
        assert desk.faces()["faces"]
    finally:
        desk.close()


def test_custom_pitch_returns_to_gaze_adjusted_pose():
    desk = Desk()
    try:
        desk.gaze({"face": {"x": 0.3, "y": 0.4, "size": 0.2, "turned": 0}})
        for _ in range(12):
            desk.advance(0.1)
        before = desk.joints()["commanded"]
        request = move("pitch")
        request["move"]["frames"][1] = [80, 0, 0, 0, 0]
        desk.mood(request)
        for _ in range(20):
            desk.advance(0.1)
        assert desk.joints()["commanded"] == pytest.approx(before, abs=RAD / 2)
        assert np.array(desk.pose) == pytest.approx(STAND + [48, 0, 0, 0, 40])
    finally:
        desk.close()


# Native Priority order; exercise each holder and incoming request type independently.
@pytest.mark.parametrize("holder_named,incoming_named", [(False, False), (False, True),
                                                        (True, False), (True, True)])
@pytest.mark.parametrize("holder_priority", ["idle", "skill", "conversation", "safety", "person"])
@pytest.mark.parametrize("incoming_priority", ["idle", "skill", "conversation", "safety", "person"])
def test_mixed_priority_admission(holder_named, incoming_named, holder_priority, incoming_priority):
    priorities = ["idle", "skill", "conversation", "safety", "person"]
    holder = {"gesture": "nod", "priority": holder_priority} if holder_named else move("first", holder_priority)
    incoming = ({"gesture": "curious", "priority": incoming_priority} if incoming_named
                else move("second", incoming_priority))
    first_name, second_name = ("nod" if holder_named else "first"), ("curious" if incoming_named else "second")
    desk = Desk()
    try:
        desk.mood(holder)
        active = desk.motion
        desk.advance(0.1)
        desk.mood(incoming)
        preempts = priorities.index(incoming_priority) > priorities.index(holder_priority)
        if preempts:
            assert desk.motion[0] == second_name
            assert desk.motion_priority == incoming_priority
            assert desk.events[-2:] == [
                {"name": first_name, "state": "dropped", "why": f"ended: by {incoming_priority}", "reason": f"ended by {incoming_priority}"},
                {"name": second_name, "state": "began"},
            ]
        else:
            assert desk.motion is active and desk.motion_priority == holder_priority
            assert desk.events[-1] == {"name": second_name, "state": "dropped", "why": f"dropped: busy, {holder_priority}", "reason": f"busy, {holder_priority}"}
        for _ in range(40):  # a gesture lasts its clip's time, 3 s or so
            desk.advance(0.1)
        assert desk.events[-1] == {"name": second_name if preempts else first_name, "state": "over"}
    finally:
        desk.close()


@pytest.mark.parametrize("priority", ["urgent", "", 1, False, [], {}])
def test_invalid_named_priority_never_replaces_active_motion(priority):
    desk = Desk()
    try:
        desk.mood(move("first", "skill"))
        active = desk.motion
        events = desk.events.copy()
        with pytest.raises(ValueError, match="priority"):
            desk.mood({"gesture": "nod", "priority": priority})
        assert desk.motion is active and desk.events == events
    finally:
        desk.close()


@pytest.mark.parametrize("named_holder", [False, True])
def test_named_priorities_over_wire(parity_sim, named_holder):
    with lamp.connect(parity_sim[0]) as first, lamp.connect(parity_sim[0]) as second, first.listen("body/gesture", timeout=3) as events:
        first.think_fast("subscription fence")
        holder = {"gesture": "nod", "priority": "idle"} if named_holder else move("first", "skill")
        incoming = move("second", "skill") if named_holder else {"gesture": "nod", "priority": "idle"}
        first_name, second_name = ("nod", "second") if named_holder else ("first", "nod")
        first.call("body/mood", holder)
        assert next(events) == {"name": first_name, "state": "began"}
        start = time.monotonic()
        second.call("body/mood", incoming)
        event = next(events)
        elapsed = time.monotonic() - start
        if named_holder:
            assert event == {"name": first_name, "state": "dropped", "why": "ended: by skill", "reason": "ended by skill"}
            assert next(events) == {"name": second_name, "state": "began"}
        else:
            assert event == {"name": second_name, "state": "dropped", "why": "dropped: busy, skill", "reason": "busy, skill"}
        assert elapsed < 1
        assert next(events) == {"name": second_name if named_holder else first_name, "state": "over"}


@pytest.mark.parametrize("named", [False, True])
@pytest.mark.parametrize("null", [False, True])
def test_missing_or_null_priority_defaults_to_conversation(named, null):
    request = {"gesture": "nod"} if named else move("first")
    request.pop("priority", None)
    if null:
        request["priority"] = None
    desk = Desk()
    try:
        desk.mood(request)
        assert desk.motion_priority == "conversation"
    finally:
        desk.close()
