"""Run continuous starters through the published client and loopback Foxglove server."""
import threading
import time

import lamp
import pytest

PRESENT = {"someone": True, "nobody_s": 0, "by": "face"}
AWAY = {"someone": False, "nobody_s": 30}
FACE = {"faces": [{"id": "f1", "xmin": .6, "xmax": .9, "ymin": .2, "ymax": .6, "confidence": .9}]}


def start(function, *args, **kwargs):
    errors = []
    def run():
        try:
            function(*args, **kwargs)
        except Exception as error:
            errors.append(error)
    thread = threading.Thread(target=run)
    thread.start()
    return thread, errors


def finish(bridge, thread, errors):
    bridge.drop_clients()
    thread.join(7)
    assert not thread.is_alive()
    assert all(isinstance(error, lamp.NotConnected) for error in errors), errors
    assert not bridge.violations


def test_nudge_actual_payloads(bridge, load):
    bridge.add_service("body/mood", lambda request: {"sent": True})
    bridge.add_service("voice/say", lambda request: {"outcome": "spoken"})
    thread, errors = start(load("sitting_nudge").main, minutes=.001)
    try:
        bridge.wait_for(lambda: "room/presence" in bridge.subscribed())
        for _ in range(6):
            bridge.emit("room/presence", PRESENT)
            time.sleep(.04)
        thread.join(3)
        assert [name for name, _ in bridge.calls] == ["body/mood", "voice/say"]
        assert bridge.calls[0][1]["gesture"] == "nod"
        assert bridge.calls[1][1]["exact"] is True
        assert not errors
    finally:
        finish(bridge, thread, errors)


def test_face_dispatch_latency_first_and_repeated(bridge, load, capsys):
    bridge.add_topic("humans/faces/tracked", kept=FACE)
    received = []
    bridge.add_service("body/gaze", lambda request: received.append((time.monotonic(), request)) or {"sent": True})
    thread, errors = start(load("turn_to_face").main)
    latencies = []
    try:
        bridge.wait_for(lambda: "humans/faces/tracked" in bridge.subscribed())
        assert not received  # Kept face did not request motion.
        for _ in range(2):
            bridge.emit("humans/faces/tracked", FACE)
            time.sleep(.04)
        for _ in range(3):
            before = len(received)
            sent = time.monotonic()
            bridge.emit("humans/faces/tracked", FACE)
            bridge.wait_for(lambda: len(received) > before)
            latencies.append((received[-1][0] - sent) * 1000)
            time.sleep(.52)
        assert max(latencies) < 100, latencies
        assert received[0][1]["face"]["turned"] == 0
        print("loopback face qualifying publish -> request handler ms:", latencies)
    finally:
        finish(bridge, thread, errors)


def test_arrival_uses_actual_worker_and_keeps_reading_during_model(bridge, load):
    entered, release = threading.Event(), threading.Event()
    def think(request):
        entered.set()
        assert release.wait(5)
        return {"text": "Welcome back."}
    bridge.add_service("think/fast", think)
    bridge.add_service("voice/say", lambda request: {"outcome": "spoken"})
    thread, errors = start(load("arrival_greeting").main)
    try:
        bridge.wait_for(lambda: "room/presence" in bridge.subscribed())
        bridge.emit("room/presence", AWAY)
        time.sleep(.05)
        for _ in range(13):
            bridge.emit("room/presence", PRESENT)
            time.sleep(.26)
        assert entered.wait(1)
        bridge.emit("room/presence", AWAY)
        time.sleep(.1)
        release.set()
        thread.join(3)
        assert not thread.is_alive()
        assert [name for name, _ in bridge.calls] == ["think/fast"]
        assert not errors
    finally:
        release.set()
        finish(bridge, thread, errors)


def test_clap_first_event_and_cooldown(bridge, load):
    bridge.add_topic("ears/sudden")
    bridge.add_topic("light/state", kept={"on": False, "colour": "warm", "level": 2})
    thread, errors = start(load("clap_light").main)
    try:
        bridge.wait_for(lambda: "ears/sudden" in bridge.subscribed())
        sound = {"short": True, "loud_ms": 60, "ago_ms": 300, "peak_db": -15, "floor_db": -65}
        sent = time.monotonic()
        bridge.emit("ears/sudden", sound)
        bridge.wait_for(lambda: len(bridge.published) == 1)
        assert (time.monotonic() - sent) * 1000 < 100
        bridge.emit("ears/sudden", sound)
        time.sleep(.1)
        assert bridge.published == [("light/command", {"on": True, "colour": "warm", "level": 2})]
    finally:
        finish(bridge, thread, errors)


