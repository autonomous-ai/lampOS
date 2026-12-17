"""pai sim's hearing on a relay key: a fake relay's transcription socket and a fake microphone."""

from __future__ import annotations

import io
import json
import threading
from typing import Any

import pytest
from websockets.sync.server import serve

from pai import sim_relay, sim_voice, testing

KEY = "test-key-not-real"


def result(text: str, final: bool = True) -> str:
    return json.dumps({"type": "Results", "is_final": final, "channel": {"alternatives": [{"transcript": text}]}})


@pytest.mark.parametrize("token", [KEY, "another"])
def test_transcribe_sends_the_sound_and_joins_the_final_words(monkeypatch, token):
    for name in ("http_proxy", "HTTP_PROXY", "all_proxy", "ALL_PROXY"):
        monkeypatch.delenv(name, raising=False)
    got: dict[str, Any] = {"sound": b""}

    def check(connection, request):
        got["path"] = request.path
        if request.headers["Authorization"] != f"Token {KEY}":
            return connection.respond(401, "no\n")
        return None

    def handler(connection):
        for message in connection:
            if isinstance(message, bytes):
                got["sound"] += message
            else:
                for reply in (result("what time", final=False), result("What time"), result("is it?"), '{"type":"Metadata"}'):
                    connection.send(reply)
                return

    with serve(handler, "127.0.0.1", 0, process_request=check) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        relay = sim_relay.Relay(token, f"http://127.0.0.1:{server.socket.getsockname()[1]}/ai")
        if token == KEY:
            assert relay.transcribe(b"\x01\x00" * 20000) == "What time is it?"
            assert got["sound"] == b"\x01\x00" * 20000
            assert got["path"].startswith("/ai/v1/ws/audio/transcriptions?model=nova-3-general&encoding=linear16")
        else:
            with pytest.raises(RuntimeError, match="answered 401"):
                relay.transcribe(b"\x01\x00")
        server.shutdown()


def test_the_companys_address():
    assert sim_relay.Relay(KEY).hearing_url.startswith(
        "wss://campaign-api.autonomous.ai/api/v1/ai/v1/ws/audio/transcriptions?")


class Relay:
    def __init__(self, heard: str = "what time is it", fails: str = "") -> None:
        self.heard, self.fails = heard, fails
        self.asked: list[str] = []

    def transcribe(self, sound: bytes) -> str:
        if self.fails:
            raise RuntimeError(self.fails)
        assert sound == b"sound"
        return self.heard

    def think_fast(self, request):
        self.asked.append(request["prompt"])
        return {"text": "Nearly\nnoon."}


class Mic:
    def start(self) -> None:
        pass

    def stop(self) -> bytes:
        return b"sound"


def run(typed: list[str], relay: Relay, mic: Any) -> tuple[list[Any], str]:
    bridge = testing.lamp_bridge(fast=True)
    events: list[Any] = []
    bridge.emit = lambda topic, payload, *a, **k: events.append((topic, payload["text"]))
    out = io.StringIO()
    try:
        sim_voice.talk(bridge, relay, iter(typed), out, mic)
    finally:
        bridge.close()
    return events, out.getvalue()


def test_enter_speak_enter_is_heard_answered_and_said():
    events, out = run(["\n", "\n"], Relay(), Mic())
    assert events == [("voice/heard", "what time is it"), ("voice/said", "Nearly noon.")]
    assert "listening" in out and "heard: what time is it" in out


def test_a_typed_question_needs_no_microphone():
    relay = Relay()
    events, out = run(["hello\n"], relay, None)
    assert relay.asked == ["hello"] and events[-1] == ("voice/said", "Nearly noon.")
    assert "pip install sounddevice" in out


@pytest.mark.parametrize(("relay", "words"), [(Relay(heard=""), "heard no words"), (Relay(fails="the relay answered 429"), "429")])
def test_nothing_heard_asks_nothing(relay, words):
    events, out = run(["\n", "\n"], relay, Mic())
    assert events == [] and relay.asked == [] and words in out


def test_a_microphone_that_does_not_open_leaves_typing():
    class Refused:
        def start(self):
            raise PermissionError

    events, out = run(["\n", "hello\n"], Relay(), Refused())
    assert "did not open" in out and events[0] == ("voice/heard", "hello")
