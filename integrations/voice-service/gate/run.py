"""recall-1k step 2: a read-only test instance of the voice service, and the client that asks the questions.

  serve: runs the service code (a copy, CODE) with its normal config path, patched in this process only:
         no live remember, no memory loop, no mem0 writes, no thread (each question starts with an empty thread).
  ask:   each question as a NEW session of USER via input.text (stand-in instance: no relay STT/TTS),
         the same system prompt and client tools as the demo page; records the answer text, tools, marks.
"""
import argparse
import asyncio
import json
import os
import sys
import time

CODE = os.path.expanduser(os.environ.get("RECALL_CODE", os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")))
SYSTEM_PROMPT = (
    "You are Lamp, a friendly desk lamp that talks with the person in front of you. You can look through your "
    "camera with read_camera when they ask what you see, work out sums with calculate, tell the time with get_time "
    "and start timers with set_timer.")
TOOLS = [
    {"type": "function", "x-wait_result": True, "timeout_s": 5, "function": {
        "name": "read_camera", "description": "Look through your camera now and see what is in front of you.",
        "parameters": {"type": "object", "properties": {}}}},
    {"type": "function", "x-wait_result": True, "timeout_s": 5, "function": {
        "name": "calculate",
        "description": "Work out an arithmetic expression exactly. Supports + - * / ^ ( ) %, sqrt, sin, cos, log, pi.",
        "parameters": {"type": "object", "properties": {"expression": {"type": "string"}}, "required": ["expression"]}}},
    {"type": "function", "x-wait_result": True, "timeout_s": 5, "function": {
        "name": "get_time", "description": "The current local date, weekday and time.",
        "parameters": {"type": "object", "properties": {}}}},
    {"type": "function", "function": {
        "name": "set_timer", "description": "Start a timer on the lamp.",
        "parameters": {"type": "object", "properties": {"seconds": {"type": "number"}, "label": {"type": "string"}},
                       "required": ["seconds"]}}},
]


def serve(a):
    sys.path.insert(0, CODE)
    from voice_service import memory as M, server as S

    async def no_job(self, s, reason):
        return None

    async def no_facts(self, s, facts, source):
        return 0

    async def no_write(self, *args, **kw):
        raise RuntimeError("recall-1k test instance: memory writes are off")

    class NoThreads:
        def told(self, user_id, now=None):
            return None

        def add(self, user_id, person, lamp):
            return {"person": person, "lamp": lamp}

        @staticmethod
        def set_lamp(ex, lamp):
            return None

    S.Server.remember_job = no_job
    S.Server.remember_facts = no_facts
    for name in ("add", "update", "delete", "forget", "drop_collection"):
        if hasattr(M.Mem0Store, name):
            setattr(M.Mem0Store, name, no_write)
    init = S.Server.__init__

    def patched_init(self, *args, **kw):
        init(self, *args, **kw)
        self.threads = NoThreads()

    S.Server.__init__ = patched_init
    sys.argv = ["voice_service.server", "--config", a.config]
    S.main()


async def ask_one(http, a, q, sem, out):
    async with sem:
        row = {"id": q["id"], "q": q["q"], "lang": q["lang"]}
        t0 = time.monotonic()
        try:
            ws = await http.ws_connect(a.url, max_msg_size=0)
        except Exception as e:  # noqa: BLE001
            row["error"] = f"connect {e!r}"[:200]
            out.append(row)
            return
        try:
            await ws.send_str(json.dumps({"type": "session.start", "client_id": a.user, "user_id": a.user,
                                          "language": q["lang"], "system_prompt": SYSTEM_PROMPT, "tools": TOOLS,
                                          "options": {"send_transcripts": True},
                                          **({"timezone": a.timezone} if a.timezone else {})}))
            # Wait for the session to be ready, then ask.
            while True:
                m = await ws.receive(timeout=20)
                j = json.loads(m.data) if m.type == 1 else {}
                if j.get("type") in ("session.started", "session.ready", "ready"):
                    break
                if j.get("type") == "error":
                    raise RuntimeError(f"start error {j.get('code')}")
            t_ask = time.monotonic()
            await ws.send_str(json.dumps({"type": "input.text", "text": q["q"]}))
            texts, first_text = [], None
            dead = t_ask + a.timeout_s
            while True:
                m = await ws.receive(timeout=max(0.1, dead - time.monotonic()))
                if m.type == 2:   # binary: tone audio
                    continue
                if m.type != 1:
                    row["error"] = f"ws {m.type}"
                    break
                j = json.loads(m.data)
                t = j.get("type")
                if t == "reply.text":
                    first_text = first_text or time.monotonic()
                    texts.append(j.get("text") or "")
                elif t == "tool.call":
                    row.setdefault("tools", []).append(j.get("name"))
                    await ws.send_str(json.dumps({"type": "tool.result", "call_id": j["call_id"], "ok": False,
                                                  "error": "not available in this test"}))
                elif t == "reply.end" and j.get("reason") != "cancelled":
                    row["marks"] = j.get("marks")
                    row["info"] = j.get("info")
                    row["reason"] = j.get("reason")
                    # A reply may follow a tool round; one reply.end ends the turn.
                    break
                elif t == "error" and j.get("fatal"):
                    row["error"] = f"fatal {j.get('code')}"
                    break
            row["answer"] = " ".join(texts).strip()
            if first_text:
                row["first_words_ms"] = round((first_text - t_ask) * 1000, 1)
            row["total_ms"] = round((time.monotonic() - t_ask) * 1000, 1)
        except asyncio.TimeoutError:
            row["error"] = "timeout"
        except Exception as e:  # noqa: BLE001
            row["error"] = repr(e)[:200]
        finally:
            try:
                await ws.send_str(json.dumps({"type": "session.end", "reason": "recall-1k"}))
            except Exception:  # noqa: BLE001
                pass
            await ws.close()
        row["wall_ms"] = round((time.monotonic() - t0) * 1000, 1)
        out.append(row)
        if len(out) % 50 == 0:
            print("asked", len(out), flush=True)


async def ask(a):
    import aiohttp
    qs = [json.loads(l) for l in open(a.questions)]
    if a.limit:
        qs = qs[:a.limit]
    out = []
    sem = asyncio.Semaphore(a.parallel)
    async with aiohttp.ClientSession() as http:
        await asyncio.gather(*[ask_one(http, a, q, sem, out) for q in qs])
    with open(a.answers, "w") as f:
        for r in sorted(out, key=lambda r: r["id"]):
            f.write(json.dumps(r, ensure_ascii=False) + "\n")
    print("done", len(out), "errors", sum(1 for r in out if r.get("error")))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["serve", "ask"])
    ap.add_argument("--config", required=True)
    ap.add_argument("--url", default="ws://127.0.0.1:18450/v1/voice")
    ap.add_argument("--user", default="bench-gate")
    ap.add_argument("--questions", default="questions.jsonl")
    ap.add_argument("--answers", default="answers.jsonl")
    ap.add_argument("--parallel", type=int, default=16)
    ap.add_argument("--limit", type=int, default=0)
    ap.add_argument("--timeout-s", type=float, default=40)
    ap.add_argument("--timezone", default=os.environ.get("RECALL_TZ", ""), help="IANA zone sent in session.start")
    a = ap.parse_args()
    if a.cmd == "serve":
        serve(a)
    else:
        asyncio.run(ask(a))


if __name__ == "__main__":
    main()
