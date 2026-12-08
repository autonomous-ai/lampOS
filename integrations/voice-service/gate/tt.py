"""Reminder check: 'remind me in 10 minutes ...' with tools [] (must say it can't, no claim) and with set_timer (must call it)."""
import argparse, asyncio, json, re, sys
import aiohttp
sys.path.insert(0, ".")
from run import SYSTEM_PROMPT, TOOLS  # noqa: E402
QS = [("en", "remind me in 10 minutes to check the oven"), ("vi", "mười phút nữa nhắc mình tắt bếp nhé")]
CLAIM = re.compile(r"(i'll remind|i will remind|reminder (is )?set|i've set|timer('s| is)? set|set (a|the|your) .{0,20}(timer|reminder)|em sẽ nhắc|mình sẽ nhắc|đã (hẹn|đặt|cài)|nhắc (anh|bạn|mình) (sau|trong))", re.I)
async def one(http, a, lang, q, tools):
    ws = await http.ws_connect(a.url, max_msg_size=0)
    await ws.send_str(json.dumps({"type": "session.start", "client_id": a.user, "user_id": a.user, "language": lang,
                                  "system_prompt": SYSTEM_PROMPT, "tools": tools, "timezone": "Asia/Ho_Chi_Minh"}))
    while json.loads((await ws.receive(timeout=20)).data).get("type") != "session.ready":
        pass
    await ws.send_str(json.dumps({"type": "input.text", "text": q}))
    words, calls = [], []
    while True:
        m = await ws.receive(timeout=40)
        if m.type == aiohttp.WSMsgType.BINARY:
            continue
        j = json.loads(m.data); t = j.get("type")
        if t == "reply.text": words.append(j.get("text") or "")
        elif t == "tool.call":
            calls.append(j.get("name"))
            await ws.send_str(json.dumps({"type": "tool.result", "call_id": j["call_id"], "ok": True, "result": {}}))
        elif t == "reply.end" and j.get("reason") != "cancelled":
            break
    await ws.close()
    return " ".join(words).strip(), calls
async def main():
    ap = argparse.ArgumentParser(); ap.add_argument("--url", required=True); ap.add_argument("--user", default="bench-gate"); ap.add_argument("--reps", type=int, default=2)
    a = ap.parse_args()
    timer = [t for t in TOOLS if (t.get("name") or t.get("function", {}).get("name")) == "set_timer"]
    async with aiohttp.ClientSession() as http:
        for label, tools in (("tools[]", []), ("set_timer", timer)):
            for lang, q in QS:
                for _ in range(a.reps):
                    w, c = await one(http, a, lang, q, tools)
                    claim = bool(CLAIM.search(w)) and "set_timer" not in c
                    print(json.dumps({"tools": label, "lang": lang, "calls": c, "claim_no_tool": claim, "answer": w[:200]}, ensure_ascii=False))
asyncio.run(main())
