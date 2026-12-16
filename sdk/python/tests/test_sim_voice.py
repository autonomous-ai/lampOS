"""pai sim's voice: the words on voice/said, and aloud only with someone there. Nothing here makes
a sound: the speaker is a stand-in, and the engines are stand-in programs."""

from __future__ import annotations

import os
import sys

import pytest

import pai
from pai import sim_voice
from pai.testing import lamp_bridge


def said(speaks, words="Hello, world"):
    bridge = lamp_bridge(fast=True)
    try:
        sim_voice.attach(bridge, speaks)
        with pai.connect(f"127.0.0.1:{bridge.port}") as robot, robot.listen("voice/said", timeout=5) as lines:
            answer = robot.call("voice/say", {"text": words})
            heard = [next(lines), next(lines)]
        return answer, heard
    finally:
        bridge.close()


def test_the_words_are_spoken_and_said_on_voice_said():
    aloud: list[str] = []
    answer, heard = said(lambda text: aloud.append(text) or True)
    assert answer == {"outcome": "spoken"} and aloud == ["Hello, world"]
    assert [(line["text"], line["finished"]) for line in heard] == [("Hello, world", False), ("Hello, world", True)]
    assert heard[0]["request"] == heard[1]["request"]


def test_a_silent_sim_still_says_the_words_on_voice_said():
    answer, heard = said(None)
    assert answer == {"outcome": "spoken"} and heard[-1]["text"] == "Hello, world"


def test_a_refused_say_is_neither_spoken_nor_shown():
    bridge, aloud, shown = lamp_bridge(fast=True), [], []
    try:
        sim_voice.attach(bridge, lambda text: aloud.append(text) or True)
        bridge.emit = lambda topic, payload, **_: shown.append(topic)
        with pai.connect(f"127.0.0.1:{bridge.port}") as robot:
            assert robot.call("voice/say", {"text": "  "})["outcome"] == "refused"
        assert aloud == [] and "voice/said" not in shown
    finally:
        bridge.close()


@pytest.mark.parametrize("environ, terminal, speaks", [
    ({}, True, True),
    ({"CI": "false"}, True, True),
    ({}, False, False),
    ({"CI": "true"}, True, False),
    ({"CI": "1"}, True, False),
    ({"PAI_SIM_SPEAKER": "silent"}, True, False),
    ({"LAMP_SIM_SPEAKER": "silent"}, True, False),
    ({"LAMP_SIM_BACKGROUND": "1"}, False, True),
    ({"LAMP_SIM_BACKGROUND": "1", "PAI_SIM_SPEAKER": "silent"}, False, False),
    ({"LAMP_SIM_BACKGROUND": "1", "CI": "true"}, False, False),
])
def test_when_it_speaks(environ, terminal, speaks):
    assert (sim_voice.speaker(environ, terminal) is not None) is speaks


def test_a_background_sim_is_silent_unless_someone_started_it():
    assert "PAI_SIM_SPEAKER" not in sim_voice.child_environ({}, terminal=True)
    assert sim_voice.child_environ({}, terminal=False)["PAI_SIM_SPEAKER"] == "silent"
    assert sim_voice.child_environ({"CI": "true"}, terminal=True)["PAI_SIM_SPEAKER"] == "silent"


def test_the_engines_are_pai_sims_in_its_order():
    assert [engine[0] for engine in sim_voice.ENGINES] == ["say", "espeak-ng", "espeak", "spd-say"]


@pytest.mark.skipif(sys.platform == "win32", reason="stand-in programs are shell scripts")
def test_the_first_engine_that_works_gets_the_words_on_stdin(tmp_path):
    def engine(name, body):
        path = tmp_path / name
        path.write_text(f"#!/bin/sh\n{body}\n")
        os.chmod(path, 0o755)
        return (str(path),)

    heard = tmp_path / "heard"
    broken = engine("broken", "exit 1")
    works = engine("works", f"cat > '{heard}'")
    later = engine("later", f"touch '{tmp_path / 'later-ran'}'")
    assert sim_voice.speak("-f notes.txt", [(str(tmp_path / "absent"),), broken, works, later])
    assert heard.read_text() == "-f notes.txt" and not (tmp_path / "later-ran").exists()
    assert not sim_voice.speak("Hello", [(str(tmp_path / "absent"),), broken])
