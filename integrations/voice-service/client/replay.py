"""WAV replay test client: each turn is one session; its WAV (16 kHz mono PCM16, synthetic voice) is streamed at
real-time pace, framed as the lamp would (20 ms), with silence before and after; tool calls are answered
(calculate/get_time ok; --fail-tool NAME answers ok:false); the audio down is counted and its first frame timed.

Client-side boundary: end of speech = the end of the last WAV frame above the energy threshold, as sent;
first audio = the first binary frame received. The server's own marks (t0 = its speech end) come with reply.end.

  python -m client.replay --url ws://127.0.0.1:18440/v1/voice --inputs DIR --lang en --n 50 --out results/x.jsonl
"""
import argparse
import asyncio
import json
import os
import time
import wave

import aiohttp
import numpy as np

FRAME = 640  # 20 ms at 16 kHz PCM16

SYSTEM_PROMPT = ("You are Lamp, a friendly desk lamp that talks with the person in front of you. You can work out "
                 "sums with calculate, tell the time with get_time and start timers with set_timer.")
TOOLS = [
    {"type": "function", "x-wait_result": True, "timeout_s": 5, "function": {
        "name": "calculate", "description": "Work out an arithmetic expression exactly.",
        "parameters": {"type": "object", "properties": {"expression": {"type": "string"}}, "required": ["expression"]}}},
    {"type": "function", "x-wait_result": True, "timeout_s": 5, "function": {
        "name": "get_time", "description": "The current local date, weekday and time.",
        "parameters": {"type": "object", "properties": {}}}},
    {"type": "function", "function": {
        "name": "set_timer", "description": "Start a timer on the lamp.",
        "parameters": {"type": "object", "properties": {"seconds": {"type": "number"}, "label": {"type": "string"}},
                       "required": ["seconds"]}}},
]


def pct(xs, q):
    xs = sorted(x for x in xs if x is not None)
    if not xs:
        return None
    k = (len(xs) - 1) * q
    lo = int(k)
    hi = min(lo + 1, len(xs) - 1)
    return round(xs[lo] + (xs[hi] - xs[lo]) * (k - lo), 1)


def load_wav(path):
    with wave.open(path) as w:
        assert w.getframerate() == 16000 and w.getnchannels() == 1 and w.getsampwidth() == 2, path
        return w.readframes(w.getnframes())


async def one_turn(http, a, item, pcm):
    frames = [pcm[i:i + FRAME] for i in range(0, len(pcm) - len(pcm) % FRAME, FRAME)]
    rms = [float(np.sqrt(np.mean(np.frombuffer(f, dtype=np.int16).astype(np.float32) ** 2))) for f in frames]
    last_voiced = max((i for i, r in enumerate(rms) if r > a.energy), default=len(frames) - 1)
    quiet = bytes(FRAME)
    row = {"id": item["id"], "lang": a.lang, "question": item["question"], "wav_s": item.get("seconds")}
    user = f"bench-{a.lang}-{item['id']}" if a.memory_users else f"replay-{a.lang}"
    async with http.ws_connect(a.url, max_msg_size=0) as ws:
        await ws.send_str(json.dumps({"type": "session.start", "client_id": f"replay-{a.lang}", "user_id": user,
                                      "language": a.lang, "system_prompt": SYSTEM_PROMPT, "tools": TOOLS,
                                      "key_terms": ["Lamp"]}))
        ready = json.loads((await ws.receive(timeout=20)).data)
        if ready.get("type") != "session.ready":
            row["error"] = ready
            return row
        await asyncio.sleep(a.settle_s)   # the server warms the prefix at session open
        t_speech_end = None
        state = {"first": None, "end": None, "texts": [], "tools": [], "turn_end": None, "audio_bytes": 0,
                 "reply": None}

        async def sender():
            nonlocal t_speech_end
            loop = asyncio.get_running_loop()
            start = loop.time()
            seq = [quiet] * int(a.lead_s * 50) + frames
            for i, f in enumerate(seq):
                due = start + i * 0.02
                d = due - loop.time()
                if d > 0:
                    await asyncio.sleep(d)
                await ws.send_bytes(f)
                if i == int(a.lead_s * 50) + last_voiced:
                    t_speech_end = time.monotonic()
            i = len(seq)
            while True:   # silence until the reply ends, as a mic would send
                due = start + i * 0.02
                d = due - loop.time()
                if d > 0:
                    await asyncio.sleep(d)
                await ws.send_bytes(quiet)
                i += 1

        send_task = asyncio.create_task(sender())
        try:
            deadline = time.monotonic() + a.turn_timeout_s
            while True:
                m = await ws.receive(timeout=max(0.1, deadline - time.monotonic()))
                if m.type == aiohttp.WSMsgType.BINARY:
                    if state["first"] is None:
                        state["first"] = time.monotonic()
                        rid = int.from_bytes(m.data[:4], "little")
                        await ws.send_str(json.dumps({"type": "reply.playback", "reply_id": rid, "event": "started",
                                                      "played_ms": 0}))
                    state["audio_bytes"] += len(m.data) - 8
                    continue
                if m.type != aiohttp.WSMsgType.TEXT:
                    row["error"] = f"socket {m.type}"
                    break
                j = json.loads(m.data)
                t = j["type"]
                if t == "turn.end":
                    state["turn_end"] = j
                elif t == "reply.text":
                    state["texts"].append(j["text"])
                elif t == "tool.call":
                    state["tools"].append(j["name"])
                    ok = j["name"] != a.fail_tool
                    res = {"value": 0} if j["name"] == "calculate" else (
                        {"time": "Monday 7 December 2026, 18:20", "tz": "Asia/Ho_Chi_Minh"} if j["name"] == "get_time"
                        else {"started": True})
                    await ws.send_str(json.dumps({"type": "tool.result", "call_id": j["call_id"], "ok": ok,
                                                  "result": res if ok else None, "error": None if ok else "bench failure"}))
                elif t == "reply.end" and j.get("reason") == "cancelled":
                    state.setdefault("cancelled", []).append(j.get("info"))   # e.g. a speculative start restarted
                elif t == "reply.end":
                    state["reply"] = j
                    await ws.send_str(json.dumps({"type": "reply.playback", "reply_id": j["reply_id"], "event": "done",
                                                  "played_ms": round(state["audio_bytes"] / 48)}))
                    break
                elif t == "error":
                    row["error"] = j
                    if j.get("fatal"):
                        break
        except asyncio.TimeoutError:
            row["error"] = "timeout"
        finally:
            send_task.cancel()
        await ws.send_str(json.dumps({"type": "session.end", "reason": "bench"}))
    te = state["turn_end"] or {}
    r = state["reply"] or {}
    row.update({
        "heard": te.get("text"), "p_complete": te.get("p_complete"), "silence_ms": te.get("silence_ms"),
        "client_first_audio_ms": round((state["first"] - t_speech_end) * 1000, 1) if state["first"] and t_speech_end else None,
        "server_marks": r.get("marks"), "server_info": r.get("info"), "reason": r.get("reason"),
        "spoken": " ".join(state["texts"]), "cancelled_replies": state.get("cancelled", []), "tools": state["tools"], "audio_s": round(state["audio_bytes"] / 48000, 2)})
    return row


