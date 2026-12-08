"""Summary questions for the 1k: 'sum up X' about events told in several talks; graded claim by claim.

make:  summary questions from conflicts.jsonl (events with 3+ talks and at least one conflict) -> summary_q.jsonl
grade: Qwen4 splits each answer into claims and labels them against the talks: supported (one talk says it),
       merged (joins details that different talks give as different versions of the same moment), invented (no talk
       says it). An 'invented' claim is kept only if none of its key words appears in any talk (string check).
"""
import argparse
import asyncio
import collections
import json
import os
import random
import re

import aiohttp

from gen import chat, parse_json
from conflicts import excerpt, keywords

ASK = """Write how a person would ask their desk lamp to SUM UP what they told it about this event from their own
life, in {lang}, one short spoken line, without giving details away ('Can you sum up our Thanksgiving dinner?',
'What did I tell you about the move?'). Name the event the way the person would. Return JSON only:
{{"q": "..."}}

EVENT ({date}): {event}"""

GRADE = """A desk lamp was asked by the person: "{q}". Its spoken answer is below, then excerpts of the person's
earlier talks with it about that event. The talks were generated separately and can tell the same moment in
different ways (listed as KNOWN VERSIONS).

Split the answer into its factual claims (skip greetings, offers and hedges). For each claim give a label:
- "supported": at least one talk states it (any one version is fine);
- "merged": it joins details that the talks give as DIFFERENT versions (e.g. a person from one version doing what
  another version says), or presents two exclusive versions as both true;
- "invented": no talk states it.
Also give "key": 1-3 distinctive words of the claim (a name, dish, number) exactly as in the answer.
Return JSON only: {{"claims": [{{"claim": "...", "label": "...", "key": ["..."]}}]}}

ANSWER: {answer}

KNOWN VERSIONS: {versions}

TALKS:
{talks}"""


async def make(a):
    rows = [json.loads(l) for l in open(a.conflicts)]
    pool = [r for r in rows if len(r["cids"]) >= 3 and any(c.get("kind") == "conflict" for c in r["conflicts"])]
    random.Random(7).shuffle(pool)
    pool = pool[:a.n]
    sem = asyncio.Semaphore(16)

    async def one(i, r):
        lang = "vi" if i % 5 == 4 else "en"
        async with sem:
            out = await chat(http, [{"role": "user", "content": ASK.format(
                lang="Vietnamese" if lang == "vi" else "English", date=r["date"], event=r["event"])}],
                max_tokens=200, temperature=0.5)
        try:
            line = parse_json(out)["q"]
        except Exception:  # noqa: BLE001
            line = out.strip().splitlines()[0].strip().strip('"')
        return {"id": f"s{i:03d}", "q": line, "lang": lang, "type": "summary", "event": r["event"],
                "date": r["date"], "arc": r["arc"], "cids": r["cids"]}

    async with aiohttp.ClientSession() as http:
        qs = await asyncio.gather(*[one(i, r) for i, r in enumerate(pool)])
    with open(a.out, "w") as f:
        for q in qs:
            f.write(json.dumps(q, ensure_ascii=False) + "\n")
    print("summary questions", len(qs), collections.Counter(q["lang"] for q in qs))


async def grade(a):
    convs = {c["cid"]: c for c in map(json.loads, open(os.path.join(a.src, "convs.jsonl")))}
    alltext = " ".join(t["text"].lower() for c in convs.values() for t in c["turns"])
    conf = {(r["date"], r["event"]): r for r in map(json.loads, open(a.conflicts))}
    qs = {q["id"]: q for q in map(json.loads, open(a.questions))}
    ans = [x for x in map(json.loads, open(a.answers)) if x["id"] in qs]
    sem = asyncio.Semaphore(16)

    async def one(x):
        q = qs[x["id"]]
        r = conf[(q["date"], q["event"])]
        kws = keywords(q["event"])
        talks = "\n\n".join(f"[{cid}]\n{excerpt(convs[cid], kws, 1800)}" for cid in q["cids"])
        versions = json.dumps([c for c in r["conflicts"] if c.get("kind") == "conflict"], ensure_ascii=False)[:4000]
        async with sem:
            out = await chat(http, [{"role": "user", "content": GRADE.format(q=q["q"], answer=x.get("answer") or "",
                                                                             versions=versions, talks=talks)}],
                             max_tokens=2500, temperature=0.0)
        try:
            claims = parse_json(out).get("claims") or []
        except Exception:  # noqa: BLE001
            claims = []
        for c in claims:
            if c.get("label") == "invented":
                keys = [k.lower() for k in (c.get("key") or []) if len(k) >= 3]
                if keys and any(k in alltext for k in keys):
                    c["label"], c["note"] = "supported?", "key word found in some talk outside the excerpts"
        return {"id": x["id"], "q": q["q"], "lang": q["lang"], "answer": x.get("answer"), "claims": claims}

    async with aiohttp.ClientSession() as http:
        rows = await asyncio.gather(*[one(x) for x in ans])
    with open(a.out, "w") as f:
        for r in rows:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")
    lab = collections.Counter(c.get("label") for r in rows for c in r["claims"])
    n = sum(lab.values()) or 1
    any_m = sum(any(c.get("label") == "merged" for c in r["claims"]) for r in rows)
    any_i = sum(any(c.get("label") == "invented" for c in r["claims"]) for r in rows)
    print(f"answers {len(rows)}; claims {n}: " + ", ".join(f"{k} {v} ({100*v/n:.1f}%)" for k, v in lab.most_common()))
    print(f"answers with a merged claim {any_m}/{len(rows)}; with an invented claim {any_i}/{len(rows)}")


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("step", choices=["make", "grade"])
    ap.add_argument("--src", required=True, help="folder with convs.jsonl, plan.jsonl, bible.json")
    ap.add_argument("--conflicts", default="conflicts.jsonl")
    ap.add_argument("--questions", default="summary_q.jsonl")
    ap.add_argument("--answers", default="")
    ap.add_argument("--n", type=int, default=40)
    ap.add_argument("--out", default="summary_q.jsonl")
    a = ap.parse_args()
    asyncio.run(make(a) if a.step == "make" else grade(a))
