"""``pai sim``'s think fast and think slow on a relay key: with ``PAI_RELAY_KEY`` set, both ask the
company's relay, as the full virtual lamp's voice and agent do; without one they keep the
stand-in answers.

The key is found as pai-sim finds it (os/crates/sim/README.md, "Your own voice keys"): an exported
variable, then ``.env`` in the folder ``pai sim`` started in, then ``~/.lampos/.env``. The
relay's address counts only from the same place as the key, so a cloned folder's ``.env`` cannot
send an exported key to its host. The key is never printed, never sent on a redirect and never
given to a program ``pai deploy`` runs here.
"""

from __future__ import annotations

import contextlib
import http.client
import json
import os
import stat
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any, Mapping, NamedTuple, Sequence

URL = "https://campaign-api.autonomous.ai/api/v1/ai"
MODEL = "deepseek-flash"  # what the lamp's agent asks on this path (os/crates/cloud hermes_llm.rs)
KEY_NAMES = ("PAI_RELAY_KEY", "LAMPOS_VOICE_RELAY_KEY", "LAMP_RELAY_KEY")  # the new name wins, then the older ones
URL_NAMES = ("PAI_RELAY_URL", "LAMPOS_VOICE_RELAY_URL", "LAMP_RELAY_URL")
# What no program deployed on the simulated robot gets from the environment.
# PAI_SIM_TRUST(_FILE): the token of the simulator's trusted clients (testing.TRUST_HEADER), never a program's.
TRUST_NAMES = ("PAI_SIM_TRUST", "PAI_SIM_TRUST_FILE")
SECRET_NAMES = frozenset((*KEY_NAMES, *URL_NAMES, *TRUST_NAMES))
VOICE, SPEECH_MODEL, SPEECH_RATE = "21m00Tcm4TlvDq8ikWAM", "eleven_v4_turbo", 24000  # the lamp's (second.json's defaults)
MOST_SPEECH_BYTES = 8 * 1024 * 1024  # under three minutes of sound
MIC_RATE = 16000
HEAR_SECONDS = 15.0  # for the words, once the sound is sent
MOST_FILE_BYTES = 16 * 1024
MOST_ANSWER_BYTES = 1024 * 1024
FAST_SECONDS, SLOW_SECONDS, CHECK_SECONDS = 25.0, 120.0, 5.0
PERSONA = "You are a friendly desk lamp robot. Answer in one or two short sentences, as speech: no markdown."
SLOW = "You are a desk lamp robot's agent. You have no tools here. Do the task in text, briefly, with no markdown."

NO_KEY = ("pai: no PAI_RELAY_KEY, so think fast and slow give stand-in answers. "
          "For real ones, put PAI_RELAY_KEY=... in a .env here and start again")


class BadAddress(ValueError):
    pass


class _NoRedirects(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args: Any, **kwargs: Any) -> None:  # urllib would send the key along
        return None


def _values(found: Mapping[str, str], names: Sequence[str]) -> str:
    return next((found[name].strip() for name in names if found.get(name, "").strip()), "")


def _dotenv(path: Path, notes: list[str]) -> dict[str, str]:
    """The relay's lines of one .env; a file that is a link, not yours or too large is skipped
    with a note, and one others can read is closed to mode 600."""
    try:
        info = path.lstat()
    except OSError:
        return {}
    mine = os.name == "nt" or info.st_uid == os.getuid()
    if not stat.S_ISREG(info.st_mode) or not mine or info.st_size > MOST_FILE_BYTES:
        notes.append(f"pai: {path} is skipped: it must be a file of yours, not a link, at most 16 KiB")
        return {}
    try:
        text = path.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError):
        notes.append(f"pai: {path} is skipped: it could not be read as text")
        return {}
    found: dict[str, str] = {}
    for line in text.splitlines():
        line = line.strip()
        if line.startswith(("export ", "export\t")):
            line = line[6:].lstrip()
        name, equals, value = line.partition("=")
        name, value = name.strip(), value.strip()
        if not equals or name not in (*KEY_NAMES, *URL_NAMES):
            continue
        if value[:1] in ("'", '"') and value.find(value[0], 1) > 0:
            value = value[1 : value.find(value[0], 1)]
        else:
            value = value.split(" #", 1)[0].rstrip()
        found[name] = value
    if found and os.name != "nt" and info.st_mode & 0o077:
        try:
            path.chmod(0o600)
            notes.append(f"pai: {path} was readable by others; now mode 600")
        except OSError:
            notes.append(f"pai: {path} can be read by others; run: chmod 600 {path}")
    return found


