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


@pytest.mark.parametrize(("renders", "services"), [(False, ["sim/host_speaker", "sim/lamp"]), (True, ["sim/host_speaker", "sim/lamp", "sim/speaker", "sim/speech"])])
def test_without_a_relay_there_is_no_mic_and_a_speaker_only_if_this_computer_can_make_sound(bridge, monkeypatch, renders, services):
    monkeypatch.setattr(sim_browser, "can_render", lambda: renders)
    browser = sim_browser.install(bridge, None)
    assert sorted(s["name"] for s in bridge.services.values() if s["name"].startswith("sim/")) == services
    service(bridge, "sim/host_speaker")({"on": False})
    assert browser.muted() and not browser.has_speaker()
    service(bridge, "sim/host_speaker")({"on": True})
    assert not browser.muted()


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


def test_a_line_nobody_was_offered_is_not_a_pages(bridge):
    browser = sim_browser.install(bridge, Relay())
    assert browser.expect("hi") is None
    assert service(bridge, "sim/speech")({"text": "hi"}) == {"line": None}
    assert service(bridge, "sim/speaker")({"play": 1}) == {"play": False}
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


@pytest.fixture
def one_say(bridge, monkeypatch):
    """One ``voice/said`` through the real speaker and Mirror's side; what each output played."""
    for name in ("PAI_SIM_SPEAKER", "LAMP_SIM_SPEAKER", "CI", "PAI_SIM_BACKGROUND", "LAMP_SIM_BACKGROUND"):
        monkeypatch.delenv(name, raising=False)
    monkeypatch.setattr(sim_voice, "at_a_terminal", lambda: True)
    monkeypatch.setattr(sim_browser, "TAKE_SECONDS", 1.0)
    made, here = [], []

    class Voice(Relay):
        def speech(self, text):
            made.append(text)
            return b"\x01\x02\x03\x04"

    monkeypatch.setattr(sim_voice, "play", lambda sound, rate: here.append((sound, rate)) or True)
    relay = Voice()
    browser = sim_browser.install(bridge, relay)
    sim_voice.speak(bridge, relay, io.StringIO(), browser)

    def said():
        bridge.emit("voice/said", {"text": "Hello.", "finished": True})

    return browser, said, made, here


def page_plays(bridge, pages=1):
    """What Mirror's page does with a line, for each of ``pages`` pages."""
    played = []
    replies = [service(bridge, "sim/speech")({"text": "Hello."}) for _ in range(pages)]
    for reply in replies:
        if reply["line"] is not None and service(bridge, "sim/speaker")({"play": reply["line"]})["play"]:
            played.append((base64.b64decode(reply["pcm"]), reply["rate"]))
    return played


@pytest.mark.parametrize("pages", [1, 2])
def test_with_a_page_one_say_is_played_once_by_the_page(bridge, one_say, pages):
    browser, said, made, here = one_say
    service(bridge, "sim/speaker")({"on": True})
    said()
    played = page_plays(bridge, pages)
    bridge.wait_for(lambda: not browser._offered)
    time.sleep(0.2)
    assert played == [(b"\x01\x02\x03\x04", 24000)] and here == [] and made == ["Hello."]


def test_with_no_page_the_same_bytes_are_played_here(bridge, one_say):
    browser, said, made, here = one_say
    said()
    bridge.wait_for(lambda: here)
    assert here == [(b"\x01\x02\x03\x04", 24000)] and made == ["Hello."]


def test_a_page_that_never_takes_the_line_leaves_it_to_the_simulator(bridge, one_say):
    browser, said, made, here = one_say
    service(bridge, "sim/speaker")({"on": True})
    said()
    reply = service(bridge, "sim/speech")({"text": "Hello."})
    bridge.wait_for(lambda: here)
    assert service(bridge, "sim/speaker")({"play": reply["line"]}) == {"play": False}  # too late: not twice
    assert here == [(base64.b64decode(reply["pcm"]), reply["rate"])] and made == ["Hello."]


def test_speaker_turned_off_is_played_here(bridge, one_say):
    browser, said, made, here = one_say
    service(bridge, "sim/speaker")({"on": True})
    service(bridge, "sim/speaker")({"on": False})
    said()
    bridge.wait_for(lambda: here)
    assert page_plays(bridge) == [] and len(here) == 1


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


