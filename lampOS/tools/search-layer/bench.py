"""Measure the search layer: added time with no search, search-turn timings, current-facts answers.

    python bench.py smoke "question"                 one streaming search turn, printed
    python bench.py overhead --pairs 200             direct vs through the layer, no search
    python bench.py facts facts.jsonl --out DIR      each question with and without search

Run it on the machine the layer runs on. Prints no keys; writes answers to --out only.
"""

from __future__ import annotations

import argparse
import asyncio
import json
import os
import random
import statistics
import time
from pathlib import Path

import httpx

# Both from the environment: the model server itself and the layer in front of it.
DIRECT = os.environ["SL_BENCH_DIRECT"]
LAYER = os.environ["SL_BENCH_LAYER"]
MODEL = "qwen/qwen4-35b-a3b"
SYSTEM = "You are a helpful assistant. Answer in one to three short sentences."


def pct(xs: list[float], p: float) -> float:
    xs = sorted(xs)
    if not xs:
        return float("nan")
    k = (len(xs) - 1) * p
    lo, hi = int(k), min(int(k) + 1, len(xs) - 1)
    return xs[lo] + (xs[hi] - xs[lo]) * (k - lo)


async def stream_turn(http: httpx.AsyncClient, base: str, body: dict) -> dict:
    """One streaming request: time to first byte, first content token, end; the text; the tail."""
    t0 = time.perf_counter()
    first_byte = first_token = None
    text: list[str] = []
    tail: dict = {}
    async with http.stream("POST", f"{base}/v1/chat/completions", json=body) as resp:
        resp.raise_for_status()
        async for line in resp.aiter_lines():
            if first_byte is None:
                first_byte = time.perf_counter()
            if not line.startswith("data:"):
                continue
            data = line[5:].strip()
            if data == "[DONE]":
                break
            chunk = json.loads(data)
            if chunk.get("citations"):
                tail = chunk
            for ch in chunk.get("choices") or []:
                piece = (ch.get("delta") or {}).get("content")
                if piece:
                    if first_token is None:
                        first_token = time.perf_counter()
                    text.append(piece)
    end = time.perf_counter()
    ms = lambda t: round((t - t0) * 1000, 2) if t else None  # noqa: E731
    return {"ttfb_ms": ms(first_byte), "ttft_ms": ms(first_token), "total_ms": ms(end),
            "text": "".join(text), "citations": tail.get("citations") or []}


def body_for(question: str, search: bool, max_tokens: int = 400) -> dict:
    body = {
        "model": MODEL, "stream": True, "max_tokens": max_tokens, "temperature": 0,
        "messages": [{"role": "system", "content": SYSTEM}, {"role": "user", "content": question}],
        "chat_template_kwargs": {"enable_thinking": False},
    }
    if search:
        body["web_search"] = {"note": True}  # the bench has its own system message
    return body


async def smoke(question: str) -> None:
    async with httpx.AsyncClient(timeout=120) as http:
        r = await stream_turn(http, LAYER, body_for(question, True))
    print(json.dumps(r, ensure_ascii=False, indent=1))


async def overhead(pairs: int, out: Path | None) -> None:
    """Paired requests, order shuffled per pair; max_tokens 1 so the model's share is small."""
    body = body_for("Say OK.", False, max_tokens=1)
    rows = []
    async with httpx.AsyncClient(timeout=60, limits=httpx.Limits(max_keepalive_connections=4)) as http:
        for base in (DIRECT, LAYER):  # warm both connections
            await stream_turn(http, base, body)
        for i in range(pairs):
            order = [DIRECT, LAYER]
            random.shuffle(order)
            got = {}
            for base in order:
                got[base] = await stream_turn(http, base, body)
            rows.append({"pair": i, "direct": got[DIRECT], "layer": got[LAYER]})
    summary = {}
    for key in ("ttfb_ms", "total_ms"):
        d = [r["direct"][key] for r in rows]
        lay = [r["layer"][key] for r in rows]
        diff = [b - a for a, b in zip(d, lay)]
        summary[key] = {
            "direct_p50": round(pct(d, .5), 2), "direct_p95": round(pct(d, .95), 2),
            "layer_p50": round(pct(lay, .5), 2), "layer_p95": round(pct(lay, .95), 2),
            "diff_p50": round(pct(diff, .5), 2), "diff_mean": round(statistics.fmean(diff), 2),
            "diff_p95": round(pct(diff, .95), 2),
        }
    print(json.dumps({"pairs": pairs, **summary}, indent=1))
    if out:
        out.write_text("\n".join(json.dumps(r) for r in rows) + "\n")


async def facts(path: Path, out: Path) -> None:
    out.mkdir(parents=True, exist_ok=True)
    questions = [json.loads(line) for line in path.read_text().splitlines() if line.strip()]
    results = []
    async with httpx.AsyncClient(timeout=180) as http:
        for q in questions:
            row = {"id": q["id"], "question": q["question"], "reference": q["reference"]}
            for mode in ("no_search", "search"):
                r = await stream_turn(http, LAYER, body_for(q["question"], mode == "search"))
                row[mode] = {k: r[k] for k in ("ttft_ms", "total_ms", "text")}
                row[mode]["citations"] = [c["url"] for c in r["citations"] if c.get("cited")]
            results.append(row)
            print(q["id"], row["no_search"]["total_ms"], row["search"]["total_ms"], flush=True)
    (out / "answers.jsonl").write_text("\n".join(json.dumps(r, ensure_ascii=False) for r in results) + "\n")


def main() -> None:
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("smoke")
    s.add_argument("question")
    o = sub.add_parser("overhead")
    o.add_argument("--pairs", type=int, default=200)
    o.add_argument("--out", type=Path)
    f = sub.add_parser("facts")
    f.add_argument("path", type=Path)
    f.add_argument("--out", type=Path, required=True)
    a = ap.parse_args()
    if a.cmd == "smoke":
        asyncio.run(smoke(a.question))
    elif a.cmd == "overhead":
        asyncio.run(overhead(a.pairs, a.out))
    else:
        asyncio.run(facts(a.path, a.out))


if __name__ == "__main__":
    main()
