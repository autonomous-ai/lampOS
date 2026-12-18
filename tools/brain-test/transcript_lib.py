"""events.jsonl -> readable transcript text (the records are already scrubbed)."""
import json


def render(path):
    out, t0 = [], None
    for line in open(path):
        r = json.loads(line)
        t0 = t0 or r["t"]
        if r["type"] in ("bus", "watch_topics"):
            continue
        d = {k: v for k, v in r.items() if k not in ("t", "type")}
        out.append(f"+{r['t'] - t0:6.1f}s  {r['type']:<14} " + "  ".join(f"{k}={json.dumps(v) if not isinstance(v, str) else v}" for k, v in d.items()))
    return "\n".join(out)
