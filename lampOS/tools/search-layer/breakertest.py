"""Forced-block test: a layer whose SearXNG is a dead port. 2nd/3rd searches fail, re-run on Serper;
after 3 failures in a row the breaker opens and SearXNG is no longer tried.

    python breakertest.py URL HEALTH_URL TIMING_LOG
"""

import json
import sys

import httpx

url, health, log = sys.argv[1:4]
CITIES = [("Hanoi", "Tokyo", "Paris"), ("Seoul", "Berlin", "Lima"), ("Cairo", "Oslo", "Denver"), ("Madrid", "Nairobi", "Bangkok")]
with httpx.Client(timeout=120) as http:
    print("start", json.dumps(http.get(health).json()["router"]))
    for x, y, z in CITIES:
        body = {"model": "qwen/qwen4-35b-a3b", "stream": True, "max_tokens": 150, "temperature": 0,
                "messages": [{"role": "user", "content": f"What's the weather right now in {x}, in {y} and in {z}? Search each city separately."}],
                "web_search": {"inline_citations": False}, "chat_template_kwargs": {"enable_thinking": False}}
        text = []
        with http.stream("POST", url, json=body) as r:
            for line in r.iter_lines():
                if line.startswith("data:") and line[5:].strip() != "[DONE]":
                    for ch in json.loads(line[5:]).get("choices") or []:
                        text.append((ch.get("delta") or {}).get("content") or "")
        rec = json.loads(open(log).read().splitlines()[-1])
        st = http.get(health).json()["router"]
        print(f"turn {x}/{y}/{z}: providers={rec['providers']} search_ms={rec['search_ms']} answered={bool(''.join(text).strip())}")
        print("   router", json.dumps(st))
