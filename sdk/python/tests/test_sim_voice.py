"""pai sim's speaker on a relay key, with a fake relay's sound and a fake player: nothing plays."""

from __future__ import annotations

import io
import json
import os
import subprocess
import sys
import threading
import time
import wave
from pathlib import Path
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
        if commands != sim_voice.own_voices():
            return False  # and it cannot write its voice to a file either
        words.append(said)
        return can

    monkeypatch.setattr(sim_voice, "_run", run)
    notes: list[str] = []
    sim_voice.say_aloud(Sound(fails="the relay answered 429"), "Hello.", notes.append)
    assert words == ["Hello."] and "429" in notes[0] and last in notes[-1]


@pytest.fixture(autouse=True)
def someone_is_here(monkeypatch):
    for name in ("PAI_SIM_SPEAKER", "LAMP_SIM_SPEAKER", "CI", "PAI_SIM_BACKGROUND", "LAMP_SIM_BACKGROUND"):
        monkeypatch.delenv(name, raising=False)
    monkeypatch.setattr(sim_voice, "at_a_terminal", lambda: True)


@pytest.mark.parametrize("relay", [None, Sound()], ids=["no key", "a key"])
@pytest.mark.parametrize("unattended", ["ci", "no terminal"])
def test_nobody_there_is_silent(monkeypatch, relay, unattended):
    if unattended == "ci":
        monkeypatch.setenv("CI", "true")
    else:
        monkeypatch.setattr(sim_voice, "at_a_terminal", lambda: False)
    bridge = testing.lamp_bridge(fast=True)
    before = bridge.emit
    try:
        sim_voice.speak(bridge, relay, io.StringIO())
        assert bridge.emit == before
    finally:
        bridge.close()


def test_without_a_key_this_computer_speaks(monkeypatch):
    monkeypatch.setattr(sim_voice, "render", lambda relay, text, note: None)
    spoken: list[str | None] = []
    done = threading.Event()

    def run(commands, words=None):
        if commands != sim_voice.own_voices():
            return False
        spoken.append(words)
        done.set()
        return True

    monkeypatch.setattr(sim_voice, "_run", run)
    bridge = testing.lamp_bridge(fast=True)
    try:
        sim_voice.speak(bridge, None, io.StringIO())
        assert testing._say(bridge, {"text": "Good evening."}) == {"outcome": "spoken"}
        assert done.wait(5) and spoken == ["Good evening."]
    finally:
        bridge.close()


def test_a_background_sim_speaks_only_if_its_starter_was_at_a_terminal(monkeypatch):
    assert sim_voice.child_environ({}, terminal=False)["PAI_SIM_SPEAKER"] == "silent"
    assert sim_voice.child_environ({"CI": "1"}, terminal=True)["PAI_SIM_SPEAKER"] == "silent"
    assert "PAI_SIM_SPEAKER" not in sim_voice.child_environ({}, terminal=True)


def test_what_the_robot_says_is_spoken(monkeypatch):
    spoken: list[str] = []
    done = threading.Event()

    def aloud(relay, text, note, *rest):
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


