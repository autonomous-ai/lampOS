"""Streaming STT: Deepgram nova-3 through the relay, as the lamp calls it (net/stt.rs; relay-calls.md):
wss://<relay>/ws/audio/transcriptions?model=nova-3-general&encoding=linear16&sample_rate=16000&channels=1
&language=<code>&smart_format=true&interim_results=true&endpointing=<ms>&vad_events=true[&keyterm=...]
with `Authorization: Token <RELAY_KEY>`. Deepgram's own endpointing is set high and not used for the end of turn;
the session sends {"type":"Finalize"} at its candidate. The key is never logged.
"""
import asyncio
import json
import logging
import os
import time
from urllib.parse import urlencode

import aiohttp

log = logging.getLogger("voice.stt")


class Transcript:
    """This turn's text: Deepgram's final segments, plus the current interim."""

    def __init__(self):
        self.finals: list[str] = []
        self.interim = ""
        self.finalized_t = None        # when the Finalize answer (from_finalize) arrived

    @property
    def text(self) -> str:
        return " ".join([*self.finals, self.interim]).strip()

    @property
    def final_text(self) -> str:
        return " ".join(self.finals).strip()

    def reset(self):
        self.finals.clear()
        self.interim = ""
        self.finalized_t = None


def stt_url(relay_base: str, model: str, language: str, endpointing_ms: int, key_terms=()) -> str:
    q = [("model", model), ("encoding", "linear16"), ("sample_rate", "16000"), ("channels", "1"),
         ("language", language), ("smart_format", "true"), ("interim_results", "true"),
         ("endpointing", str(endpointing_ms)), ("vad_events", "true")]
    q += [("keyterm", k) for k in key_terms if isinstance(k, str) and k.strip()]
    root = relay_base.replace("https://", "wss://", 1).replace("http://", "ws://", 1).rstrip("/")
    return f"{root}/ws/audio/transcriptions?{urlencode(q)}"


class RelayDeepgram:
    """One Deepgram stream per session, opened at session.start so it is warm."""

    def __init__(self, http: aiohttp.ClientSession, relay_base: str, key_env: str, model: str, language: str,
                 endpointing_ms: int, key_terms=(), on_update=None):
        self.http = http
        self.url = stt_url(relay_base, model, language, endpointing_ms, key_terms)
        self.key_env = key_env
        self.on_update = on_update     # callback(transcript, is_final: bool, from_finalize: bool)
        self.tr = Transcript()
        self.ws = None
        self.reader = None
        self.keeper = None
        self.paused = False
        self.finalized = asyncio.Event()
        self.fin_sent = 0
        self.fin_got = 0
        self.closed = False
        self.error = None

    async def open(self):
        key = os.environ.get(self.key_env, "")
        if not key:
            raise RuntimeError(f"{self.key_env} is not set")
        self.ws = await self.http.ws_connect(self.url, headers={"Authorization": f"Token {key}"},
                                             heartbeat=None, max_msg_size=0, timeout=aiohttp.ClientWSTimeout(ws_close=5))
        del key
        self.reader = asyncio.create_task(self._read())
        self.keeper = asyncio.create_task(self._keepalive())

    async def _read(self):
        try:
            async for m in self.ws:
                if m.type != aiohttp.WSMsgType.TEXT:
                    continue
                j = json.loads(m.data)
                if j.get("type") != "Results":
                    continue
                alt = ((j.get("channel") or {}).get("alternatives") or [{}])[0]
                text = (alt.get("transcript") or "").strip()
                is_final = bool(j.get("is_final"))
                from_fin = bool(j.get("from_finalize"))
                if is_final:
                    if text:
                        self.tr.finals.append(text)
                    self.tr.interim = ""
                else:
                    self.tr.interim = text
                if from_fin:
                    self.fin_got += 1
                    if self.fin_got >= self.fin_sent:   # an older Finalize's answer must not end a newer wait
                        self.tr.finalized_t = time.monotonic()
                        self.finalized.set()
                if self.on_update:
                    self.on_update(self.tr, is_final, from_fin)
        except Exception as e:  # the session reports stt_unavailable
            self.error = repr(e)
            log.warning("[stt] reader stopped: %s", type(e).__name__)
        finally:
            self.closed = True
            self.finalized.set()

    async def _keepalive(self):
        # Deepgram closes a stream after ~10 s without audio; while the mic is paused, KeepAlive every 5 s.
        while not self.closed:
            await asyncio.sleep(5)
            if self.paused and not self.closed:
                await self._send_json({"type": "KeepAlive"})

    async def _send_json(self, obj):
        try:
            await self.ws.send_str(json.dumps(obj))
        except Exception as e:
            self.error = repr(e)

    async def audio(self, pcm: bytes):
        if self.ws is not None and not self.closed and not self.paused:
            try:
                await self.ws.send_bytes(pcm)
            except Exception as e:
                self.error = repr(e)

    async def finalize(self):
        self.finalized.clear()
        self.fin_sent += 1
        await self._send_json({"type": "Finalize"})

    async def close(self):
        if self.ws is not None and not self.closed:
            await self._send_json({"type": "CloseStream"})
            try:
                await asyncio.wait_for(self.reader, 2)
            except Exception:
                pass
            await self.ws.close()
        for t in (self.reader, self.keeper):
            if t:
                t.cancel()


class NoSTT:
    """For tests and typed turns: no audio is transcribed; Finalize answers at once."""

    def __init__(self, *a, **kw):
        self.tr = Transcript()
        self.finalized = asyncio.Event()
        self.paused = False
        self.closed = False
        self.error = None

    async def open(self):
        pass

    async def audio(self, pcm):
        pass

    async def finalize(self):
        self.tr.finalized_t = time.monotonic()
        self.finalized.set()

    async def close(self):
        pass
