"""Per-search latency: Serper alone, SearXNG alone, the race; p50/p95 over the queries, race winners.

    python racebench.py [--out FILE]
"""

from __future__ import annotations

import argparse
import json
import os
import random
import statistics

import httpx

LAYER = os.environ["SL_BENCH_LAYER"]  # the layer's base URL
QUERIES = [
    "weather Hanoi today", "2026 Formula 1 world champion", "Ballon d'Or 2026 winner", "latest iPhone model",
    "Nobel Peace Prize 2026", "bitcoin price today", "US House majority after 2026 midterms",
    "World Series 2026 winner", "Python latest release", "prime minister of Japan",
    "FIFA World Cup 2026 final result", "Booker Prize 2026", "Tour de France 2026 winner",
    "NBA Finals 2026 champion", "Eurovision 2026 winner", "gold price today",
    "2026 Pritzker Prize winner", "Wimbledon 2026 men's champion", "USD to VND exchange rate",
    "Winter Olympics 2026 medal table",
]
MODES = ["serper-only", "searxng", "race"]


def pct(xs, p):
    xs = sorted(xs)
    k = (len(xs) - 1) * p
    lo, hi = int(k), min(int(k) + 1, len(xs) - 1)
    return round(xs[lo] + (xs[hi] - xs[lo]) * (k - lo), 1)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out")
    a = ap.parse_args()
    rows = []
    with httpx.Client(timeout=30) as http:
        http.get(f"{LAYER}/layer/searchtest", params={"q": "warm up", "mode": "race"})
        for q in QUERIES:
            order = MODES[:]
            random.shuffle(order)
            for mode in order:
                r = http.get(f"{LAYER}/layer/searchtest", params={"q": q, "mode": mode}).json()
                rows.append({"q": q, **r})
    out = {}
    for mode in MODES:
        ms = [r["ms"] for r in rows if r["mode"] == mode and r["ok"]]
        out[mode] = {"n": len(ms), "fails": sum(1 for r in rows if r["mode"] == mode and not r["ok"]),
                     "p50": pct(ms, .5), "p95": pct(ms, .95), "mean": round(statistics.fmean(ms), 1),
                     "max": max(ms)}
    winners = [r["provider"] for r in rows if r["mode"] == "race"]
    out["race_winner"] = {w: winners.count(w) for w in set(winners)}
    print(json.dumps(out, indent=1))
    if a.out:
        with open(a.out, "w") as fh:
            fh.write("\n".join(json.dumps(r) for r in rows) + "\n")


if __name__ == "__main__":
    main()
