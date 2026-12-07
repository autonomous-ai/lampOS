"""Relay ElevenLabs TTS, as the lamp calls it (lampOS/crates/voice/src/second_provider/net/tts.rs).

ws (default): the relay's socket under /ws/elevenlabs with `Authorization: Bearer <RELAY_KEY>`.
  eleven_v4_turbo -> text-to-dialogue/stream-input: one socket per clause, opened when the clause is ready,
                     {"voices":[id]}, {"inputs":[{"text","voice_id"}]}, {"flush":true}, {"close_socket":true}.
  other models    -> text-to-speech/{voice}/stream-input: {"text":" ","voice_settings":{"speed":1.0}},
                     {"text":"<clause> ","flush":true}, {"text":""}.
  Audio comes back base64 PCM 24 kHz in "audio"; the end is isFinal / is_final.
http (fallback): POST /elevenlabs/text-to-speech/{voice}/stream?output_format=pcm_24000 with `xi-api-key`.
The key is read from the environment per call and never logged.
"""
import base64
import json
import os
import time

import aiohttp

V4 = "eleven_v4_turbo"


def _key(env):
    k = os.environ.get(env, "")
    if not k:
        raise RuntimeError(f"{env} is not set")
    return k


def ws_root(base: str) -> str:
    return base.replace("https://", "wss://", 1).replace("http://", "ws://", 1).rstrip("/") + "/ws/elevenlabs"


class RelayTTS:
    def __init__(self, http: aiohttp.ClientSession, base: str, key_env: str, mode: str = "ws", speed: float = 1.0):
        self.http = http
        self.base = base.rstrip("/")
        self.key_env = key_env
        self.mode = mode
        self.speed = speed

    async def synth(self, text: str, voice_id: str, model_id: str, marks: dict | None = None):
        """Yields PCM16 24 kHz chunks (whole samples) for one clause."""
        gen = self._ws(text, voice_id, model_id, marks) if self.mode == "ws" else self._http(text, voice_id, model_id, marks)
        carry = b""
        async for chunk in gen:
            chunk = carry + chunk
            cut = len(chunk) & ~1
            carry = chunk[cut:]
            if cut:
                yield chunk[:cut]

    async def _http(self, text, voice_id, model_id, marks):
        url = f"{self.base}/elevenlabs/text-to-speech/{voice_id}/stream?output_format=pcm_24000"
        body = {"text": text, "model_id": model_id, "voice_settings": {"speed": self.speed}}
        async with self.http.post(url, json=body, headers={"xi-api-key": _key(self.key_env)}) as r:
            if marks is not None:
                marks["tts_headers"] = time.monotonic()
            if r.status != 200:
                raise RuntimeError(f"tts HTTP {r.status}: {(await r.text())[:200]}")
            async for chunk in r.content.iter_any():
                if chunk:
                    yield chunk

    async def _ws(self, text, voice_id, model_id, marks):
        root = ws_root(self.base)
        if model_id == V4:
            url = f"{root}/text-to-dialogue/stream-input?model_id={model_id}&output_format=pcm_24000"
            msgs = [{"voices": [voice_id]},
                    {"inputs": [{"text": text.strip(), "voice_id": voice_id}]},
                    {"flush": True}, {"close_socket": True}]
        else:
            url = (f"{root}/text-to-speech/{voice_id}/stream-input?model_id={model_id}"
                   f"&output_format=pcm_24000&inactivity_timeout=60")
            msgs = [{"text": " ", "voice_settings": {"speed": self.speed}},
                    {"text": text.strip() + " ", "flush": True}, {"text": ""}]
        async with self.http.ws_connect(url, headers={"Authorization": f"Bearer {_key(self.key_env)}"},
                                        max_msg_size=0, heartbeat=None) as ws:
            if marks is not None:
                marks["tts_open"] = time.monotonic()
            for m in msgs:
                await ws.send_str(json.dumps(m))
            async for m in ws:
                if m.type != aiohttp.WSMsgType.TEXT:
                    if m.type in (aiohttp.WSMsgType.CLOSE, aiohttp.WSMsgType.CLOSED, aiohttp.WSMsgType.ERROR):
                        break
                    continue
                j = json.loads(m.data)
                if j.get("error") or j.get("message") and not j.get("audio"):
                    raise RuntimeError(f"tts socket: {str(j.get('error') or j.get('message'))[:200]}")
                a = j.get("audio")
                if isinstance(a, str) and a:
                    yield base64.b64decode(a)
                if j.get("isFinal") or j.get("is_final"):
                    break


class SilentTTS:
    """relay.tts_mode "off", for text-only gate runs: no request to the relay (its TTS has a daily plan limit), 100 ms
    of silence per word so the reply flows as it would."""

    def __init__(self, *a, **kw):
        pass

    async def synth(self, text, voice_id, model_id, marks=None):
        import time
        if marks is not None:
            marks["tts_headers"] = marks["tts_first_audio"] = time.monotonic()
        x = bytes(max(1, len(text.split())) * 4800)
        for i in range(0, len(x), 960):
            yield x[i:i + 960]


class ToneTTS:
    """Test stand-in: 100 ms of quiet tone per word, in 20 ms chunks."""

    def __init__(self, *a, **kw):
        pass

    async def synth(self, text, voice_id, model_id, marks=None):
        import numpy as np
        n = max(1, len(text.split())) * 2400
        x = (np.sin(np.arange(n) * 2 * np.pi * 220 / 24000) * 2000).astype("<i2").tobytes()
        for i in range(0, len(x), 960):
            yield x[i:i + 960]
