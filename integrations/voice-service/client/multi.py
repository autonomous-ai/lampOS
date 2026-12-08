"""Several turns in ONE session, as a person at the demo page: room noise mixed into every frame (silence included),
the reply 'played' for its real length before the next turn, reply.playback done sent or not (--no-done).

  python -m client.multi --inputs DIR --lang en --turns 3 --sessions 5 --noise-dbfs -45 --out results/m.jsonl
"""
import argparse
import asyncio
import json
import os
import time

import aiohttp
import numpy as np

from client.replay import FRAME, SYSTEM_PROMPT, TOOLS, load_wav, pct


def noisy(frame: bytes, rng, dbfs: float | None) -> bytes:
    if dbfs is None:
        return frame
    x = np.frombuffer(frame, dtype=np.int16).astype(np.float32)
    # Pink-ish room noise: white noise through a one-pole low-pass, scaled to the RMS level asked.
    w = rng.standard_normal(len(x)).astype(np.float32)
    w = np.convolve(w, [0.5, 0.3, 0.2], mode="same")
    w *= (32768 * 10 ** (dbfs / 20)) / (np.sqrt(np.mean(w * w)) + 1e-9)
    return np.clip(x + w, -32768, 32767).astype(np.int16).tobytes()


async def session(http, a, items, rng, si):
    rows = []
    quiet = bytes(FRAME)
    async with http.ws_connect(a.url, max_msg_size=0) as ws:
        await ws.send_str(json.dumps({"type": "session.start", "client_id": f"multi-{a.lang}", "language": a.lang,
                                      "user_id": f"multi-{a.lang}", "system_prompt": SYSTEM_PROMPT, "tools": TOOLS}))
        assert json.loads((await ws.receive(timeout=20)).data)["type"] == "session.ready"
        q: asyncio.Queue = asyncio.Queue()   # frames to send; the sender adds noise and keeps real time
        marks = {}

        async def sender():
            loop = asyncio.get_running_loop()
            start, i = loop.time(), 0
            while True:
                f = q.get_nowait() if not q.empty() else quiet
                d = start + i * 0.02 - loop.time()
                if d > 0:
                    await asyncio.sleep(d)
                await ws.send_bytes(noisy(f[0] if isinstance(f, tuple) else f, rng, a.noise_dbfs))
                if isinstance(f, tuple) and f[1] == "speech_end":
                    marks["speech_end"] = time.monotonic()
                i += 1

        st = asyncio.create_task(sender())
        try:
            for k, it in enumerate(items):
                pcm = load_wav(os.path.join(a.inputs, it["id"] + ".wav"))
                frames = [pcm[i:i + FRAME] for i in range(0, len(pcm) - len(pcm) % FRAME, FRAME)]
                rms = [float(np.sqrt(np.mean(np.frombuffer(f, dtype=np.int16).astype(np.float32) ** 2))) for f in frames]
                last = max((i for i, r in enumerate(rms) if r > 300), default=len(frames) - 1)
                marks.clear()
                for i, f in enumerate(frames):
                    q.put_nowait((f, "speech_end") if i == last else f)
                row = {"session": si, "turn": k, "id": it["id"], "question": it["question"]}
                first = None
                audio = 0
                t_dead = time.monotonic() + a.turn_timeout_s + len(frames) * 0.02
                try:
                    while True:
                        m = await ws.receive(timeout=max(0.1, t_dead - time.monotonic()))
                        if m.type == aiohttp.WSMsgType.BINARY:
                            first = first or time.monotonic()
                            audio += len(m.data) - 8
                            continue
                        j = json.loads(m.data)
                        if j["type"] == "turn.end":
                            row["heard"] = j["text"]
                            row["p"] = j["p_complete"]
                        elif j["type"] == "tool.call":
                            await ws.send_str(json.dumps({"type": "tool.result", "call_id": j["call_id"], "ok": True,
                                                          "result": {"value": 0}}))
                        elif j["type"] == "reply.end" and j.get("reason") != "cancelled":
                            row["marks"] = j["marks"]
                            row["info"] = j.get("info")
                            rid = j["reply_id"]
                            break
                        elif j["type"] == "reply.cancel":
                            row.setdefault("cancels", []).append(j.get("reason"))
                except asyncio.TimeoutError:
                    row["error"] = "no reply (turn did not end?)"
                    rows.append(row)
                    print(json.dumps(row, ensure_ascii=False), flush=True)
                    continue
                row["client_first_audio_ms"] = round((first - marks["speech_end"]) * 1000, 1) if first and "speech_end" in marks else None
                row["audio_s"] = round(audio / 48000, 2)
                # The page plays the reply for its length (noise keeps coming), then maybe says done.
                await asyncio.sleep(max(0.0, (first or time.monotonic()) + audio / 48000 - time.monotonic()) + 0.2)
                if not a.no_done:
                    await ws.send_str(json.dumps({"type": "reply.playback", "reply_id": rid, "event": "done",
                                                  "played_ms": round(audio / 48)}))
                await asyncio.sleep(a.gap_s)
                rows.append(row)
                print(json.dumps({k2: row.get(k2) for k2 in ("session", "turn", "heard", "client_first_audio_ms", "error", "cancels")}, ensure_ascii=False), flush=True)
        finally:
            st.cancel()
        await ws.send_str(json.dumps({"type": "session.end", "reason": "bench"}))
    return rows


async def main(a):
    items = [json.loads(l) for l in open(os.path.join(a.inputs, "index.jsonl"))]
    rng = np.random.default_rng(7)
    out, rows = open(a.out, "w"), []
    async with aiohttp.ClientSession() as http:
        for si in range(a.sessions):
            chunk = items[si * a.turns:(si + 1) * a.turns]
            rs = await session(http, a, chunk, rng, si)
            for r in rs:
                out.write(json.dumps(r, ensure_ascii=False) + "\n")
            rows += rs
    ok = [r for r in rows if not r.get("error")]
    xs = [r["client_first_audio_ms"] for r in ok if r.get("client_first_audio_ms")]
    s = {"turns": len(rows), "answered": len(ok), "no_reply": len(rows) - len(ok),
         "barge_in_cancels": sum(1 for r in rows for c in r.get("cancels", []) if c == "barge_in"),
         "first_audio_p50": pct(xs, .5), "first_audio_p95": pct(xs, .95), "noise_dbfs": a.noise_dbfs, "done_sent": not a.no_done}
    print("SUMMARY " + json.dumps(s), flush=True)


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--url", default="ws://127.0.0.1:18440/v1/voice")
    ap.add_argument("--inputs", required=True)
    ap.add_argument("--lang", default="en")
    ap.add_argument("--turns", type=int, default=3)
    ap.add_argument("--sessions", type=int, default=3)
    ap.add_argument("--noise-dbfs", type=float, default=None)
    ap.add_argument("--no-done", action="store_true")
    ap.add_argument("--gap-s", type=float, default=1.0)
    ap.add_argument("--turn-timeout-s", type=float, default=15.0)
    ap.add_argument("--out", required=True)
    asyncio.run(main(ap.parse_args()))
