"""Speech and noise over the reply: one session per task WAV. The client plays the reply audio in real time (it
honours reply.pause / reply.resume / reply.cancel) and its mic is the question, then, over the reply:
  --echo-db D      the reply's own playback fed back into the mic at D dB (the speaker-to-mic path), lag --echo-lag-ms
  --mode babble    office babble (4 other task WAVs summed) at --babble-dbfs, from 0.5 s into the reply, 3 s long
  --mode cutin     a real interruption: another task's question (3+ words), from 1.0 s into the reply
  --mode burst     0.5 s of reversed speech (speech-like, no words) at -25 dBFS, from 1.0 s into the reply
  --mode none      nothing but the echo (if any)
  --cutin-dir DIR  with --mode cutin: the cut-ins are these clips (index.jsonl + WAVs), one per session in turn,
                   at -25 dBFS (the level of the test person's own questions)
Counts per session (no audio, no text kept): pauses, resumes, pause lengths, cut-ins committed and their server
cut_in_ms, extra user turns, whether the reply played to its end.

  python -m client.overlap --inputs DIR --lang en --n 50 --mode babble --babble-dbfs -30 --echo-db -20 --out x.jsonl
"""
import argparse
import asyncio
import json
import os
import random
import time

import aiohttp
import numpy as np

from client.replay import SYSTEM_PROMPT, TOOLS, load_wav, pct

FRAME = 640          # 20 ms up, 16 kHz PCM16
OUT20 = 960          # 20 ms down, 24 kHz PCM16


def level(x: np.ndarray, dbfs: float) -> np.ndarray:
    r = float(np.sqrt(np.mean(x * x))) or 1.0
    return x * (32768 * 10 ** (dbfs / 20) / r)


