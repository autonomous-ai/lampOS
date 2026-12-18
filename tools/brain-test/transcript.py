"""events.jsonl -> a readable transcript (already scrubbed of the key, URL, paths). Usage: transcript.py events.jsonl"""
import json, sys, time
t0 = None
for line in open(sys.argv[1]):
    r = json.loads(line)
    t0 = t0 or r["t"]
    if r["type"] in ("bus", "watch_topics"):
        continue
    d = {k: v for k, v in r.items() if k not in ("t", "type")}
    print(f"+{r['t'] - t0:6.1f}s  {r['type']:<14} " + "  ".join(f"{k}={json.dumps(v) if not isinstance(v, str) else v}" for k, v in d.items()))