def summarize(rows):
    ok = [r for r in rows if not r.get("error") and r.get("server_marks")]
    m = lambda k: [r["server_marks"].get(k) for r in ok]
    diff = lambda a_, b_: [(r["server_marks"][a_] - r["server_marks"][b_]) if a_ in r["server_marks"] and b_ in r["server_marks"] else None for r in ok]
    stages = {
        "client: end of speech -> first audio": [r["client_first_audio_ms"] for r in ok],
        "server: speech end -> first audio sent": m("first_audio_sent"),
        "server: speech end -> commit": m("commit"),
        "server: speech end -> Smart Turn verdict": m("judged"),
        "server: speech end -> STT final": m("stt_final"),
        "server: model request -> first token": diff("llm_first_token", "llm_request"),
        "server: first token -> first clause": diff("first_clause", "llm_first_token"),
        "server: TTS request -> first audio": diff("tts_first_audio", "tts_request"),
        "server: TTS request -> response headers": diff("tts_headers", "tts_request"),
        "server: speech end -> model request": m("llm_request"),
    }
    s = {"n": len(rows), "ok": len(ok), "errors": len(rows) - len(ok)}
    for k, xs in stages.items():
        xs = [x for x in xs if x is not None]
        s[k] = {"n": len(xs), "p50": pct(xs, .5), "p95": pct(xs, .95)}
    infos = [r.get("server_info") or {} for r in ok]
    s["speculative_starts_used"] = sum(1 for i in infos if i.get("speculative"))
    s["restarts_from_final"] = sum(1 for i in infos if i.get("restarted"))
    s["why"] = {w: sum(1 for i in infos if i.get("why") == w) for w in sorted({i.get("why") for i in infos if i.get("why")})}
    s["wait_cues"] = sum(1 for i in infos if i.get("wait_cue"))
    s["tool_turns"] = sum(1 for r in ok if r["tools"])
    s["memory"] = {k: sum(1 for i in infos if i.get("memory") == k) for k in ("prefetched", "searched", "timeout")}
    s["finalize_ms"] = {"p50": pct([i.get("finalize_ms") for i in infos], .5), "p95": pct([i.get("finalize_ms") for i in infos], .95)}
    s["empty_answers"] = sum(1 for i in infos if i.get("empty_answer"))
    return s


async def main(a):
    items = [json.loads(l) for l in open(os.path.join(a.inputs, "index.jsonl"))][: a.n]
    rows = []
    out = open(a.out, "w")
    async with aiohttp.ClientSession() as http:
        for it in items:
            pcm = load_wav(os.path.join(a.inputs, it["id"] + ".wav"))
            r = await one_turn(http, a, it, pcm)
            rows.append(r)
            out.write(json.dumps(r, ensure_ascii=False) + "\n")
            out.flush()
            print(it["id"], r.get("client_first_audio_ms"), (r.get("server_marks") or {}).get("first_audio_sent"),
                  "|", (r.get("heard") or "")[:50], "->", r.get("spoken", "")[:60], r.get("error") or "", flush=True)
            await asyncio.sleep(a.spacing_s)
    s = summarize(rows)
    print("SUMMARY " + json.dumps(s, ensure_ascii=False), flush=True)
    with open(a.out.replace(".jsonl", ".summary.json"), "w") as f:
        json.dump(s, f, indent=1, ensure_ascii=False)


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--url", default="ws://127.0.0.1:18440/v1/voice")
    ap.add_argument("--inputs", required=True)
    ap.add_argument("--lang", default="en")
    ap.add_argument("--n", type=int, default=50)
    ap.add_argument("--out", required=True)
    ap.add_argument("--energy", type=float, default=300.0)
    ap.add_argument("--lead-s", type=float, default=0.3)
    ap.add_argument("--settle-s", type=float, default=0.5)
    ap.add_argument("--spacing-s", type=float, default=1.0)
    ap.add_argument("--turn-timeout-s", type=float, default=25.0)
    ap.add_argument("--fail-tool", default="")
    ap.add_argument("--memory-users", action="store_true", help="user_id per task (seed them with client/seed.py)")
    asyncio.run(main(ap.parse_args()))