class Found(NamedTuple):
    relay: "Relay | None"
    notes: list[str]  # lines for the terminal; none holds a key


def find(environ: Mapping[str, str] | None = None, folder: Path | None = None, home: Path | None = None) -> Found:
    environ = os.environ if environ is None else environ
    notes: list[str] = []
    places: list[tuple[str, Mapping[str, str]]] = [("environment", environ)]
    paths = [(folder or Path.cwd()) / ".env"]
    with contextlib.suppress(RuntimeError):  # no home folder is known
        paths.append((home or Path.home()) / ".lampos" / ".env")
    places += [(str(path), _dotenv(path, notes)) for path in paths]
    for where, values in places:
        key = _values(values, KEY_NAMES)
        if not key:
            continue
        url = _values(values, URL_NAMES)
        if not url and any(_values(other, URL_NAMES) for _, other in places):
            notes.append("pai: PAI_RELAY_URL is ignored: a key is sent only to an address from its own place")
        if not key.isascii() or not key.isprintable() or " " in key:
            notes.append(f"pai: the relay key from {where} is not one word of plain text, so it is not used")
            return Found(None, notes)
        try:
            return Found(Relay(key, url or URL, where), notes)
        except BadAddress as error:
            notes.append(f"pai: {error}, so the relay is not used")
            return Found(None, notes)
    return Found(None, notes)


