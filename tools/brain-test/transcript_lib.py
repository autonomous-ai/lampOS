"""events.jsonl -> readable transcript text (the records are already scrubbed)."""
import json


def render(path):
    out, t0 = [], None
    for line in open(path):
        r = json.loads(line)
        t0 = t0 or r["t"]
        if r["type"] == "bus":
            continue
        d = {k: v for k, v in r.items() if k not in ("t", "type")}
        if r["type"] in ("watch_created", "watch_replaced"):
            d.pop("topics", None)  # known only once the code subscribes: the watch_topics row says them
        if r["type"] == "publish" and not d.get("receivers"):
            d["receivers"] = ["the sim"]  # as the panel says it
        out.append(f"+{r['t'] - t0:6.1f}s  {r['type']:<14} " + "  ".join(f"{k}={json.dumps(v) if not isinstance(v, str) else v}" for k, v in d.items()))
    return "\n".join(out)
