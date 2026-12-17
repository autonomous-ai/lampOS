"""pai sim's speaker on a relay key, with a fake relay's sound and a fake player: nothing plays."""

from __future__ import annotations

import io
import threading
import wave
from typing import Any

import pytest

from pai import sim_relay, sim_voice, testing

KEY = "test-key-not-real"


class Sound:
    def __init__(self, fails: str = "") -> None:
        self.fails = fails
        self.asked: list[str] = []

    def speech(self, text: str) -> bytes:
        self.asked.append(text)
        if self.fails:
            raise RuntimeError(self.fails)
        return b"\x01\x00" * 240


def test_the_request_is_the_lamps(monkeypatch):
    relay = sim_relay.Relay(KEY, "https://relay.invalid/ai")
    seen: list[Any] = []

    def opened(request, timeout):
        seen.append(request)
        return io.BytesIO(b"\x01\x00")

    monkeypatch.setattr(relay, "_open", opened)
    assert relay.speech("Hello.") == b"\x01\x00"
    assert seen[0].full_url == ("https://relay.invalid/ai/v1/elevenlabs/text-to-speech/21m00Tcm4TlvDq8ikWAM"
                                "/stream?output_format=pcm_24000")
    assert seen[0].get_header("Xi-api-key") == KEY and not seen[0].get_header("Authorization")
    assert b'"model_id": "eleven_v4_turbo"' in seen[0].data


def test_the_relays_sound_is_played_as_a_wav(monkeypatch):
    played: list[tuple[int, int]] = []

    def run(commands, words=None):
        with wave.open(commands[0][-1] if commands[0][0] != "ffplay" else commands[0][-1]) as heard:
            played.append((heard.getframerate(), heard.getnframes()))
        return True

    monkeypatch.setattr(sim_voice, "players", lambda path: [["fake", path]])
    monkeypatch.setattr(sim_voice, "_run", run)
    notes: list[str] = []
    sim_voice.say_aloud(Sound(), "Hello.", notes.append)
    assert played == [(24000, 240)] and notes == []


@pytest.mark.parametrize(("can", "last"), [(True, "using this computer's own"), (False, "only on Mirror")])
def test_a_relay_that_fails_leaves_it_to_this_computer(monkeypatch, can, last):
    words: list[str | None] = []

    def run(commands, said=None):
        words.append(said)
        return can

    monkeypatch.setattr(sim_voice, "_run", run)
    notes: list[str] = []
    sim_voice.say_aloud(Sound(fails="the relay answered 429"), "Hello.", notes.append)
    assert words == ["Hello."] and "429" in notes[0] and last in notes[-1]


def test_what_the_robot_says_is_spoken(monkeypatch):
    monkeypatch.delenv("PAI_SIM_SPEAKER", raising=False)
    spoken: list[str] = []
    done = threading.Event()

    def aloud(relay, text, note):
        spoken.append(text)
        done.set()

    monkeypatch.setattr(sim_voice, "say_aloud", aloud)
    bridge = testing.lamp_bridge(fast=True)
    try:
        sim_voice.speak(bridge, Sound(), io.StringIO())
        assert testing._say(bridge, {"text": "Good evening."}) == {"outcome": "spoken"}
        assert done.wait(5) and spoken == ["Good evening."]
    finally:
        bridge.close()


def test_silent_asks_the_relay_for_nothing(monkeypatch):
    monkeypatch.setenv("PAI_SIM_SPEAKER", "silent")
    relay, out = Sound(), io.StringIO()
    bridge = testing.lamp_bridge(fast=True)
    try:
        sim_voice.speak(bridge, relay, out)
        testing._say(bridge, {"text": "Good evening."})
        assert relay.asked == [] and "speaker silent" in out.getvalue()
    finally:
        bridge.close()


def test_without_a_key_say_uses_the_computer_once(monkeypatch):
    calls = []
    monkeypatch.setattr(sim_voice, "_run", lambda commands, words: calls.append((commands, words)) or True)
    sim_voice.say_aloud(None, "Hello, world", pytest.fail)
    assert calls == [(sim_voice.own_voices(), "Hello, world")]
