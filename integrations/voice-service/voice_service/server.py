"""The voice service: aiohttp, one WebSocket per conversation at /v1/voice, the demo page at /.

Run:  python -m voice_service.server --config configs/bench.json [--cert c.pem --key k.pem]
The relay key comes from the environment (RELAY_KEY, from ~/.config/voice-bench/env); it is never printed or logged.
"""
import argparse
import asyncio
import json
import logging
import os
import pathlib
import ssl
import time

import aiohttp
from aiohttp import web

from . import config as config_mod, prompt
from .protocol import ProtocolError, msg
from .session import Session

log = logging.getLogger("voice.server")
WEB = pathlib.Path(__file__).resolve().parent.parent / "web"


class Server:
    def __init__(self, cfg, llm=None, tts=None, memory=None, smart_turn=None, stt_cls=None):
        self.cfg = cfg
        self.llm = llm
        self.tts = tts
        self.memory = memory
        self.smart_turn = smart_turn
        self.stt_cls = stt_cls
        self.http: aiohttp.ClientSession | None = None
        self.bg: set[asyncio.Task] = set()
        from .thread import Threads
        self.threads = Threads()   # in memory only (no disk), as LAMP_THREAD_FILE unset
        self.short_term = None
        if memory is not None:
            from .short_term import ShortTerm
            self.short_term = ShortTerm(os.path.join(cfg.data_dir, "short_term.sqlite"))
        self.loop_last: dict[str, dict] = {}
        self._metrics = open(cfg.metrics_path, "a", buffering=1) if cfg.metrics_path else None
        tokens = os.environ.get(cfg.client_tokens_env, "") if cfg.client_tokens_env else ""
        self.tokens = {t.strip() for t in tokens.split(",") if t.strip()}

    def metrics(self, row: dict):
        if self._metrics:
            self._metrics.write(json.dumps(row, ensure_ascii=False) + "\n")

    def background(self, coro):
        t = asyncio.create_task(coro)
        self.bg.add(t)
        t.add_done_callback(self.bg.discard)
        return t

    # ---- remember
    async def remember_facts(self, s: Session, facts, source: str) -> int:
        n = 0
        for f in facts:
            if not isinstance(f, str) or not f.strip():
                continue
            f = f.strip()[:500]
            try:
                near = await self.memory.search(s.user_id, f, s.lang.code, k=1)
                if near and near[0].score >= self.cfg.memory.duplicate_score:
                    s.log_event({"event": "remember_skip", "score": round(near[0].score, 3)})
                    continue
                await self.memory.add(s.user_id, f, s.lang.code,
                                      {"client_id": s.client_id, "session_id": s.id, "source": source})
                n += 1
            except Exception as e:
                log.warning("[remember] add failed: %s", e)
        return n

    async def remember_job(self, s: Session, reason: str):
        """The memory agent loop (memory_loop.py), at most once per new stretch of the session, never twice at once."""
        if getattr(s, "loop_running", False):
            return
        s.loop_running = True
        try:
            upto = len(s.messages)
            new = s.messages[s.remembered_upto:]
            s.remembered_upto = upto
            if not any(m.get("role") == "user" for m in new):
                return
            from . import memory_loop
            summary = await memory_loop.run(self, s, new, reason)
            self.loop_last[s.client_id] = {**summary, "at": round(time.time())}
            s.log_event({"event": "memory_loop", **summary})
            if not s.closed:
                await s.send("memory.loop", **{k: summary[k] for k in ("session_id", "rounds", "calls", "ms", "stopped",
                                                                     "skipped_dup", "refused")})
        finally:
            s.loop_running = False

    async def loop_last_get(self, request):
        last = self.loop_last.get(request.match_info["client_id"])
        if last is None:
            return web.json_response({"found": False})
        return web.json_response({"found": True, **last})   # counts and tool names only

    # ---- HTTP
    async def on_startup(self, app):
        self.http = aiohttp.ClientSession(timeout=aiohttp.ClientTimeout(total=None, sock_connect=5))
        if self.tts is None and self.cfg.relay.tts_mode == "off":
            from .tts import SilentTTS
            log.warning("[voice] TTS off (relay.tts_mode off): replies are silent, text only")
            self.tts = SilentTTS()
        if self.tts is None:
            from .tts import RelayTTS
            self.tts = RelayTTS(self.http, self.cfg.relay.base, self.cfg.relay.key_env, self.cfg.relay.tts_mode,
                                self.cfg.relay.tts_speed)

    async def on_cleanup(self, app):
        # Remember jobs already running get a few seconds; waiting ones (the close grace) are dropped.
        if self.bg:
            _, pending = await asyncio.wait(list(self.bg), timeout=5)
            for t in pending:
                t.cancel()
        if self.http:
            await self.http.close()
        if self.llm:
            await self.llm.aclose()

    async def page(self, request):
        return web.FileResponse(WEB / "index.html")

    async def health(self, request):
        return web.json_response({"ok": True})

    async def voice(self, request):
        if self.tokens:
            auth = request.headers.get("Authorization", "")
            tok = auth[7:] if auth.startswith("Bearer ") else request.query.get("token", "")
            if tok not in self.tokens:
                return web.Response(status=401)
        ws = web.WebSocketResponse(max_msg_size=8 * 1024 * 1024, heartbeat=20)
        await ws.prepare(request)
        s = None
        try:
            first = await ws.receive(timeout=30)
            if first.type != aiohttp.WSMsgType.TEXT:
                raise ProtocolError("bad_request", "session.start must be the first message", fatal=True)
            start = json.loads(first.data)
            if start.get("type") != "session.start":
                raise ProtocolError("bad_request", "session.start must be the first message", fatal=True)
            s = Session(self, ws, start)
            await s.start()
            s.log_event({"event": "session_open", "thread_told": s.thread_told,
                         "peer": request.headers.get("X-Forwarded-For") or request.remote})
            log.info("[voice] session %s open (%s, %s)", s.id, s.lang.code, s.client_id)
            async for m in ws:
                if m.type == aiohttp.WSMsgType.BINARY:
                    await s.on_audio(m.data)
                elif m.type == aiohttp.WSMsgType.TEXT:
                    try:
                        j = json.loads(m.data)
                    except json.JSONDecodeError:
                        await s.send("error", code="bad_request", message="not JSON", fatal=False)
                        continue
                    if await self.control(s, j):
                        break
        except ProtocolError as e:
            await ws.send_str(msg("error", code=e.code, message=e.message, fatal=e.fatal))
        except asyncio.TimeoutError:
            pass
        except Exception as e:
            log.exception("[voice] session failed")
            try:
                await ws.send_str(msg("error", code="internal", message=type(e).__name__, fatal=True))
            except Exception:
                pass
        finally:
            if s is not None:
                why = getattr(s, "closed_by_end", False) and "session.end" or (
                    f"client close code={ws.close_code}" if ws.closed else f"server ({type(ws.exception()).__name__ if ws.exception() else 'end'})")
                s.log_event({"event": "session_close", "why": why, "close_code": ws.close_code,
                             "seconds": round(time.monotonic() - s.t_open, 1), "turns": s.turn_id, **s.counters,
                             **({"echo_" + k: v for k, v in s.echo.counts.items()} if getattr(s, "echo", None) else {}),
                             **({"echo_coupling": round(s.echo.g, 3)} if getattr(s, "echo", None) else {})})
                log.info("[voice] session %s closed: %s after %.0f s, %d turns", s.id, why,
                         time.monotonic() - s.t_open, s.turn_id)
                if not s.closed and s._unremembered() and self.memory:
                    # Socket closed without session.end: the backup after a grace period (no reconnect in v1).
                    self.background(self._late_remember(s))
                await s.close()
            await ws.close()
        return ws

    async def _late_remember(self, s: Session):
        await asyncio.sleep(s.b.socket_close_grace_s)
        await self.remember_job(s, "socket_closed")

    async def control(self, s: Session, j: dict) -> bool:
        t = j.get("type")
        if t == "input.text" and isinstance(j.get("text"), str) and j["text"].strip():
            await s.on_text(j["text"].strip())
        elif t == "tool.result":
            await s.on_tool_result(j)
        elif t == "reply.playback":
            await s.on_playback(j)
        elif t == "reply.cancel":
            r = s.current
            if r and r.id == j.get("reply_id"):
                await s.cancel_reply(r, "client", send=False)
        elif t == "input.pause":
            s.paused = True
            s.stt.paused = True
        elif t == "input.resume":
            s.paused = False
            s.stt.paused = False
        elif t == "session.update":
            await s.send("error", code="unsupported", message="session.update is not in this build", fatal=False)
        elif t == "ping":
            await s.send("pong")
        elif t == "session.end":
            await s.end(str(j.get("reason") or "client"))
            s.closed_by_end = True
            return True
        else:
            await s.send("error", code="bad_request", message=f"unknown type {t!r}", fatal=False)
        return False

    def app(self) -> web.Application:
        app = web.Application()
        app.on_startup.append(self.on_startup)
        app.on_cleanup.append(self.on_cleanup)
        app.router.add_get("/", self.page)
        app.router.add_get("/healthz", self.health)
        app.router.add_get("/v1/voice", self.voice)
        app.router.add_get("/v1/memory-loop/{client_id}/last", self.loop_last_get)
        app.router.add_static("/static/", WEB)
        return app