class Relay:
    def __init__(self, key: str, url: str = URL, where: str = "environment") -> None:
        parts = urllib.parse.urlsplit(url)
        local = parts.scheme == "http" and parts.hostname in ("127.0.0.1", "::1", "localhost")
        if (not (parts.scheme == "https" or local) or not parts.hostname or parts.username is not None
                or any(mark in url for mark in "?#@")):
            raise BadAddress("PAI_RELAY_URL must be an https:// address with a host and no ? # or @")
        base = url.rstrip("/")
        under = base + "/v1" if base.endswith("/ai") else base
        self.chat_url = under + "/deepseek/chat/completions"
        self.check_url = under + "/elevenlabs/models"  # no text is sent, so nothing is billed
        self.speech_url = under + f"/elevenlabs/text-to-speech/{VOICE}/stream?output_format=pcm_{SPEECH_RATE}"
        query = urllib.parse.urlencode({"model": "nova-3-general", "encoding": "linear16", "sample_rate": MIC_RATE,
                                        "channels": 1, "language": "en", "smart_format": "true"})
        self.hearing_url = ("ws" if local else "wss") + under[len(parts.scheme):] + "/ws/audio/transcriptions?" + query
        self.where = where
        self._key = key
        self._open = urllib.request.build_opener(_NoRedirects).open

    def __repr__(self) -> str:
        return f"Relay(key from {self.where})"

    def _request(self, url: str, body: bytes | None, speech: bool = False) -> urllib.request.Request:
        # Speech takes the key as ElevenLabs does, on the relay too (the lamp's voice sends it so).
        auth = {"xi-api-key": self._key} if speech else {"Authorization": f"Bearer {self._key}"}
        return urllib.request.Request(url, data=body, headers={
            **auth, "Content-Type": "application/json", "User-Agent": "pai-sim",
        })

    def _key_status(self) -> int | None:
        """What the relay answers a look at the key: its HTTP status, or None for no answer."""
        try:
            with self._open(self._request(self.check_url, None), timeout=CHECK_SECONDS):
                return 200
        except urllib.error.HTTPError as error:
            error.close()
            return error.code
        except (OSError, http.client.HTTPException):
            return None

    def check(self) -> str:
        """The one line the start says about the key: accepted, refused, or not checked now."""
        status = self._key_status()
        if status == 200:
            return "pai: relay key: accepted by the relay (its allowance is not checked)"
        if status in (401, 403):
            return f"pai: relay key: refused ({status}): think will not answer; check PAI_RELAY_KEY"
        why = "it could not be reached" if status is None else f"it answered {status}"
        return f"pai: relay key: set, the relay could not check it now ({why})"

    def trouble(self) -> str | None:
        """For a background start, which says nothing about a good key: the one line for a key the
        relay refuses or a relay that gives no good answer, or None."""
        status = self._key_status()
        if status == 200:
            return None
        if status in (401, 403):
            return f"pai: the relay refused your key ({status}). Check PAI_RELAY_KEY, then pai sim stop and start it again"
        why = "did not answer" if status is None else f"answered {status}"
        return f"pai: the relay {why}, so thinking and the relay's voice may not work now"

    def ask(self, prompt: str, system: str | None, timeout: float) -> str:
        """The model's answer as text. RuntimeError says why there is none, never with the key or
        with the relay's own words, which could repeat it."""
        messages = [{"role": "system", "content": system}] if system else []
        messages.append({"role": "user", "content": prompt})
        body = json.dumps({"model": MODEL, "messages": messages, "stream": False}).encode()
        try:
            with self._open(self._request(self.chat_url, body), timeout=timeout) as answer:
                raw = answer.read(MOST_ANSWER_BYTES + 1)
        except urllib.error.HTTPError as error:
            error.close()
            if error.code in (401, 403):
                raise RuntimeError(f"the relay refused the key ({error.code}): check PAI_RELAY_KEY") from None
            if error.code in (402, 429):
                raise RuntimeError(f"the relay answered {error.code}: the key's allowance is used up, or it is asked too often") from None
            raise RuntimeError(f"the relay answered {error.code}") from None
        except TimeoutError:
            raise RuntimeError(f"the relay did not answer in {timeout:g} s") from None
        except (OSError, http.client.HTTPException):
            raise RuntimeError("the relay could not be reached: is the network, or PAI_RELAY_URL, right?") from None
        try:
            if len(raw) > MOST_ANSWER_BYTES:
                raise ValueError
            text = json.loads(raw)["choices"][0]["message"]["content"]
        except (ValueError, KeyError, IndexError, TypeError):
            raise RuntimeError("the relay's answer was not a chat completion") from None
        if not isinstance(text, str) or not text.strip():
            raise RuntimeError("the relay answered no text")
        return text.strip()

    def speech(self, text: str) -> bytes:
        """``text`` spoken, as 16-bit mono samples at SPEECH_RATE. RuntimeError says why not."""
        body = json.dumps({"text": text, "model_id": SPEECH_MODEL, "voice_settings": {"speed": 1.0}}).encode()
        try:
            with self._open(self._request(self.speech_url, body, speech=True), timeout=FAST_SECONDS) as answer:
                sound = answer.read(MOST_SPEECH_BYTES + 1)
        except urllib.error.HTTPError as error:
            error.close()
            raise RuntimeError(f"the relay answered {error.code}") from None
        except (OSError, http.client.HTTPException):
            raise RuntimeError("the relay could not be reached") from None
        if not sound or len(sound) > MOST_SPEECH_BYTES:
            raise RuntimeError("the relay sent no usable sound")
        return sound

    def transcribe(self, sound: bytes) -> str:
        """The words in ``sound`` (16-bit mono at MIC_RATE), "" for none. RuntimeError says why not."""
        import time

        from websockets.exceptions import ConnectionClosed, InvalidStatus, WebSocketException
        from websockets.sync.client import connect

        words: list[str] = []
        try:
            # The lamp's voice sends this one's key as Deepgram does, on the relay too.
            with connect(self.hearing_url, additional_headers={"Authorization": f"Token {self._key}"},
                         open_timeout=10, close_timeout=2) as socket:
                for at in range(0, len(sound), MIC_RATE):
                    socket.send(sound[at : at + MIC_RATE])
                socket.send(json.dumps({"type": "CloseStream"}))
                until = time.monotonic() + HEAR_SECONDS
                with contextlib.suppress(ConnectionClosed, TimeoutError):
                    while True:
                        message = socket.recv(timeout=max(0.0, until - time.monotonic()))
                        with contextlib.suppress(ValueError, KeyError, IndexError, TypeError):
                            said = json.loads(message)
                            if said.get("type") == "Metadata":  # Deepgram's last word
                                break
                            text = said["channel"]["alternatives"][0]["transcript"]
                            if said.get("is_final") and text.strip():
                                words.append(text.strip())
        except InvalidStatus as error:
            raise RuntimeError(f"the relay answered {error.response.status_code}") from None
        except (OSError, TimeoutError, WebSocketException):
            raise RuntimeError("the relay could not be reached") from None
        return " ".join(words)

    def think_fast(self, request: Any) -> dict[str, Any]:
        """think/fast's handler: the request checked as the stand-in checks it, then asked."""
        from .testing import _think_fast

        refused = _think_fast(request) if isinstance(request, dict) else {"error": "invalid_request"}
        if "error" in refused:
            return refused
        system = request.get("system") or (PERSONA if request.get("persona", True) else None)
        try:
            return {"text": self.ask(request["prompt"], system, FAST_SECONDS)}
        except RuntimeError as error:
            return {"error": str(error)}

    def think_slow(self, task: str) -> str:
        return self.ask(task, SLOW, SLOW_SECONDS)
