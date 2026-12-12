"""Plain against gzip for the same chat body to the relay, from a host (#9658,
12 Dec, the PM's c7643077631). Numbers only.

    RELAY_URL=https://…/deepseek RELAY_KEY=… python3.12 -I gzip_ab.py [PAIRS] [BODY_KB]

Sends one synthetic chat body (no one's words: a fixed character text repeated to
BODY_KB, ~60 by default, like a spoken turn's, and one fixed question), streamed,
PAIRS times plain and PAIRS times with `content-encoding: gzip`, alternating, the
first arm alternating by pair. For each request: POST -> response headers, and
POST -> the first `data:` event with content. Prints n, p50 and p90 per arm, and
the paired difference (gzip - plain) per pair. One connection per request, as a
first request on a cold client; nothing is kept between calls. 2 x PAIRS calls in
all (40 by default): the key's allowance is finite.
"""

import gzip
import http.client
import json
import math
import os
import sys
import time
import urllib.parse

TEXT = ("You are a desk lamp that talks. You answer in one or two short sentences, "
        "warmly and plainly, and you never read lists aloud. ")


def body(kb):
    system = (TEXT * (kb * 1024 // len(TEXT) + 1))[: kb * 1024]
    return json.dumps({
        "model": "deepseek-chat",
        "stream": True,
        "max_tokens": 32,
        "messages": [{"role": "system", "content": system},
                     {"role": "user", "content": "What is a good name for a desk lamp?"}],
    }).encode()


def nearest(values, q):
    values = sorted(values)
    return values[math.ceil(q * len(values)) - 1] if values else None


def one(url, key, raw, compressed):
    parts = urllib.parse.urlsplit(url)
    conn_type = http.client.HTTPSConnection if parts.scheme == "https" else http.client.HTTPConnection
    conn = conn_type(parts.hostname, parts.port, timeout=30)
    payload = gzip.compress(raw, compresslevel=1) if compressed else raw
    headers = {"authorization": f"Bearer {key}", "content-type": "application/json"}
    if compressed:
        headers["content-encoding"] = "gzip"
    path = parts.path.rstrip("/") + "/chat/completions"
    start = time.monotonic()
    conn.request("POST", path, body=payload, headers=headers)
    response = conn.getresponse()
    headers_ms = (time.monotonic() - start) * 1000
    first_ms = None
    if response.status == 200:
        for line in response:
            line = line.strip()
            if not line.startswith(b"data:") or line == b"data: [DONE]":
                continue
            try:
                delta = json.loads(line[5:])["choices"][0].get("delta", {})
            except (ValueError, KeyError, IndexError):
                continue
            if delta.get("content"):
                first_ms = (time.monotonic() - start) * 1000
                break
    status = response.status
    conn.close()
    return status, round(headers_ms, 1), None if first_ms is None else round(first_ms, 1), len(payload)


def run(url, key, pairs, kb, call=one):
    raw = body(kb)
    rows = []
    for k in range(pairs):
        order = (False, True) if k % 2 == 0 else (True, False)
        got = {}
        for compressed in order:
            got[compressed] = call(url, key, raw, compressed)
        rows.append(got)
    out = {}
    for compressed, name in ((False, "plain"), (True, "gzip")):
        ok = [r[compressed] for r in rows if r[compressed][0] == 200]
        heads = [r[1] for r in ok]
        firsts = [r[2] for r in ok if r[2] is not None]
        out[name] = dict(sent_bytes=rows[0][compressed][3], n=len(ok),
                         not_200=sum(1 for r in rows if r[compressed][0] != 200),
                         headers_p50=nearest(heads, 0.5), headers_p90=nearest(heads, 0.9),
                         first_p50=nearest(firsts, 0.5), first_p90=nearest(firsts, 0.9))
    diffs = [r[True][2] - r[False][2] for r in rows
             if r[True][2] is not None and r[False][2] is not None]
    out["gzip_minus_plain_first"] = dict(pairs=len(diffs), p50=nearest(diffs, 0.5), p90=nearest(diffs, 0.9))
    return out


if __name__ == "__main__":
    pairs = int(sys.argv[1]) if len(sys.argv) > 1 else 20
    kb = int(sys.argv[2]) if len(sys.argv) > 2 else 60
    if not 1 <= pairs <= 20:
        raise SystemExit("at most 20 pairs (40 calls)")
    print(json.dumps(run(os.environ["RELAY_URL"], os.environ["RELAY_KEY"], pairs, kb), sort_keys=True))