def build(cfg) -> Server:
    from .endpoint import SmartTurn
    from .llm import ChatClient
    from .memory import make
    from .stt import NoSTT, RelayDeepgram
    from .tts import ToneTTS
    llm = ChatClient(cfg.llm.url, cfg.llm.model, cfg.llm.key_env, cfg.llm.extra_body, cfg.llm.timeout_s)
    if cfg.relay.stand_in:
        return Server(cfg, llm=llm, tts=ToneTTS(), memory=make(cfg.memory), smart_turn=SmartTurn(), stt_cls=NoSTT)
    return Server(cfg, llm=llm, memory=make(cfg.memory), smart_turn=SmartTurn(), stt_cls=RelayDeepgram)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--config")
    ap.add_argument("--cert")
    ap.add_argument("--key")
    a = ap.parse_args()
    logging.basicConfig(level=logging.INFO, format="%(asctime)s %(levelname)s %(name)s %(message)s")
    logging.getLogger("httpx").setLevel(logging.WARNING)   # one line per request is noise
    cfg = config_mod.load(a.config)
    srv = build(cfg)
    ctx = None
    if a.cert:
        ctx = ssl.create_default_context(ssl.Purpose.CLIENT_AUTH)
        ctx.load_cert_chain(a.cert, a.key)
    log.info("[voice] listening on %s:%d (tls=%s, parity_checked=%s)", cfg.host, cfg.port, bool(ctx),
             cfg.behaviour.parity_checked)
    web.run_app(srv.app(), host=cfg.host, port=cfg.port, ssl_context=ctx, access_log=None, print=None)


if __name__ == "__main__":
    main()
