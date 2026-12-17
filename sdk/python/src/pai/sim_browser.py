"""``pai sim``'s side of Mirror's camera, mic and speaker. The browser owns the devices; the
relay key stays here. A webcam's frames are published on camera/jpeg by the page itself, and this
silences the test picture while they come. With a relay, ``sim/listen`` takes a recording.
``sim/speech`` gives a line's sound: the relay's voice, or this computer's own (``say`` on a Mac,
espeak-ng elsewhere) without a relay or when it fails. Mirror plays that sound through Web Audio,
so a recorded clip carries the robot's voice."""

from __future__ import annotations

import base64
import binascii
import contextlib
import re
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import wave
from typing import Any, Callable

from .sim_relay import MIC_RATE, SECRET_NAMES, SPEECH_RATE, Relay
from .sim_voice import MOST_MIC_SECONDS, MOST_SECONDS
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


Render = Callable[..., "tuple[bytes, int] | None"]


VOICE_NAME = re.compile(r"[A-Za-z][A-Za-z0-9 ()._-]{0,39}")


def renderers(path: str, voice: str | None = None) -> list[list[str]]:
    """This computer's own text-to-speech, each writing the words on its stdin to a WAV at ``path``.
    On a Mac the chosen system voice comes first, as ``pai sim`` speaks with it. A Siri voice plays
    aloud but writes an almost empty file, so Samantha, which every Mac has, follows."""
    if sys.platform == "darwin":
        out = ["-o", path, f"--data-format=LEI16@{SPEECH_RATE}", "-f", "-"]
        if voice:  # a named voice or none: never another speaker's
            return [["say", "-v", voice, *out]] if voice in mac_voices() else []
        return [["say", *out], ["say", "-v", "Samantha", *out]]
    if voice:
        return [[tool, "-v", voice, "-w", path, "--stdin"] for tool in ("espeak-ng", "espeak")]
    return [["espeak-ng", "-w", path, "--stdin"], ["espeak", "-w", path, "--stdin"]]


_mac_voices: set[str] | None = None


def mac_voices() -> set[str]:
    """The voices ``say`` has, by name. ``say -v`` with an unknown name quietly uses the default
    voice, so a person's voice is checked against this list first."""
    global _mac_voices
    if _mac_voices is None:
        found: set[str] = set()
        with contextlib.suppress(OSError, subprocess.SubprocessError):
            listed = subprocess.run(["say", "-v", "?"], capture_output=True, text=True, timeout=20).stdout
            # "Grandma (English (US)) en_US    # Hello!": the name, then a locale, then the sample
            found = {name for line in listed.splitlines()
                     if (name := re.split(r"\s+[a-z]{2,3}[_-][A-Za-z0-9]+\s+#", line, maxsplit=1)[0].strip())}
        _mac_voices = found
    return _mac_voices


def has_own_voice() -> bool:
    return any(shutil.which(command[0]) for command in renderers("voice.wav"))


def own_speech(text: str, voice: str | None = None) -> tuple[bytes, int] | None:
    """The words as 16-bit mono sound and its rate, in this computer's own voice, or None. With
    ``voice`` (a person in a moment keeps theirs) only that voice is used."""
    env = {key: value for key, value in os.environ.items() if key not in SECRET_NAMES}
    handle, path = tempfile.mkstemp(prefix="pai-sim-speech-", suffix=".wav")
    os.close(handle)
    try:
        for command in renderers(path, voice):
            if not shutil.which(command[0]):
                continue
            with contextlib.suppress(OSError, subprocess.SubprocessError, wave.Error, EOFError):
                done = subprocess.run(command, input=text.encode(), env=env, timeout=MOST_SECONDS,
                                      stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                if done.returncode != 0:
                    continue
                with wave.open(path, "rb") as sound:
                    if sound.getsampwidth() != 2:
                        continue
                    frames = sound.readframes(sound.getnframes())
                    if sound.getnchannels() > 1:  # keep the first channel
                        width = 2 * sound.getnchannels()
                        frames = b"".join(frames[i:i + 2] for i in range(0, len(frames), width))
                    # Under a tenth of a second for real words is a voice that cannot write files.
                    if len(frames) >= sound.getframerate() // 5:
                        return frames, sound.getframerate()
        return None
    finally:
        with contextlib.suppress(OSError):
            os.unlink(path)


def _speech(relay: Relay | None, render: Render, request: Any) -> dict[str, Any]:
    text = request.get("text") if isinstance(request, dict) else None
    if not isinstance(text, str) or not text.strip() or len(text) > MOST_WORDS:
        raise ValueError(f"text is 1 to {MOST_WORDS} characters")
    voice = request.get("voice")
    if voice is not None:
        # Another speaker than the robot: a person's line, in this computer's voice by that name.
        if not isinstance(voice, str) or not VOICE_NAME.fullmatch(voice):
            raise ValueError("voice is a voice's name: letters, digits, spaces and ()._- up to 40")
        own = render(text, voice)
        if own is None:  # the page falls back to its own speech for this line
            raise RuntimeError(f"no voice named {voice} here")
        sound, rate = own
        # Echoed, so a page can tell this from a simulator that ignores ``voice``.
        return {"pcm": base64.b64encode(sound[: len(sound) // 2 * 2]).decode(), "rate": rate, "voice": voice}
    if relay is not None:
        with contextlib.suppress(RuntimeError):  # the relay failed: this computer's own voice
            sound = relay.speech(text)
            return {"pcm": base64.b64encode(sound[: len(sound) // 2 * 2]).decode(), "rate": SPEECH_RATE}
    own = render(text)
    if own is None:
        raise RuntimeError("no voice here: no relay, and no say, espeak-ng or espeak")
    sound, rate = own
    return {"pcm": base64.b64encode(sound[: len(sound) // 2 * 2]).decode(), "rate": rate}


def install(bridge: FakeBridge, relay: Relay | None, render: Render = own_speech,
            own_voice: Callable[[], bool] = has_own_voice) -> Browser:
    browser = Browser()
    bridge.on_publish.append(browser._published)
    bridge.add_service("sim/host_speaker", browser._host_speaker)
    if relay is not None:
        bridge.add_service("sim/listen", lambda request: _listen(bridge, relay, browser, request))
    # Mirror's Speaker plays each line from here through Web Audio, so a clip records it.
    if relay is not None or own_voice():
        bridge.add_service("sim/speech", lambda request: _speech(relay, render, request))
        bridge.add_service("sim/speaker", browser._speaker)
    return browser
