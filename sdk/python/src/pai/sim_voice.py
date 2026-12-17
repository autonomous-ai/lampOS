"""``pai sim``'s voice: what the simulated robot says is spoken on this computer, one line after
another: by the relay with a key, by this computer's own speech without one or when the relay
fails. ``PAI_SIM_SPEAKER=silent`` is silent and asks the relay for nothing, and so is a CI job and
a run with nobody at a terminal. pai.testing's bridge on its own, which programs' tests use, never
speaks."""

from __future__ import annotations

import contextlib
import os
import queue
import shutil
import subprocess
import sys
import tempfile
import threading
import wave
from typing import Any, Callable, Mapping, TextIO

from .sim_relay import MIC_RATE, SECRET_NAMES, SPEECH_RATE, Relay
from .testing import FakeBridge

MOST_MIC_SECONDS = 60
NO_MIC = ('no microphone package: add it with  pip install sounddevice  '
          '(with uvx: --with sounddevice). Typing a question works without it')
LINES = 20  # waiting to be spoken; more are left out
MOST_SECONDS = 180


def silent(environ: Mapping[str, str]) -> bool:
    return environ.get("PAI_SIM_SPEAKER", environ.get("LAMP_SIM_SPEAKER")) == "silent"


def unattended(environ: Mapping[str, str], terminal: bool) -> bool:
    return environ.get("CI", "").lower() not in ("", "0", "false") or not terminal


def at_a_terminal() -> bool:
    """Whether a person ran this command: its stdin or its stdout is a terminal (with
    ``eval "$(pai sim --background)"`` only stdin is)."""
    for stream in (sys.stdin, sys.stdout):
        with contextlib.suppress(AttributeError, ValueError):
            if stream.isatty():
                return True
    return False


def child_environ(environ: Mapping[str, str], terminal: bool) -> dict[str, str]:
    """A background sim has no terminal of its own, so whether anyone is there is decided by the
    command that starts it, and passed on in the setting there already is."""
    return {**environ, "PAI_SIM_SPEAKER": "silent"} if unattended(environ, terminal) else dict(environ)


def players(path: str) -> list[list[str]]:
    if sys.platform == "darwin":
        return [["afplay", path]]
    return [["paplay", path], ["aplay", "-q", path], ["ffplay", "-nodisp", "-autoexit", "-loglevel", "quiet", path]]


def own_voices() -> list[list[str]]:
    """This computer's own text-to-speech, each taking the words on its stdin."""
    if sys.platform == "darwin":
        return [["say", "-f", "-"]]
    return [["espeak-ng", "--stdin"], ["espeak", "--stdin"], ["spd-say", "--wait", "-e"]]