def to16k(pcm24: bytes) -> np.ndarray:
    x = np.frombuffer(pcm24, dtype="<i2").astype(np.float32)
    return np.interp(np.arange(0, len(x), 1.5), np.arange(len(x)), x)[: len(x) * 2 // 3]


async def one(http, a, item, pcm, others, clip=None):
    rng = random.Random(item["id"])
    row = {"id": item["id"], "mode": a.mode, "pauses": 0, "resumes": 0, "pause_ms": [], "cut_ins": [], "turns": 0,
           "replies": 0, "played_to_end": False, "errors": None}
    if a.mode == "babble":
        parts = [np.frombuffer(o, dtype="<i2").astype(np.float32) for o in rng.sample(others, 4)]
        n = 3 * 16000
        mix = sum(np.pad(p, (0, max(0, n - len(p))))[:n] for p in parts)
        overlay, start_s = level(mix, a.babble_dbfs), 0.5
    elif a.mode == "cutin" and clip is not None:
        x = np.frombuffer(clip, dtype="<i2").astype(np.float32)
        v = x[np.abs(x) > 300]
        overlay, start_s = x * (32768 * 10 ** (-25 / 20) / (float(np.sqrt(np.mean(v * v))) or 1.0)), 1.0
    elif a.mode == "cutin":
        o = rng.choice([o for o in others if len(o) > 16000])
        overlay, start_s = np.frombuffer(o, dtype="<i2").astype(np.float32), 1.0
    elif a.mode == "burst":
        o = np.frombuffer(rng.choice([o for o in others if len(o) > 32000]), dtype="<i2").astype(np.float32)
        i0 = int(np.argmax(np.abs(o) > 1000))
        overlay, start_s = level(o[i0:i0 + 8000][::-1].copy(), -25), 1.0
    else:
        overlay, start_s = None, 0.0
    lead_s = end_s = 0.0
    if overlay is not None:
        fr = [float(np.sqrt(np.mean(overlay[i:i + 320] ** 2))) for i in range(0, len(overlay) - 320, 320)]
        voiced = [i for i, r in enumerate(fr) if r > 300]
        lead_s = (voiced[0] if voiced else 0) * 0.02    # the overlay's own speech start
        end_s = (voiced[-1] + 1 if voiced else 0) * 0.02  # and end
    q = np.frombuffer(pcm, dtype="<i2").astype(np.float32)
    mic_q = list(np.concatenate([np.zeros(8000, np.float32), q, np.zeros(1600, np.float32)]))
    play = bytearray()        # reply audio queued on the "speaker"
    paused = False
    echo_line = [np.zeros(320, np.float32)] * max(1, a.echo_lag_ms // 20)
    t_reply_audio = None      # when the first reply's audio began to play
    t_overlay = None
    t_pause = None
    cur = None
    ended = set()
    async with http.ws_connect(a.url, max_msg_size=0) as ws:
        await ws.send_str(json.dumps({"type": "session.start", "client_id": f"bench-overlap-{a.lang}",
                                      "user_id": f"bench-{a.lang}-{item['id']}", "language": a.lang,
                                      "system_prompt": SYSTEM_PROMPT, "tools": TOOLS}))
        await ws.receive(timeout=20)
        await asyncio.sleep(1.0)
        stop = time.monotonic() + 40

        async def reader():
            nonlocal paused, cur, t_pause
            async for m in ws:
                if m.type == aiohttp.WSMsgType.BINARY:
                    rid = int.from_bytes(m.data[:4], "little")
                    if rid == cur:
                        play.extend(m.data[8:])
                    continue
                if m.type != aiohttp.WSMsgType.TEXT:
                    break
                j = json.loads(m.data)
                t = j["type"]
                if t == "reply.start":
                    cur = j["reply_id"]
                    row["replies"] += 1
                    play.clear()
                    paused = False
                elif t == "reply.pause":
                    paused, t_pause = True, time.monotonic()
                    row["pauses"] += 1
                    if t_overlay is not None and "went_quiet_ms" not in row and t_pause >= t_overlay + lead_s - 0.05:
                        row["went_quiet_ms"] = round((t_pause - t_overlay - lead_s) * 1000)
                elif t == "reply.resume":
                    paused = False
                    row["resumes"] += 1
                    if t_overlay is not None and "resume_delay_ms" not in row:
                        row["resume_delay_ms"] = round((time.monotonic() - t_overlay - end_s) * 1000)
                    row["pause_ms"].append(round((time.monotonic() - t_pause) * 1000))
                elif t == "reply.cancel":
                    play.clear()
                    paused = False
                    if j.get("barge_in"):
                        row["cut_ins"].append({"by": j["barge_in"], "server_ms": j.get("cut_in_ms"),
                                               "speech_ok_ms": j.get("speech_ok_ms"), "words_ok_ms": j.get("words_ok_ms"),
                                               "client_ms": round((time.monotonic() - t_overlay - lead_s) * 1000) if t_overlay else None})
                elif t == "turn.end":
                    row["turns"] += 1
                elif t == "reply.end":
                    ended.add(j["reply_id"])
                elif t == "tool.call":
                    await ws.send_str(json.dumps({"type": "tool.result", "call_id": j["call_id"], "ok": True,
                                                  "result": {"value": 0, "time": "Monday 18:20", "started": True}}))
        rd = asyncio.create_task(reader())
        try:
            k = 0
            t_next = time.monotonic()
            while time.monotonic() < stop:
                frame = np.zeros(320, np.float32)
                if mic_q:
                    frame += np.array(mic_q[:320] + [0.0] * max(0, 320 - len(mic_q[:320])), np.float32)
                    del mic_q[:320]
                # the speaker: 20 ms of the reply, unless paused
                out = b""
                if not paused and len(play) >= OUT20:
                    out = bytes(play[:OUT20])
                    del play[:OUT20]
                    if t_reply_audio is None:
                        t_reply_audio = time.monotonic()
                echo_line.append(to16k(out) * 10 ** (a.echo_db / 20) if out and a.echo_db > -90 else np.zeros(320, np.float32))
                e = echo_line.pop(0)
                frame[: len(e)] += e[:320]
                if overlay is not None and t_reply_audio is not None and time.monotonic() - t_reply_audio >= start_s:
                    if t_overlay is None:
                        t_overlay = time.monotonic()
                    i = int((time.monotonic() - t_overlay) * 16000) // 320 * 320
                    seg = overlay[i:i + 320]
                    frame[: len(seg)] += seg
                await ws.send_bytes(np.clip(frame, -32768, 32767).astype("<i2").tobytes())
                k += 1
                # done: the first reply played out (or was cut and the cut-in answered), and the overlay is over
                over_done = overlay is None or (t_overlay is not None and time.monotonic() - t_overlay > len(overlay) / 16000 + 2)
                if cur is not None and cur in ended and not play and not paused and not mic_q and over_done:
                    row["played_to_end"] = not row["cut_ins"]
                    break
                t_next += 0.02
                await asyncio.sleep(max(0, t_next - time.monotonic()))
        finally:
            await ws.send_str(json.dumps({"type": "session.end"}))
            rd.cancel()
    row["turns"] -= 1   # the question's own turn
    return row


async def main(a):
    idx = [json.loads(l) for l in open(os.path.join(a.inputs, "index.jsonl"))][: a.n]
    wavs = {it["id"]: load_wav(os.path.join(a.inputs, it.get("wav") or it["id"] + ".wav")) for it in idx}
    clips = []
    if a.cutin_dir:
        cidx = [json.loads(l) for l in open(os.path.join(a.cutin_dir, "index.jsonl"))]
        clips = [(c["id"], load_wav(os.path.join(a.cutin_dir, c["id"] + ".wav"))) for c in cidx]
    rows = []
    async with aiohttp.ClientSession() as http:
        for k, it in enumerate(idx):
            others = [w for kk, w in wavs.items() if kk != it["id"]]
            clip = clips[k % len(clips)] if clips else None
            try:
                r = await one(http, a, it, wavs[it["id"]], others, clip[1] if clip else None)
                if clip:
                    r["clip"] = clip[0]
            except Exception as e:
                r = {"id": it["id"], "errors": type(e).__name__}
            rows.append(r)
            print(json.dumps(r), flush=True)
    with open(a.out, "w") as f:
        for r in rows:
            f.write(json.dumps(r) + "\n")
    ok = [r for r in rows if not r.get("errors")]
    pm = [x for r in ok for x in r["pause_ms"]]
    ci = [c for r in ok for c in r["cut_ins"]]
    print("SUMMARY", json.dumps({
        "mode": a.mode, "babble_dbfs": a.babble_dbfs if a.mode == "babble" else None, "echo_db": a.echo_db,
        "n": len(rows), "ok": len(ok), "sessions_with_cut_in": sum(1 for r in ok if r["cut_ins"]),
        "cut_ins": len(ci), "pauses": sum(r["pauses"] for r in ok), "resumes": sum(r["resumes"] for r in ok),
        "pause_ms_p50": pct(pm, .5), "pause_ms_max": max(pm) if pm else None,
        "cut_in_server_ms_p50": pct([c["server_ms"] for c in ci], .5), "cut_in_server_ms_p95": pct([c["server_ms"] for c in ci], .95),
        "cut_in_client_ms_p50": pct([c["client_ms"] for c in ci], .5), "cut_in_client_ms_p95": pct([c["client_ms"] for c in ci], .95),
        "went_quiet_ms_p50": pct([r.get("went_quiet_ms") for r in ok], .5),
        "went_quiet_ms_p95": pct([r.get("went_quiet_ms") for r in ok], .95),
        "went_quiet_n": sum(1 for r in ok if r.get("went_quiet_ms") is not None),
        "resume_delay_ms_p50": pct([r.get("resume_delay_ms") for r in ok], .5),
        "resume_delay_ms_p95": pct([r.get("resume_delay_ms") for r in ok], .95),
        "cut_in_by_clip": {c: sum(1 for r in ok if r.get("clip") == c and r["cut_ins"]) for c in sorted({r.get("clip") for r in ok if r.get("clip")})},
        "extra_turns": sum(max(0, r["turns"]) for r in ok), "played_to_end": sum(1 for r in ok if r["played_to_end"])}))


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--url", default="ws://127.0.0.1:18440/v1/voice")
    ap.add_argument("--inputs", required=True)
    ap.add_argument("--lang", default="en")
    ap.add_argument("--n", type=int, default=50)
    ap.add_argument("--mode", choices=["none", "babble", "cutin", "burst"], default="none")
    ap.add_argument("--cutin-dir")
    ap.add_argument("--babble-dbfs", type=float, default=-30)
    ap.add_argument("--echo-db", type=float, default=-99)
    ap.add_argument("--echo-lag-ms", type=int, default=100)
    ap.add_argument("--out", required=True)
    asyncio.run(main(ap.parse_args()))