@pytest.mark.parametrize("state, answer, wrong", [
    ("finished", "A short useful answer.", None), ("finished", "", None),
    ("finished", None, None), ("failed", "", None), ("stopped", "", None),
    ("needs_input", "", None), ("unknown", "", None),
    ("finished", "Right answer.", "store"), ("finished", "Right answer.", "task_id"),
])
def test_slow_actual_client_follows_matching_events_only(bridge, load, capsys, state, answer, wrong):
    store = "a" * 32
    bridge.add_topic("think/slow/events", kind="event")
    def think(request):
        assert "think/slow/events" in bridge.subscribed()
        assert request == {"task": "One short answer, please."}
        event = {"task_id": "7", "store": store, "completion": "unverified"}
        if wrong:
            other = dict(event, **{wrong: "b" * 32 if wrong == "store" else "8"})
            bridge.emit("think/slow/events", dict(other, state="working", step={"n": 999}))
            bridge.emit("think/slow/events", dict(other, state="finished", answer="Wrong answer."))
        bridge.emit("think/slow/events", dict(event, state="working",
                    step={"n": 1, "kind": "reply", "tool": "", "args": "PRIVATE_ARGS", "result": "PRIVATE_RESULT"}))
        final = dict(event, state=state, answer=answer, untrusted=True)
        if state == "unknown":
            final["error"] = "tracking timed out; task may still run"
        bridge.emit("think/slow/events", final)
        # Events deliberately arrive before the service reply, testing subscribe-before-call.
        return {"task_id": "7", "store": store}
    bridge.add_service("think/slow", think)
    bridge.add_service("voice/say", lambda request: {"outcome": "spoken"})
    if state != "finished":
        with pytest.raises(lamp.ServiceError):
            load("think_slow_aloud").main(task="One short answer, please.")
    else:
        load("think_slow_aloud").main(task="One short answer, please.")
    spoken = [request for name, request in bridge.calls if name == "voice/say"]
    assert len(spoken) == (1 if answer and state == "finished" else 0)
    if spoken:
        assert spoken[0]["text"] == answer and spoken[0]["exact"] is True
    assert all(name in ("think/slow", "voice/say") for name, _ in bridge.calls)
    topics = {channel["id"]: channel["topic"] for channel in bridge.channels.values()}
    subscribed = {topics[sub["channelId"]] for op in bridge.ops if op["op"] == "subscribe" for sub in op["subscriptions"]}
    assert subscribed == {"think/slow/events"}
    output = capsys.readouterr().out
    assert "n='1'" in output
    assert all(word not in output for word in ("PRIVATE_ARGS", "PRIVATE_RESULT", "999", "Wrong answer"))
    assert not bridge.violations


@pytest.mark.parametrize("wrong", ["store", "task_id"])
def test_slow_unmatched_completion_times_out_without_speech(bridge, load, monkeypatch, capsys, wrong):
    bridge.add_topic("think/slow/events", kind="event")
    def think(request):
        event = {"task_id": "7", "store": "a" * 32, "state": "finished", "answer": "Wrong answer."}
        event[wrong] = "b" * 32 if wrong == "store" else "8"
        bridge.emit("think/slow/events", event)
        return {"task_id": "7", "store": "a" * 32}
    bridge.add_service("think/slow", think)
    real_think = lamp.think_slow
    # Shorten only the test's 600-second waiting deadline; use the installed client throughout.
    monkeypatch.setattr(lamp, "think_slow", lambda task, on_step, timeout: real_think(task, on_step, timeout=.1))
    load("think_slow_aloud").main()
    assert [name for name, _ in bridge.calls] == ["think/slow"]
    assert "remote task or submitted speech may continue" in capsys.readouterr().out
    assert not bridge.violations


@pytest.mark.parametrize("during", ["stays", "departs", "unknown", "lost_continuity"])
def test_nudge_revalidates_after_delayed_body_reply(bridge, load, monkeypatch, during):
    entered, release, finished = threading.Event(), threading.Event(), threading.Event()
    listeners = []
    real_listen = lamp.listen
    def listen(*args, **kwargs):
        listener = real_listen(*args, **kwargs)
        listeners.append(listener)
        return listener
    monkeypatch.setattr(lamp, "listen", listen)
    def mood(request):
        entered.set()
        assert release.wait(3)
        return {"sent": True}
    bridge.add_service("body/mood", mood)
    bridge.add_service("voice/say", lambda request: {"outcome": "spoken"})
    thread, errors = start(load("sitting_nudge").main, minutes=.001)
    try:
        bridge.wait_for(lambda: "room/presence" in bridge.subscribed())
        for _ in range(12):
            bridge.emit("room/presence", PRESENT)
            if entered.wait(.04):
                break
        assert entered.is_set()
        before = listeners[0].dropped
        if during == "lost_continuity":
            bridge.emit("room/presence", AWAY)
            bridge.emit("room/presence", PRESENT)
            bridge.wait_for(lambda: listeners[0].dropped > before)
        else:
            current = PRESENT if during == "stays" else AWAY if during == "departs" else {}
            bridge.emit("room/presence", current)
            bridge.wait_for(lambda: lamp.latest("room/presence") == current)
        release.set()
        thread.join(3)
        assert not thread.is_alive()
        spoken = [request for name, request in bridge.calls if name == "voice/say"]
        assert len(spoken) == (1 if during == "stays" else 0)
        assert not errors
    finally:
        release.set()
        finish(bridge, thread, errors)