@pytest.mark.skipif(os.name == "nt", reason="a pseudo-terminal and a player on PATH, as on Linux and a Mac")
@pytest.mark.parametrize(("launched", "environ", "heard"), [
    ("stdin", {}, True),
    ("stdout", {}, True),
    ("no terminal", {}, False),
    ("stdin", {"CI": "true"}, False),
    ("stdin", {"PAI_SIM_SPEAKER": "silent"}, False),
], ids=["a person, eval of --background", "a person, stdout only", "no terminal at all", "CI", "PAI_SIM_SPEAKER=silent"])
def test_pai_sim_background_then_pai_say(tmp_path, launched, environ, heard):
    """The hackathon's first two commands, for real, with fake players on PATH: whether it speaks
    is decided by the terminal of the command that started it."""
    said = tmp_path / "said"
    programs = tmp_path / "bin"
    programs.mkdir()
    # The voices write their words as a WAV file when asked to; the players note what they are given.
    voice = f"""#!{sys.executable}
import sys, wave
words = sys.stdin.buffer.read()
args = sys.argv
path = next(args[i + 1] for i, a in enumerate(args) if a in ("-o", "-w"))
with wave.open(path, "wb") as out:
    out.setnchannels(1); out.setsampwidth(2); out.setframerate(24000)
    out.writeframes(words + b" " * (len(words) % 2))
"""
    player = f"""#!{sys.executable}
import sys, wave
with wave.open(sys.argv[-1]) as sound, open({str(said)!r}, "ab") as out:
    out.write(sound.readframes(sound.getnframes()))
"""
    for names, text in ((("say", "espeak-ng", "espeak"), voice), (("afplay", "paplay", "aplay", "ffplay"), player)):
        for name in names:
            program = programs / name
            program.write_text(text)
            program.chmod(0o755)
    env = {key: value for key, value in os.environ.items()
           if key not in (*sim_relay.SECRET_NAMES, "PAI_SIM_SPEAKER", "LAMP_SIM_SPEAKER", "CI", "PAI_SIM_BACKGROUND", "LAMP_SIM_BACKGROUND", "ROBOT")}
    env.update(environ, PATH=f"{programs}{os.pathsep}{env['PATH']}", HOME=str(tmp_path), XDG_STATE_HOME=str(tmp_path / "state"),
               PYTHONPATH=str(Path(sim_voice.__file__).resolve().parents[1]))

    def pai(*args, **streams):
        streams = {"stdin": subprocess.DEVNULL, "stdout": subprocess.PIPE, **streams}
        return subprocess.run([sys.executable, "-m", "pai", *args], cwd=tmp_path, env=env, stderr=subprocess.PIPE,
                              timeout=60, check=True, **streams)

    person, terminal = os.openpty()
    try:
        if launched == "stdout":
            pai("sim", "--background", stdout=terminal)
        else:
            pai("sim", "--background", **({"stdin": terminal} if launched == "stdin" else {}))
        running = json.loads(pai("--json", "sim", "status").stdout)["running"]
        env["ROBOT"] = running[0]["robot"]
        pai("call", "voice/say", '{"text": "Hello there."}')
        until = time.monotonic() + (15 if heard else 2)
        while time.monotonic() < until and not (said.exists() and said.read_text()):
            time.sleep(0.1)
        assert (said.read_text() if said.exists() else "") == ("Hello there." if heard else "")
    finally:
        env.pop("ROBOT", None)
        pai("sim", "stop")
        os.close(person)
        os.close(terminal)

def test_without_a_key_say_uses_the_computer_once(monkeypatch):
    calls = []
    monkeypatch.setattr(sim_voice, "render", lambda relay, text, note: None)  # it cannot write its voice to a file
    monkeypatch.setattr(sim_voice, "_run", lambda commands, words: calls.append((commands, words)) or True)
    sim_voice.say_aloud(None, "Hello, world", pytest.fail)
    assert calls == [(sim_voice.own_voices(), "Hello, world")]


@pytest.mark.parametrize(
    ("given", "background"),
    [
        ({}, False),
        ({"PAI_SIM_BACKGROUND": "1"}, True),
        ({"PAI_SIM_BACKGROUND": ""}, False),
    ],
)
def test_the_background_setting_is_the_simulators_own(given, background):
    assert sim_voice.in_background(given) is background


def test_a_simulator_session_reads_the_background_setting_from_the_one_reader(monkeypatch, tmp_path):
    from pai import sim_background

    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path))
    for name in ("PAI_SIM_BACKGROUND", "LAMP_SIM_BACKGROUND"):
        monkeypatch.delenv(name, raising=False)
    seen = []
    monkeypatch.setattr(sim_voice, "in_background", lambda environ: seen.append(environ) or False)
    with sim_background.session("127.0.0.1:1"):
        pass
    assert seen == [os.environ]
