"""pai sim's side of Mirror's camera, mic and speaker."""

import base64
import io
import time

import pytest

import pai
from pai import sim_browser, sim_senses, sim_voice
from pai.testing import FakeBridge


class Relay:
    def __init__(self, words="what time is it"):
        self.words, self.sounds = words, []

    def transcribe(self, sound):
        self.sounds.append(sound)
        return self.words

    def think_fast(self, request):
        return {"text": "time  for tea"}

    def speech(self, text):
        return b"\x01\x02\x03"


@pytest.fixture
def bridge():
    made = FakeBridge(fast=True)
    yield made
    made.close()


def service(bridge, name):
    return next(s["handler"] for s in bridge.services.values() if s["name"] == name)


def emitted(bridge):
    seen, emit = [], bridge.emit

    def watch(topic, payload, **kwargs):
        seen.append((topic, payload))
        emit(topic, payload, **kwargs)

    bridge.emit = watch
    return seen


def pcm(sound=b"\0\0" * 160):
    return {"pcm": base64.b64encode(sound).decode()}


def test_without_a_relay_only_host_playback_can_be_muted(bridge):
    browser = sim_browser.install(bridge, None)
    assert [s["name"] for s in bridge.services.values() if s["name"].startswith("sim/")] == ["sim/host_speaker"]
    service(bridge, "sim/host_speaker")({"on": False})
    assert browser.has_speaker()
    service(bridge, "sim/host_speaker")({"on": True})
    assert not browser.has_speaker()


def test_a_recording_is_heard_and_answered(bridge):
    relay = Relay()
    sim_browser.install(bridge, relay)
    seen = emitted(bridge)
    assert service(bridge, "sim/listen")(pcm()) == {"heard": "what time is it"}
    bridge.wait_for(lambda: len(seen) == 2)
    assert seen == [("voice/heard", {"text": "what time is it", "finished": True}),
                    ("voice/said", {"text": "time for tea", "finished": True})]


def test_silence_says_nothing(bridge):
    sim_browser.install(bridge, Relay(words=""))
    seen = emitted(bridge)
    assert service(bridge, "sim/listen")(pcm()) == {"heard": ""}
    assert seen == []


@pytest.mark.parametrize("request_", [None, {}, {"pcm": 3}, {"pcm": "%%%"}, pcm(b""), pcm(b"\0"),
                                      pcm(b"\0" * (61 * 16000 * 2))])
def test_what_is_not_a_recording_never_reaches_the_relay(bridge, request_):
    relay = Relay()
    sim_browser.install(bridge, relay)
    with pytest.raises(ValueError):
        service(bridge, "sim/listen")(request_)
    assert relay.sounds == []


def test_one_recording_at_a_time(bridge):
    relay = Relay()
    browser = sim_browser.install(bridge, relay)
    with browser._hearing:
        with pytest.raises(ValueError, match="still hearing"):
            service(bridge, "sim/listen")(pcm())


def test_speech_is_whole_samples(bridge):
    sim_browser.install(bridge, Relay())
    assert service(bridge, "sim/speech")({"text": "hi"}) == {"pcm": base64.b64encode(b"\x01\x02").decode(), "rate": 24000}
    with pytest.raises(ValueError):
        service(bridge, "sim/speech")({"text": " "})


def test_the_speaker_is_lent_and_comes_back():
    now = [10.0]
    browser = sim_browser.Browser(clock=lambda: now[0])
    browser._speaker({"on": True})
    assert browser.has_speaker()
    now[0] += 7
    assert not browser.has_speaker()
    browser._speaker({"on": True})
    browser._speaker({"on": False})
    assert not browser.has_speaker()


def test_the_terminal_stays_quiet_while_the_browser_speaks(bridge, monkeypatch):
    for name in ("PAI_SIM_SPEAKER", "LAMP_SIM_SPEAKER", "CI", "LAMP_SIM_BACKGROUND"):
        monkeypatch.delenv(name, raising=False)
    monkeypatch.setattr(sim_voice, "at_a_terminal", lambda: True)
    spoken = []
    monkeypatch.delenv("PAI_SIM_SPEAKER", raising=False)
    monkeypatch.setattr(sim_voice, "say_aloud", lambda relay, text, note: spoken.append(text))
    browser = [True]
    sim_voice.speak(bridge, Relay(), io.StringIO(), lambda: browser[0])
    bridge.emit("voice/said", {"text": "in the browser"})
    browser[0] = False
    bridge.emit("voice/said", {"text": "in the terminal"})
    bridge.wait_for(lambda: spoken)
    assert spoken == ["in the terminal"]


def test_a_webcam_frame_reaches_programs_and_holds_the_test_picture(bridge, monkeypatch):
    monkeypatch.setattr(sim_senses, "EVERY", 0.02)
    bridge.add_topic("camera/jpeg", "foxglove.CompressedImage")
    from types import SimpleNamespace

    sim_senses.camera(bridge)
    owner = SimpleNamespace(ws=SimpleNamespace(request=SimpleNamespace(headers={"Origin": "http://localhost"})))
    with bridge.lock:
        bridge.camera.receive(owner, "sim/camera", {"on": True, "id": "preview"})
        seen = emitted(bridge)
        bridge.camera.receive(owner, "camera/jpeg", {"data": "abc"})
    time.sleep(0.3)
    assert seen == [("camera/jpeg", {"data": "abc"})]
    bridge.camera.release(owner)
    bridge.wait_for(lambda: any(msg.get("data") == sim_senses.CARD for _, msg in seen))


def test_a_page_publishes_a_frame_and_a_program_reads_it(bridge):
    bridge.add_topic("camera/jpeg", "foxglove.CompressedImage")
    sim_browser.install(bridge, None)
    with pai.connect(f"127.0.0.1:{bridge.port}") as page, pai.connect(f"127.0.0.1:{bridge.port}") as program:
        with program.listen("camera/jpeg", timeout=5) as frames:
            bridge.wait_for(lambda: "camera/jpeg" in bridge.subscribed())
            page.publish("camera/jpeg", {"frame_id": "webcam", "data": "abc", "format": "jpeg"})
            assert next(iter(frames))["frame_id"] == "webcam"


def test_speaker_mute_survives_returning_the_lease_to_the_host():
    now = [10.0]
    browser = sim_browser.Browser(clock=lambda: now[0])
    browser._speaker({"on": True})
    browser._host_speaker({"on": False})
    browser._speaker({"on": False})
    assert browser.has_speaker()
    now[0] += 7
    assert not browser.has_speaker()
