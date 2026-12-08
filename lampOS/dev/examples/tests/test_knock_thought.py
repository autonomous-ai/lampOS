"""Run the knock example with the real client and a local fake lamp."""
import os
from pathlib import Path
import signal
import subprocess
import sys
import threading
import time

import lamp
from lamp.testing import FakeBody, FakeRing, lamp_bridge
import pytest

# GitHub's hosted macOS runner holds a thread up for as long as 2 s (python/tests/conftest.py).
STALL = 2.0 if sys.platform == "darwin" else 0.0


KNOCK = {"short": True, "peak_db": -20, "floor_db": -60}
SOURCE = Path(__file__).resolve().parents[1] / "knock_thought.py"


@pytest.fixture
def running():
    bridge = lamp_bridge(fast=True)
    FakeBody(bridge)
    FakeRing(bridge)
    bridge.add_topic("ears/sudden", kind="event")
    processes = []

    def start():
        process = subprocess.Popen(
            [sys.executable, str(SOURCE)],
            env=dict(os.environ, LAMP=f"127.0.0.1:{bridge.port}"),
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
        )
        processes.append(process)
        lines = []
        reader = threading.Thread(target=lambda: lines.extend(process.stdout), daemon=True)
        reader.start()
        bridge.wait_for(lambda: any("Knock once" in line for line in lines), timeout=5)
        bridge.wait_for(lambda: "ears/sudden" in bridge.subscribed())
        return process, lines, reader

    yield bridge, start
    for process in processes:
        if process.poll() is None:
            process.terminate()  # Only the exact child this test started.
            try:
                process.wait(5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(5)
    bridge.close()


def test_light_precedes_slow_model_burst_is_ignored_and_next_knock_works(running):
    bridge, start = running
    release, entered = threading.Event(), threading.Event()
    purple_at = []

    def observe(topic, message):
        if topic == "light/request" and message["light"]["colour"] == "purple":
            # A live claim, not its release, on the fake lamp's own clock.
            now = bridge.kept["expression/state"]["stamp"]["at_us"]
            if message["claim"]["until_us"] > now + 1_000_000:
                purple_at.append(time.monotonic())

    bridge.on_publish.append(observe)

    def model(request):
        assert purple_at, "model work started before the light request"
        entered.set()
        assert release.wait(4), "test did not release the slow model"
        return {"text": "One small step is enough."}

    bridge.remove_service("think/fast")
    bridge.add_service("think/fast", model)
    process, lines, reader = start()
    try:
        first = time.monotonic()
        bridge.emit("ears/sudden", KNOCK)
        assert entered.wait(2 + STALL), (lines, bridge.published, bridge.calls)
        assert not any(service == "voice/say" for service, _ in bridge.calls)
        for _ in range(100):
            bridge.emit("ears/sudden", KNOCK)
        threading.Event().wait(1)  # Keep the model slow while the callback handles the burst.
        release.set()
        bridge.wait_for(lambda: any("ring showed it:" in line for line in lines), timeout=5)
        # Wait through the real 20-second rest; buffered knocks must not start work later.
        threading.Event().wait(20.3)
        assert len([s for s, _ in bridge.calls if s == "think/fast"]) == 1
        bridge.emit("ears/sudden", {**KNOCK, "short": False})
        bridge.emit("ears/sudden", {**KNOCK, "peak_db": -55})
        bridge.emit("ears/sudden", {**KNOCK, "ago_ms": 30_000})
        threading.Event().wait(0.1)  # Let the pending stale knock drain before the new knock.
        second = time.monotonic()
        bridge.emit("ears/sudden", KNOCK)
        bridge.wait_for(lambda: sum("ring showed it:" in line for line in lines) == 2, timeout=5)
        assert len([s for s, _ in bridge.calls if s == "voice/say"]) == 2
        bridge.wait_for(lambda: bridge.kept["light/drawn"] == bridge.kept["light/state"])
        assert len(purple_at) == 2
        print(f"knock to purple request, host: first={(purple_at[0]-first)*1000:.2f} ms, "
              f"repeat={(purple_at[1]-second)*1000:.2f} ms")
        process.send_signal(signal.SIGINT)
        assert process.wait(5) == 130
        reader.join(2)
        assert not any("Traceback" in line for line in lines)
    finally:
        release.set()


def test_idle_disconnect_ends_the_example(running):
    bridge, start = running
    process, lines, reader = start()
    bridge.drop_clients()
    assert process.wait(3) == 3
    reader.join(2)
    assert any("Connection lost" in line for line in lines)
    assert not any("Traceback" in line for line in lines)


def test_callback_keeps_one_knock_without_blocking(load):
    example = load("knock_thought")
    for _ in range(10_000):
        example.sudden(KNOCK)
    assert example.knocks.qsize() == 1


@pytest.mark.parametrize("answer", ["", " \n ", lamp.Timeout("slow"), lamp.ServiceError("off")])
def test_empty_or_failed_model_uses_one_fallback(load, monkeypatch, answer):
    example = load("knock_thought")

    def model(*args, **kwargs):
        assert kwargs["timeout"] == 5
        if isinstance(answer, Exception):
            raise answer
        return answer

    monkeypatch.setattr(lamp, "think_fast", model)
    assert example.thought() == "Knock heard. Carry on, you are doing fine."
