"""A 3-search turn, sequential vs streamed start: first call's end -> re-prefill start, p50 over N.

    python threesearchbench.py URL TIMING_LOG [--n 10]

Reads the layer's timing log (the instance must write one) for each turn's marks.
"""

import argparse
import json
import statistics

import httpx

Q = "What's the weather right now in Hanoi, in Tokyo and in Paris? Search each city separately."


def turn(http, url, start):
    body = {"model": "qwen/qwen4-35b-a3b", "stream": True, "max_tokens": 300, "temperature": 0,
            "messages": [{"role": "user", "content": Q}], "web_search": {"start": start, "inline_citations": False},
            "chat_template_kwargs": {"enable_thinking": False}}
    with http.stream("POST", url, json=body) as r:
        for _ in r.iter_lines():
            pass


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("url")
    ap.add_argument("log")
    ap.add_argument("--n", type=int, default=10)
    ap.add_argument("--modes", default="streamed,sequential")
    a = ap.parse_args()
    modes = a.modes.split(",")
    out = {m: [] for m in modes}
    skipped = {m: 0 for m in modes}
    with httpx.Client(timeout=120) as http:
        while min(len(v) for v in out.values()) < a.n and sum(skipped.values()) < 3 * a.n:
            for start in modes:
                if len(out[start]) >= a.n:
                    continue
                turn(http, a.url, start)
                rec = json.loads(open(a.log).read().splitlines()[-1])
                if rec.get("start") != start or rec.get("searches") != 3 or not rec.get("reprefill_ms"):
                    skipped[start] += 1
                    continue
                gap = rec["reprefill_ms"][0] - rec["first_call_done_ms"][0]
                out[start].append({"gap_ms": round(gap, 1), "search_ms": rec["search_ms"],
                                   "first_out_ms": rec["first_out_ms"], "total_ms": rec["total_ms"],
                                   "duplicates": rec.get("duplicates")})
    def p95(xs):
        xs = sorted(xs)
        k = (len(xs) - 1) * 0.95
        lo, hi = int(k), min(int(k) + 1, len(xs) - 1)
        return round(xs[lo] + (xs[hi] - xs[lo]) * (k - lo), 1)

    summary = {k: {"n": len(v), "gap_p50": statistics.median([x["gap_ms"] for x in v]) if v else None,
                   "gap_p95": p95([x["gap_ms"] for x in v]) if v else None,
                   "per_search_p50": statistics.median([y for x in v for y in x["search_ms"]]) if v else None,
                   "per_search_p95": p95([y for x in v for y in x["search_ms"]]) if v else None,
                   "total_p95": p95([x["total_ms"] for x in v]) if v else None,
                   "first_out_p50": statistics.median([x["first_out_ms"] for x in v]) if v else None,
                   "total_p50": statistics.median([x["total_ms"] for x in v]) if v else None,
                   "dups_mean": statistics.fmean([x["duplicates"] or 0 for x in v]) if v else None,
                   "skipped_not_3_calls": skipped[k]} for k, v in out.items()}
    print(json.dumps({"summary": summary, "rows": out}))


if __name__ == "__main__":
    main()