def _run(commands: list[list[str]], words: str | None = None) -> bool:
    env = {key: value for key, value in os.environ.items() if key not in SECRET_NAMES}
    for command in commands:
        if not shutil.which(command[0]):
            continue
        with contextlib.suppress(OSError, subprocess.SubprocessError):
            done = subprocess.run(command, input=(words or "").encode(), env=env, timeout=MOST_SECONDS,
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            if done.returncode == 0:
                return True
    return False


def say_aloud(relay: Relay | None, text: str, note: Callable[[str], None]) -> None:
    if relay is None:
        if not _run(own_voices(), text):
            note("nothing here can speak (no say, espeak-ng, espeak or spd-say), so the words are only on Mirror")
        return
    try:
        sound = relay.speech(text)
    except RuntimeError as error:
        note(f"no relay voice ({error}): using this computer's own")
    else:
        handle, path = tempfile.mkstemp(prefix="pai-sim-say-", suffix=".wav")
        try:
            with os.fdopen(handle, "wb") as raw, wave.open(raw, "wb") as out:
                out.setnchannels(1)
                out.setsampwidth(2)
                out.setframerate(SPEECH_RATE)
                out.writeframes(sound[: len(sound) // 2 * 2])
            if _run(players(path)):
                return
        finally:
            with contextlib.suppress(OSError):
                os.unlink(path)
        note("no player took the sound: using this computer's own voice")
    if not _run(own_voices(), text):
        note("nothing here can speak, so the words are only on Mirror")


def speak(bridge: FakeBridge, relay: Relay | None, out: TextIO, elsewhere: Callable[[], bool] = lambda: False) -> None:
    """Speaks each ``voice/said`` on ``bridge`` from now on, off to the side. While ``elsewhere``
    (Mirror's Speaker is on) the line is the browser's to play."""

    def note(line: str) -> None:
        with contextlib.suppress(OSError, ValueError):
            print(f"sim: {line}", file=out, flush=True)

    if silent(os.environ):
        note("speaker silent (PAI_SIM_SPEAKER=silent): what it says is only on Mirror")
        return
    # A background sim's starter has decided already (child_environ).
    if unattended(os.environ, at_a_terminal() or bool(os.environ.get("LAMP_SIM_BACKGROUND"))):
        note("speaker silent (CI, or nobody at a terminal): what it says is only on Mirror. Run pai sim in a terminal to hear it")
        return
    waiting: queue.Queue[str] = queue.Queue(LINES)

    def work() -> None:
        while True:
            say_aloud(relay, waiting.get(), note)

    threading.Thread(target=work, name="simulated robot's speaker", daemon=True).start()
    emit = bridge.emit

    def emitted(topic: str, payload: Any, *args: Any, **kwargs: Any) -> Any:
        if topic == "voice/said" and isinstance(payload, dict):
            text = payload.get("text")
            if isinstance(text, str) and text.strip() and not elsewhere():
                with contextlib.suppress(queue.Full):
                    waiting.put_nowait(text)
        return emit(topic, payload, *args, **kwargs)

    bridge.emit = emitted  # type: ignore[method-assign]
    note("speaker on: what it says is spoken here (PAI_SIM_SPEAKER=silent turns that off)")


class Microphone:
    """This computer's microphone through sounddevice, which is optional."""

    def __init__(self, sounddevice: Any) -> None:
        self._device = sounddevice
        self._sound = bytearray()
        self._stream: Any = None

    def start(self) -> None:
        self._sound = bytearray()

        def take(block: Any, *_: Any) -> None:
            if len(self._sound) < MOST_MIC_SECONDS * MIC_RATE * 2:
                self._sound.extend(bytes(block))

        self._stream = self._device.RawInputStream(samplerate=MIC_RATE, channels=1, dtype="int16", callback=take)
        self._stream.start()

    def stop(self) -> bytes:
        stream, self._stream = self._stream, None
        stream.stop()
        stream.close()
        return bytes(self._sound)


def microphone() -> Microphone | None:
    try:
        import sounddevice
    except (ImportError, OSError):  # OSError: the package without PortAudio
        return None
    return Microphone(sounddevice)


def talk(bridge: FakeBridge, relay: Relay, lines: TextIO, out: TextIO, mic: Microphone | None) -> None:
    """A conversation from the terminal, until ``lines`` ends: a typed line is a question; an empty
    one (Enter) listens until the next Enter and asks what was heard. The answer is said."""

    def note(line: str) -> None:
        with contextlib.suppress(OSError, ValueError):
            print(f"sim: {line}", file=out, flush=True)

    if mic is None:
        note(NO_MIC)
        note("type a question and press Enter")
    else:
        note("press Enter and speak, then Enter again. Or type a question")
    for line in lines:
        words = line.strip()
        if not words:
            if mic is None:
                note(NO_MIC)
                continue
            try:
                mic.start()
            except Exception as error:  # sounddevice's own, or a refused microphone
                note(f"the microphone did not open ({type(error).__name__}): typing still works")
                continue
            note("listening... press Enter when you have finished")
            ended = next(lines, None) is None
            sound = mic.stop()
            if ended:
                return
            try:
                words = relay.transcribe(sound)
            except RuntimeError as error:
                note(f"could not hear that ({error}): typing still works")
                continue
            if not words:
                note("heard no words: press Enter and try again")
                continue
            note(f"heard: {words}")
        bridge.emit("voice/heard", {"text": words, "finished": True})
        answer = relay.think_fast({"prompt": words})
        if "text" not in answer:
            note(f"no answer: {answer.get('error')}")
            continue
        said = " ".join(str(answer["text"]).split())
        bridge.emit("voice/said", {"text": said, "finished": True})
