"""Split routing on a dev layer: 3-search and 1-search turns, p50/p95, Serper share of calls.

    python splitbench.py URL HEALTH_URL TIMING_LOG [--n 10]

Each turn uses a different query, so the 3-minute cache does not hide the providers.
"""

import argparse
import json
import statistics

import httpx

TRIPLES = [("Hanoi", "Tokyo", "Paris"), ("Seoul", "Berlin", "Lima"), ("Cairo", "Oslo", "Denver"),
           ("Madrid", "Nairobi", "Bangkok"), ("Toronto", "Rome", "Manila"), ("Dublin", "Delhi", "Sydney"),
           ("Lisbon", "Taipei", "Chicago"), ("Vienna", "Jakarta", "Austin"), ("Athens", "Dhaka", "Boston"),
           ("Prague", "Hanoi", "Miami"), ("Zurich", "Osaka", "Quito"), ("Warsaw", "Perth", "Phoenix")]
SINGLES = ["price of gold today", "who won the 2026 World Series", "Ballon d'Or 2026 winner",
           "latest Python release", "Nobel Peace Prize 2026", "USD to EUR rate today", "Eurovision 2026 winner",
           "2026 Booker Prize winner", "Wimbledon 2026 men's champion", "Tour de France 2026 winner",
           "NBA champion 2026", "US House majority after the 2026 midterms"]


def pct(xs, p):
    xs = sorted(xs)
    k = (len(xs) - 1) * p
    lo, hi = int(k), min(int(k) + 1, len(xs) - 1)
    return round(xs[lo] + (xs[hi] - xs[lo]) * (k - lo), 1)


def turn(http, url, q):
    body = {"model": "qwen/qwen4-35b-a3b", "stream": True, "max_tokens": 200, "temperature": 0,
            "messages": [{"role": "user", "content": q}], "web_search": {"inline_citations": False},
            "chat_template_kwargs": {"enable_thinking": False}}
    with http.stream("POST", url, json=body) as r:
        for _ in r.iter_lines():
            pass


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("url")
    ap.add_argument("health")
    ap.add_argument("log")
    ap.add_argument("--n", type=int, default=10)
    a = ap.parse_args()
    out = {}
    with httpx.Client(timeout=120) as http:
        for kind, queries, want in (("3-search", [f"What's the weather right now in {x}, in {y} and in {z}? Search each city separately." for x, y, z in TRIPLES], 3),
                                    ("1-search", SINGLES, 1)):
            before = http.get(a.health).json()["router"]["calls"]
            rows, skipped = [], 0
            for q in queries:
                if len(rows) >= a.n:
                    break
                turn(http, a.url, q)
                rec = json.loads(open(a.log).read().splitlines()[-1])
                if rec.get("searches") != want or not rec.get("reprefill_ms"):
                    skipped += 1
                    continue
                rows.append({"search_wait_ms": round(rec["reprefill_ms"][0] - rec["first_call_done_ms"][0], 1),
                             "search_ms": rec["search_ms"], "providers": rec["providers"], "total_ms": rec["total_ms"]})
            after = http.get(a.health).json()["router"]["calls"]
            calls = {k: after[k] - before.get(k, 0) for k in after}
            searches = sum(len(r["providers"]) for r in rows)
            per = [x for r in rows for x in r["search_ms"]]
            out[kind] = {
                "turns": len(rows), "skipped_wrong_call_count": skipped,
                "search_wait_p50": pct([r["search_wait_ms"] for r in rows], .5),
                "search_wait_p95": pct([r["search_wait_ms"] for r in rows], .95),
                "per_search_p50": pct(per, .5), "per_search_p95": pct(per, .95),
                "turn_total_p50": pct([r["total_ms"] for r in rows], .5), "turn_total_p95": pct([r["total_ms"] for r in rows], .95),
                "provider_calls": calls,
                "serper_share_of_provider_calls": round(calls["serper"] / max(1, calls["serper"] + calls["searxng"]), 2),
                "winners": {p: sum(1 for r in rows for x in r["providers"] if x == p) for p in {x for r in rows for x in r["providers"]}},
                "searches": searches,
            }
    print(json.dumps(out, indent=1))


if __name__ == "__main__":
    main()
