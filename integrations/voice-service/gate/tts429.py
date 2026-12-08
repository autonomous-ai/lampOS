"""Typed turns against a copy whose TTS answers 429: does every reply's text arrive, with tts_failed once per reply?"""
import argparse, asyncio, json
import sys
import aiohttp

sys.path.insert(0, ".")
from run import SYSTEM_PROMPT, TOOLS  # noqa: E402

QS = [("en", "what time is it?"), ("en", "Who's my produce supplier and when does he deliver?"),
      ("en", "Can you tell me a bit about the marketing meeting today?"), ("en", "hi"), ("en", "thanks"),
      ("vi", "mấy giờ rồi?"), ("vi", "hôm nay là ngày mấy?"), ("vi", "Bao về Saigon ngày nào?"), ("vi", "chào em"),
      ("vi", "cảm ơn")]


async def one(http, a, lang, q):
    ws = await http.ws_connect(a.url, max_msg_size=0)
    await ws.send_str(json.dumps({"type": "session.start", "client_id": a.user, "user_id": a.user, "language": lang,
                                  "system_prompt": SYSTEM_PROMPT, "tools": TOOLS, "timezone": "Asia/Ho_Chi_Minh"}))
    while True:
        m = await ws.receive(timeout=20)
        if m.type != aiohttp.WSMsgType.TEXT:
            raise RuntimeError(f"session start: {m.type} {m.data!r} {m.extra!r}")
        if json.loads(m.data).get("type") in ("session.started", "session.ready", "ready"):
            break
    await ws.send_str(json.dumps({"type": "input.text", "text": q}))
    words, errs, audio, end = [], [], 0, None
    try:
        while True:
            m = await ws.receive(timeout=60)
            if m.type == aiohttp.WSMsgType.BINARY:
                audio += len(m.data)
                continue
            if m.type != aiohttp.WSMsgType.TEXT:
                break
            j = json.loads(m.data)
            t = j.get("type")
            if t == "reply.text":
                words.append(j.get("text") or "")
            elif t == "error":
                errs.append((j.get("code"), j.get("fatal")))
            elif t == "tool.call":
                await ws.send_str(json.dumps({"type": "tool.result", "call_id": j["call_id"], "ok": False,
                                              "error": "not available in this test"}))
            elif t == "reply.end" and j.get("reason") != "cancelled":
                end = j
                break
    except asyncio.TimeoutError:
        end = {"reason": "client timeout"}
    await ws.send_str(json.dumps({"type": "session.end", "reason": "tts429"}))
    await ws.close()
    info = (end or {}).get("info") or {}
    return {"lang": lang, "q": q, "answer": " ".join(words).strip(), "errors": errs, "audio_bytes": audio,
            "reason": (end or {}).get("reason"), "tts_error": info.get("tts_error")}


async def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--url", required=True)
    ap.add_argument("--user", default="bench-gate")
    a = ap.parse_args()
    async with aiohttp.ClientSession() as http:
        rows = [await one(http, a, lang, q) for lang, q in QS]
    for r in rows:
        print(json.dumps(r, ensure_ascii=False))
    ok = sum(bool(r["answer"]) and r["reason"] == "done" for r in rows)
    once = sum([c for c, _ in r["errors"]].count("tts_failed") == 1 for r in rows)
    fatal = sum(any(f for _, f in r["errors"]) for r in rows)
    print(f"text arrived and reply done: {ok}/{len(rows)}; tts_failed exactly once: {once}/{len(rows)}; "
          f"fatal errors: {fatal}; audio bytes: {sum(r['audio_bytes'] for r in rows)}")


asyncio.run(main())