def test_speaker_mute_survives_returning_the_lease_and_any_wait():
    now = [10.0]
    browser = sim_browser.Browser(clock=lambda: now[0])
    browser._speaker({"on": True})
    browser._host_speaker({"on": False})
    browser._speaker({"on": False})
    now[0] += 3600  # a hidden tab, whose timers have stopped
    assert browser.muted() and not browser.has_speaker()


def a_pending_line(bridge, one_say):
    browser, said, made, here = one_say
    service(bridge, "sim/speaker")({"on": True})
    said()
    reply = service(bridge, "sim/speech")({"text": "Hello."})
    assert isinstance(reply["line"], int)
    service(bridge, "sim/host_speaker")({"on": False})
    service(bridge, "sim/speaker")({"on": False})
    assert browser.muted()
    return reply["line"]


def test_muted_while_a_line_waits_for_a_page_the_computer_never_plays_it(bridge, one_say):
    browser, said, made, here = one_say
    a_pending_line(bridge, one_say)
    time.sleep(sim_browser.TAKE_SECONDS + 0.6)
    assert here == [] and not browser._offered


def test_muted_while_a_line_waits_no_page_can_claim_it(bridge, one_say):
    line = a_pending_line(bridge, one_say)
    assert service(bridge, "sim/speaker")({"play": line}) == {"play": False}


def test_a_line_queued_before_a_mute_stays_cancelled_after_unmuting():
    browser = sim_browser.Browser()
    cancelled = browser.ticket()
    browser._host_speaker({"on": False})
    browser._host_speaker({"on": True})
    assert cancelled() and not browser.ticket()()
    made, here = [], []
    old = sim_voice.render
    sim_voice.render = lambda *args: made.append(args) or None
    try:
        sim_voice.say_aloud(None, "Hello.", here.append, cancelled=cancelled)
    finally:
        sim_voice.render = old
    assert made == [] and here == []


def test_closing_the_muted_page_gives_the_voice_back_to_the_computer(bridge, one_say):
    browser, said, made, here = one_say
    with pai.connect(f"127.0.0.1:{bridge.port}") as page:
        page.call("sim/host_speaker", {"on": False})
        said()
        time.sleep(0.4)
        assert browser.muted() and made == [] and here == []
    bridge.wait_for(lambda: not browser.muted())
    said()
    bridge.wait_for(lambda: here)
    assert len(here) == 1 and made == ["Hello."]


def test_muted_in_mirror_a_line_is_played_nowhere(bridge, one_say):
    browser, said, made, here = one_say
    service(bridge, "sim/host_speaker")({"on": False})
    service(bridge, "sim/speaker")({"on": True})
    said()
    assert page_plays(bridge) == []
    time.sleep(0.4)
    assert made == [] and here == [] and not browser._offered
    service(bridge, "sim/host_speaker")({"on": True})
    service(bridge, "sim/speaker")({"on": False})
    said()
    bridge.wait_for(lambda: here)
    assert len(here) == 1 and made == ["Hello."]


@pytest.mark.parametrize("why", ["PAI_SIM_SPEAKER=silent", "CI", "no terminal"])
def test_silent_is_silent_with_a_page_holding_the_speaker(bridge, monkeypatch, why):
    for name in ("PAI_SIM_SPEAKER", "LAMP_SIM_SPEAKER", "CI", "PAI_SIM_BACKGROUND", "LAMP_SIM_BACKGROUND"):
        monkeypatch.delenv(name, raising=False)
    monkeypatch.setattr(sim_voice, "at_a_terminal", lambda: why != "no terminal")
    if why == "CI":
        monkeypatch.setenv("CI", "true")
    elif why != "no terminal":
        monkeypatch.setenv("PAI_SIM_SPEAKER", "silent")
    made, here = [], []

    class Counting(Relay):
        def speech(self, text):
            made.append(text)
            return b"\x01\x02"

    monkeypatch.setattr(sim_voice, "play", lambda sound, rate: here.append(sound) or True)
    relay = Counting()
    browser = sim_browser.install(bridge, relay)
    sim_voice.speak(bridge, relay, io.StringIO(), browser)
    service(bridge, "sim/speaker")({"on": True})
    bridge.emit("voice/said", {"text": "Hello.", "finished": True})
    assert service(bridge, "sim/speech")({"text": "Hello."}) == {"line": None}
    assert service(bridge, "sim/speaker")({"play": 1}) == {"play": False}
    time.sleep(0.2)
    assert made == [] and here == [] and not browser._offered

