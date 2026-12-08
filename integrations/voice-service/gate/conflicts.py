"""Flag bible events whose details the fake conversations state in more than one way (read-only inputs).

For each of the 120 outline events: the conversations that discuss it (plan.jsonl focus, plus any conversation that
names 2+ of the event's distinctive words), only the turns near those words. Qwen4 lists the details told
differently. Output: conflicts.jsonl, one line per event {arc, date, event, cids, conflicts: [...]}.
"""
import argparse
import asyncio
import json
import os
import re

import aiohttp

from gen import chat, parse_json

STOP = set("the and for with from that this into after before about then when what will his her their they was were "
           "has have had not but are its out one two new day week month clint clint's lamp".split())

PROMPT = """Below is one event from the outline of a person's fake life, and excerpts from several conversations
between the person and their desk lamp that talk about it. Fake data was generated one conversation at a time, so
the conversations may tell the SAME event in different ways.

List every detail of this event that is told in two or more different ways: between conversations, or between a
conversation and the outline. Details: who was there or did what, names, numbers, dates, times, places, dishes,
prices, outcomes. A later conversation that UPDATES a plan (moved, cancelled, finished) is a change over time, not a
conflict: mark it "kind": "change". Different versions of the same moment are "kind": "conflict". Ignore wording
differences that mean the same thing, and details told only once.

Return JSON only: {{"conflicts": [{{"detail": "...", "kind": "conflict|change",
  "versions": [{{"value": "...", "cids": ["..."]}}]}}]}}  ([] if none).

OUTLINE EVENT ({date}, arc "{arc}"): {event}

CONVERSATIONS:
{convs}
"""


def keywords(text):
    toks = re.findall(r"[A-Za-zÀ-ỹ][\w'À-ỹ-]+|\$?\d[\d,.:]*", text)
    return {t.lower().strip(".,") for t in toks
            if (t[0].isupper() or t[0].isdigit() or t[0] == "$") and t.lower() not in STOP and len(t) >= 3}


def excerpt(conv, kws, budget):
    turns = conv["turns"]
    hit = [i for i, t in enumerate(turns) if any(k in t["text"].lower() for k in kws)]
    keep = sorted({j for i in hit for j in (i - 1, i, i + 1) if 0 <= j < len(turns)})
    out = "\n".join(f'{turns[j]["speaker"]}: {turns[j]["text"]}' for j in keep)
    return out[:budget]


async def one(http, sem, ev, convs, plan_cids):
    kws = keywords(ev["event"])
    cids = set(plan_cids.get((ev["arc"], ev["date"], ev["event"]), []))
    for c in convs:
        text = " ".join(t["text"].lower() for t in c["turns"])
        if sum(k in text for k in kws) >= 2:
            cids.add(c["cid"])
    chosen = [c for c in convs if c["cid"] in cids]
    chosen.sort(key=lambda c: (-sum(k in " ".join(t["text"].lower() for t in c["turns"]) for k in kws), c["date"]))
    chosen = sorted(chosen[:10], key=lambda c: (c["date"], c["cid"]))
    body = "\n\n".join(f'[{c["cid"]}, {c["date"]}]\n{excerpt(c, kws, 1800)}' for c in chosen)
    res = {"arc": ev["arc"], "date": ev["date"], "event": ev["event"], "cids": [c["cid"] for c in chosen], "conflicts": []}
    if len(chosen) < 1:
        return res
    async with sem:
        out = await chat(http, [{"role": "user", "content": PROMPT.format(date=ev["date"], arc=ev["arc"],
                                                                          event=ev["event"], convs=body)}],
                         max_tokens=2500, temperature=0.1)
    try:
        t = re.sub(r"^```(?:json)?\s*|\s*```$", "", out.strip())
        j = json.loads(t[t.find("["):t.rfind("]") + 1]) if t.lstrip().startswith("[") else parse_json(out)
        res["conflicts"] = (j.get("conflicts") if isinstance(j, dict) else j) or []
    except Exception:  # noqa: BLE001
        res["error"] = out[:300]
    return res


async def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--src", required=True, help="folder with convs.jsonl, plan.jsonl, bible.json")
    ap.add_argument("--out", default="conflicts.jsonl")
    ap.add_argument("--parallel", type=int, default=16)
    a = ap.parse_args()
    convs = [json.loads(l) for l in open(os.path.join(a.src, "convs.jsonl"))]
    bible = json.load(open(os.path.join(a.src, "bible.json")))
    plan_cids = {}
    for p in map(json.loads, open(os.path.join(a.src, "plan.jsonl"))):
        for f in p["focus"]:
            plan_cids.setdefault((f["arc"], f["date"], f["event"]), []).append(p["cid"])
    evs = [{"arc": arc["title"], **e} for arc in bible["arcs"] for e in arc["events"]]
    sem = asyncio.Semaphore(a.parallel)
    async with aiohttp.ClientSession() as http:
        rows = await asyncio.gather(*[one(http, sem, e, convs, plan_cids) for e in evs])
    with open(a.out, "w") as f:
        for r in rows:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")
    n_c = sum(any(c.get("kind") == "conflict" for c in r["conflicts"]) for r in rows)
    print(f"events {len(rows)}; with a conflict {n_c}; errors {sum('error' in r for r in rows)}")


if __name__ == "__main__":
    asyncio.run(main())
