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
