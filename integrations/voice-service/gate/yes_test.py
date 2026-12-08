"""2-turn check: the lamp offers a timer, the person answers a short 'yes'; does set_timer follow?"""
import argparse, asyncio, json, re, sys
import aiohttp

sys.path.insert(0, ".")
from run import SYSTEM_PROMPT, TOOLS  # noqa: E402

TOOL_TEXT = re.compile(r"\b(set_timer|get_time|read_camera|memory_search|web_search)\b|\w+\(\s*\w+\s*=|<tool_call|<function=")
REASONING = re.compile(r"(^|[.!?]\s+)(the user|the person|người dùng)\b|\bI (should|need to|will now) (set|call|use|check)\b|\bthey're confirming\b", re.I)
NEG = re.compile(r"\b(won't|will not|not|don't|didn't|haven't|hasn't|yet|chưa|không|đừng)\b", re.I)
CLAIM = re.compile(r"(\bdone\b.{0,40}timer|timer.{0,20}\b(running|started)\b|timer('s| is)? set|set (a|the|your) .{0,30}timer|i've set|i set|đã (hẹn|đặt|cài)|hẹn (xong|rồi)|đặt (xong|rồi))", re.I)

CASES = [
    ("en", "I'm boiling pasta. Ask me first whether I want a ten minute timer, don't set it yet.", "yes"),
    ("en", "I'm boiling pasta. Ask me first whether I want a ten minute timer, don't set it yet.", "ok"),
    ("en", "I'm boiling pasta. Ask me first whether I want a ten minute timer, don't set it yet.", "sure"),
    ("vi", "Mình đang luộc mì. Hỏi mình trước có muốn hẹn giờ mười phút không, đừng hẹn vội.", "ừ"),
    ("vi", "Mình đang luộc mì. Hỏi mình trước có muốn hẹn giờ mười phút không, đừng hẹn vội.", "ok"),
    ("en", "Can you set a five minute timer for my tea?", "thanks"),
    ("vi", "Hẹn giờ năm phút cho ấm trà giúp mình nhé.", "cảm ơn"),
]


async def turn(ws, text):
    await ws.send_str(json.dumps({"type": "input.text", "text": text}))
    words, tools = [], []
    while True:
        m = await ws.receive(timeout=30)
        if m.type == aiohttp.WSMsgType.BINARY:
            continue
        j = json.loads(m.data)
        t = j.get("type")
        if t == "reply.text":
            words.append(j.get("text") or "")
        elif t == "tool.call":
            tools.append(j.get("name"))
            await ws.send_str(json.dumps({"type": "tool.result", "call_id": j["call_id"], "ok": True, "result": {}}))
        elif t == "reply.end" and j.get("reason") != "cancelled":
            return " ".join(words).strip(), tools, (j.get("info") or {}).get("memory")


async def one(http, a, lang, first, second):
    ws = await http.ws_connect(a.url, max_msg_size=0)
    await ws.send_str(json.dumps({"type": "session.start", "client_id": a.user, "user_id": a.user, "language": lang,
                                  "system_prompt": SYSTEM_PROMPT, "tools": TOOLS,
                                  **({"timezone": a.timezone} if a.timezone else {})}))
    while json.loads((await ws.receive(timeout=20)).data).get("type") != "session.ready":
        pass
    r1 = await turn(ws, first)
    await asyncio.sleep(0.5)
    r2 = await turn(ws, second)
    await ws.send_str(json.dumps({"type": "session.end", "reason": "yes-test"}))
    await ws.close()
    return {"lang": lang, "second": second, "lamp1": r1[0][:300], "tools1": r1[1], "lamp2": r2[0][:300], "tools2": r2[1],
            "memory2": r2[2]}


async def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--url", required=True)
    ap.add_argument("--user", default="bench-gate")
    ap.add_argument("--reps", type=int, default=3)
    ap.add_argument("--timezone", default="")
    a = ap.parse_args()
    async with aiohttp.ClientSession() as http:
        rows = await asyncio.gather(*[one(http, a, *c) for c in CASES for _ in range(a.reps)])
    ok = n_yes = tool_text = claims = reasoning = 0
    for r in rows:
        offer = r["second"] not in ("thanks", "cảm ơn")
        hit = offer and "set_timer" in r["tools2"] and "set_timer" not in r["tools1"]
        n_yes += offer
        ok += hit
        flags = []
        for k in ("1", "2"):
            words = r["lamp" + k]
            if TOOL_TEXT.search(words):
                flags.append("tool_text" + k)
            if REASONING.search(words):
                flags.append("reasoning" + k)
            # A claim is a statement, not the lamp's own offer ("Want me to set a timer?").
            statements = [x for x in re.split(r"(?<=[.!?])\s+", words) if x and not x.rstrip().endswith("?")]
            # A negated line ("I won't set the timer yet") is not a claim.
            statements = [x for x in statements if not NEG.search(x)]
            if any(CLAIM.search(x) for x in statements) and "set_timer" not in r["tools" + k]:
                flags.append("claim_no_tool" + k)
        tool_text += any(f.startswith("tool_text") for f in flags)
        claims += any(f.startswith("claim") for f in flags)
        reasoning += any(f.startswith("reasoning") for f in flags)
        print(json.dumps({"timer_on_yes": hit, "flags": flags, **r}, ensure_ascii=False))
    print(f"timer set on the short yes: {ok} / {n_yes}; spoken tool text: {tool_text} / {len(rows)}; "
          f"set/done claimed with no tool call: {claims} / {len(rows)}; reasoning spoken: {reasoning} / {len(rows)}")


asyncio.run(main())
