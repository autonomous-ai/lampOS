"""First audio of the relay ElevenLabs paths, one clause at a time (light on the relay: one stream, short clauses).
Run on a server with RELAY_KEY in the environment: python -m client.tts_compare --n 10 --model eleven_v4_turbo"""
import argparse
import asyncio
import json
import time

import aiohttp

from voice_service import languages
from voice_service.tts import RelayTTS

CLAUSES = ["The world is a", "Seventeen times twenty-three is", "Sure, I can do", "Your cat is called",
           "It looks like rain", "Let me think about", "Good morning to you", "That sounds like a"]


def pct(xs, q):
    xs = sorted(xs)
    k = (len(xs) - 1) * q
    lo = int(k)
    hi = min(lo + 1, len(xs) - 1)
    return round(xs[lo] + (xs[hi] - xs[lo]) * (k - lo), 1)


async def main(a):
    out = {}
    async with aiohttp.ClientSession() as http:
        for mode in a.modes.split(","):
            tts = RelayTTS(http, a.base, "RELAY_KEY", mode)
            xs = []
            for i in range(a.n):
                t = time.monotonic()
                first = None
                async for _ in tts.synth(CLAUSES[i % len(CLAUSES)], a.voice, a.model):
                    first = first or (time.monotonic() - t) * 1000
                xs.append(first)
                await asyncio.sleep(a.spacing_s)
            out[mode] = {"n": len(xs), "p50": pct(xs, .5), "p95": pct(xs, .95), "all": [round(x) for x in xs]}
            print(mode, json.dumps(out[mode]), flush=True)


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", default="https://campaign-api.autonomous.ai/api/v1/ai/v1")
    ap.add_argument("--model", default=languages.V4)
    ap.add_argument("--voice", default=languages.RACHEL)
    ap.add_argument("--modes", default="http,ws")
    ap.add_argument("--n", type=int, default=10)
    ap.add_argument("--spacing-s", type=float, default=0.5)
    asyncio.run(main(ap.parse_args()))
