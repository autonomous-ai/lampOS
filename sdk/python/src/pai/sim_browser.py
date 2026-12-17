"""``pai sim``'s side of Mirror's Camera, Mic and Speaker buttons. The browser owns the devices; the
relay key stays here. A webcam's frames are published on camera/jpeg by the page itself, and this
silences the test picture while they come. With a relay, ``sim/listen`` takes a recording and
``sim/speech`` gives a line's sound."""

from __future__ import annotations

import base64
import binascii
import threading
import time
from typing import Any, Callable

from .sim_relay import MIC_RATE, SPEECH_RATE, Relay
from .sim_voice import MOST_MIC_SECONDS
from .testing import FakeBridge

FRAME_HOLDS = 2.0  # a webcam silent this long, and the test picture is back
SPEAKER_HOLDS = 6.0  # the page renews its Speaker every 2 s; a closed tab gives the speaker back
MOST_WORDS = 2000


class Browser:
    def __init__(self, clock: Callable[[], float] = time.monotonic) -> None:
        self._clock = clock
        self._frame_until = 0.0
        self._speaker_until = 0.0
        self._muted_until = 0.0
        self._hearing = threading.Lock()

    def has_picture(self) -> bool:
        return self._clock() < self._frame_until

    def _host_speaker(self, request: dict[str, Any]) -> dict[str, Any]:
        # A muted browser renews this short lease. A closed tab cannot leave the host muted.
        self._muted_until = 0.0 if request.get("on") else self._clock() + SPEAKER_HOLDS
        return {"on": bool(request.get("on"))}

    def has_speaker(self) -> bool:
        return self._clock() < max(self._speaker_until, self._muted_until)

    def _published(self, topic: str, payload: Any) -> None:
        if topic == "camera/jpeg":
            self._frame_until = self._clock() + FRAME_HOLDS

    def _speaker(self, request: Any) -> dict[str, Any]:
        on = isinstance(request, dict) and request.get("on") is True
        self._speaker_until = self._clock() + SPEAKER_HOLDS if on else 0.0
        return {"on": on}


def _listen(bridge: FakeBridge, relay: Relay, browser: Browser, request: Any) -> dict[str, Any]:
    pcm = request.get("pcm") if isinstance(request, dict) else None
    most = MOST_MIC_SECONDS * MIC_RATE * 2
    if not isinstance(pcm, str) or len(pcm) > most * 4 // 3 + 4:
        raise ValueError(f"pcm is base64 of at most {MOST_MIC_SECONDS} s of 16-bit mono sound at {MIC_RATE} Hz")
    try:
        sound = base64.b64decode(pcm, validate=True)
    except binascii.Error:
        raise ValueError("pcm is not base64") from None
    if not sound or len(sound) % 2 or len(sound) > most:
        raise ValueError(f"pcm is base64 of at most {MOST_MIC_SECONDS} s of 16-bit mono sound at {MIC_RATE} Hz")
    if not browser._hearing.acquire(blocking=False):
        raise ValueError("still hearing the last recording")
    try:
        words = relay.transcribe(sound)
    finally:
        browser._hearing.release()
    if not words:
        return {"heard": ""}
    bridge.emit("voice/heard", {"text": words, "finished": True})

    def answer() -> None:  # as the terminal's talk: the words are a question, the answer is said
        reply = relay.think_fast({"prompt": words})
        if "text" in reply:
            bridge.emit("voice/said", {"text": " ".join(str(reply["text"]).split()), "finished": True})

    threading.Thread(target=answer, name="simulated robot's answer", daemon=True).start()
    return {"heard": words}


def _speech(relay: Relay, request: Any) -> dict[str, Any]:
    text = request.get("text") if isinstance(request, dict) else None
    if not isinstance(text, str) or not text.strip() or len(text) > MOST_WORDS:
        raise ValueError(f"text is 1 to {MOST_WORDS} characters")
    sound = relay.speech(text)
    return {"pcm": base64.b64encode(sound[: len(sound) // 2 * 2]).decode(), "rate": SPEECH_RATE}


def install(bridge: FakeBridge, relay: Relay | None) -> Browser:
    browser = Browser()
    bridge.on_publish.append(browser._published)
    bridge.add_service("sim/host_speaker", browser._host_speaker)
    if relay is not None:
        bridge.add_service("sim/listen", lambda request: _listen(bridge, relay, browser, request))
        bridge.add_service("sim/speech", lambda request: _speech(relay, request))
        bridge.add_service("sim/speaker", browser._speaker)
    return browser
