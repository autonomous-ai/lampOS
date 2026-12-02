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


@pytest.mark.parametrize("state, answer, reset", [
    ("idle", "A short useful answer.", None), ("idle", "", None), ("failed", "", None),
    ("idle", "Wrong store answer", "get_task"), ("idle", "Wrong store answer", "get_observation"),
])
def test_slow_actual_client_reads_private_observation_once(bridge, load, state, answer, reset):
    store = "kit-example-test-store"
    bridge.add_topic("tasks/step")
    bridge.add_topic("tasks/status", kept={"store_id": store, "run": 1, "tasks": []})
    def think(request):
        bridge.emit("tasks/step", {"store_id": store, "task": 7, "engine": "openclaw", "n": 1,
                                   "at_unix_ms": 1, "kind": "reply", "tool": "", "args": "", "result": ""})
        bridge.emit("tasks/status", {"store_id": store, "run": 1, "tasks": [],
                                    "settled": [{"task": 7, "state": state, "settled": True, "at_unix_ms": 1}]})
        return {"task_id": 7, "store_id": store}
    def tasks(request):
        read_store = "replacement-store" if request["op"] == reset else store
        if request["op"] == "get_task":
            return {"ok": True, "store_id": read_store, "observations": [{"id": 2, "state": "idle"}]}
        assert request == {"op": "get_observation", "id": 7, "observation_id": 2}
        return {"ok": True, "store_id": read_store, "data": {"state": "idle", "answer": answer}}
    bridge.add_service("think/slow", think)
    bridge.add_service("tasks/call", tasks)
    bridge.add_service("voice/say", lambda request: {"outcome": "spoken"})
    if state == "failed" or reset:
        with pytest.raises(lamp.ServiceError):
            load("think_slow_aloud").main(task="One short answer, please.")
    else:
        load("think_slow_aloud").main(task="One short answer, please.")
    spoken = [request for name, request in bridge.calls if name == "voice/say"]
    assert len(spoken) == (1 if answer and state == "idle" and not reset else 0)
    if spoken:
        assert spoken[0]["text"] == answer and spoken[0]["exact"] is True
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
