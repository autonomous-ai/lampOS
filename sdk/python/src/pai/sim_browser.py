"""``pai sim``'s side of Mirror's camera, mic and speaker. The browser owns the devices; the
relay key stays here. A webcam's frames are published on camera/jpeg by the page itself, and this
silences the test picture while they come. With a relay, ``sim/listen`` takes a recording.

A line is heard once. While a page holds the speaker, ``sim/speech`` gives it the very sound the
simulator made for the line, the page takes it with ``sim/speaker {"play": line}``, and only then
plays it; a line no page takes in time is the simulator's to play."""

from __future__ import annotations

import base64
import binascii
import threading
import time
from typing import Any, Callable

from . import sim_lamp
from .sim_relay import MIC_RATE, Relay
from .sim_voice import MOST_MIC_SECONDS, can_render
from .testing import FakeBridge

FRAME_HOLDS = 2.0  # a webcam silent this long, and the test picture is back
SPEAKER_HOLDS = 6.0  # the page renews its Speaker every 2 s; a closed tab gives the speaker back
MOST_WORDS = 2000
TAKE_SECONDS = 2.0  # a page that has not taken a line's sound by now is not going to play it
MAKE_SECONDS = 60.0  # the longest a page waits for a line's sound


class Offered:
    def __init__(self, line: int, text: str) -> None:
        self.line, self.text = line, text
        self.made = threading.Event()
        self.taken = threading.Event()
        self.over = threading.Event()  # taken by a page, or cancelled
        self.cancelled = False
        self.sound: tuple[bytes, int] | None = None
        self.open = True


class Browser:
    def __init__(self, clock: Callable[[], float] = time.monotonic) -> None:
        self._clock = clock
        self._frame_until = 0.0
        self._speaker_until = 0.0
        self._mutes = 0  # how many times a speaker has been turned off: a line from before the last one is over
        self._muting: set[Any] = set()  # the pages whose speaker is off, each until it says otherwise or goes
        self._caller: Callable[[], Any] = lambda: None
        self._hearing = threading.Lock()
        self._lines = threading.Lock()
        self._offered: list[Offered] = []
        self._last = 0

    def expect(self, text: str) -> Offered | None:
        """A line about to be said: the page's to ask for, if a page holds the speaker now."""
        if not self.has_speaker() or len(text) > MOST_WORDS:
            return None
        with self._lines:
            self._last += 1
            offered = Offered(self._last, text)
            self._offered.append(offered)
            return offered

    def ticket(self) -> Callable[[], bool]:
        """For a line said now: whether it has been cancelled since, by a speaker turned off."""
        with self._lines:
            mine = self._mutes
        return lambda: self._mutes != mine or self.muted()

    def give(self, offered: Offered, sound: tuple[bytes, int] | None) -> bool:
        """The line's sound, or None for none. True once a page has taken it (after as long as it
        plays, so the next line waits), or if it was cancelled; False and it is the simulator's."""
        offered.sound = sound
        offered.made.set()
        if sound is not None and self.has_speaker():
            offered.over.wait(TAKE_SECONDS)
        with self._lines:
            offered.open = False
            self._offered.remove(offered)
            taken = offered.taken.is_set()
            if offered.cancelled:
                return True
        if taken and sound is not None:
            time.sleep(len(sound[0]) / 2 / sound[1])
        return taken

    def _take(self, line: Any) -> dict[str, Any]:
        with self._lines:
            for offered in self._offered:
                if offered.line == line and offered.open and offered.sound is not None and not offered.taken.is_set():
                    if offered.cancelled or self._muting:
                        break
                    offered.taken.set()
                    offered.over.set()
                    return {"play": True}
        return {"play": False}

    def _speech(self, request: Any) -> dict[str, Any]:
        text = request.get("text") if isinstance(request, dict) else None
        if not isinstance(text, str) or not text.strip() or len(text) > MOST_WORDS:
            raise ValueError(f"text is 1 to {MOST_WORDS} characters")
        with self._lines:
            offered = next((each for each in self._offered if each.text == text and not each.taken.is_set() and not each.cancelled), None)
        if offered is None or not offered.made.wait(MAKE_SECONDS) or offered.sound is None or offered.cancelled:
            return {"line": None}
        sound, rate = offered.sound
        return {"line": offered.line, "pcm": base64.b64encode(sound).decode(), "rate": rate}

    def has_picture(self) -> bool:
        return self._clock() < self._frame_until

    def _host_speaker(self, request: dict[str, Any]) -> dict[str, Any]:
        # Held by the page's connection, not by a timer: a hidden tab's timers are throttled.
        page = self._caller()
        with self._lines:
            if request.get("on"):
                self._muting.discard(page)
            else:
                self._muting.add(page)
                self._mutes += 1
                for offered in self._offered:
                    if not offered.taken.is_set():
                        offered.cancelled = True
                        offered.over.set()
        return {"on": bool(request.get("on"))}

    def left(self, page: Any) -> None:
        with self._lines:
            self._muting.discard(page)

    def has_speaker(self) -> bool:
        return self._clock() < self._speaker_until

    def muted(self) -> bool:
        """Mirror's speaker is off: a line is played nowhere."""
        return bool(self._muting)

    def _published(self, topic: str, payload: Any) -> None:
        if topic == "camera/jpeg":
            self._frame_until = self._clock() + FRAME_HOLDS

    def _speaker(self, request: Any) -> dict[str, Any]:
        if isinstance(request, dict) and "play" in request:
            return self._take(request["play"])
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


def install(bridge: FakeBridge, relay: Relay | None) -> Browser:
    browser = Browser()
    bridge.on_publish.append(browser._published)
    browser._caller = lambda: getattr(bridge.calling, "client", None)
    bridge.on_leave.append(browser.left)
    bridge.add_service("sim/host_speaker", browser._host_speaker)
    bridge.add_service("sim/lamp", lambda request: sim_lamp.serve(bridge, request))
    if relay is not None:
        bridge.add_service("sim/listen", lambda request: _listen(bridge, relay, browser, request))
    if relay is not None or can_render():
        bridge.add_service("sim/speech", browser._speech)
        bridge.add_service("sim/speaker", browser._speaker)
    return browser
