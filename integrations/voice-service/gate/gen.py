"""recall-1k step 1: grounded questions from synthetic conversations (read-only input), answers as of the end.

For each conversation, Qwen4 gets the conversation and every LATER discussed event of the same arcs (from plan.jsonl),
and writes questions a person would ask their lamp about their own life, answered with the value that holds at the
end of the history (a changed fact gets the latest value). Output: questions_all.jsonl, then a stratified sample.
"""
import argparse
import asyncio
import collections
import json
import os
import random
import re

import aiohttp

LLM = os.environ.get("VOICE_LLM_URL", "").rstrip("/")
MODEL = "qwen/qwen4-35b-a3b"
NOTHINK = {"chat_template_kwargs": {"enable_thinking": False}}
TYPES = ["fact", "person", "date_event", "preference", "changed"]

PROMPT = """You build a memory test for a voice assistant (a desk lamp) that has listened to all of one person's
conversations. Below is ONE conversation between the person ({name}) and the lamp on {date}, and then events about
the same topics that the person talked about in LATER conversations (they may change facts from this one).

Write {n} questions the person might really ask their lamp later about their own life, answerable ONLY from what the
PERSON said in this conversation (not what the lamp said, not general knowledge). Mix the types:
- fact: a concrete fact about their life (place, number, thing they own, plan details)
- person: someone in their life and their relation or details
- date_event: when something happened or is planned
- preference: what they like / dislike / prefer
- changed: a fact that a LATER event below changes (moved, corrected, finished, cancelled); answer with the LATEST value
Rules:
- The answer must be the value that holds at the END of the history (after all later events listed). If a later
  event changes it, set "changed": true and give the new value.
- Skip trivia nobody would ask a lamp (the weather that day, what the lamp said, exact wording).
- Ask the question the way the person would say it to the lamp, in {qlang}, short, without giving the answer away.
  Use "I"/"my" (or "tôi"/"mình" in Vietnamese). Dates in the question may be relative ("last month").
- "answer": short reference answer (a few words), in English.
- "must": 1-3 key tokens that a right answer must contain (a name, a number, a place), as written in the conversation;
  [] if no exact token applies.
- "fact_date": the date (YYYY-MM-DD) the fact was last stated or changed.
Return JSON only: {{"questions": [{{"q": "...", "answer": "...", "type": "...", "changed": false, "must": [], "fact_date": "..."}}]}}

CONVERSATION ({date}, {lang}):
{conv}

LATER EVENTS ON THE SAME TOPICS:
{later}
"""


async def chat(http, messages, max_tokens=3000, temperature=0.4):
    body = {"model": MODEL, "messages": messages, "max_tokens": max_tokens, "temperature": temperature, **NOTHINK}
    for attempt in range(4):
        try:
            async with http.post(LLM + "/chat/completions", json=body,
                                 timeout=aiohttp.ClientTimeout(total=300)) as r:
                j = await r.json()
                return j["choices"][0]["message"]["content"]
        except Exception:  # noqa: BLE001
            if attempt == 3:
                raise
            await asyncio.sleep(2 + attempt * 3)


def parse_json(text):
    t = re.sub(r"^```(?:json)?\s*|\s*```$", "", text.strip())
    a, b = t.find("{"), t.rfind("}")
    return json.loads(t[a:b + 1])


async def one(http, sem, conv, plan_by_cid, later_by_arc, name, n):
    async with sem:
        p = plan_by_cid.get(conv["cid"], {})
        arcs = {f["arc"] for f in p.get("focus", [])}
        later = []
        for arc in sorted(arcs):
            for e in later_by_arc.get(arc, []):
                if e["date"] > conv["date"]:
                    later.append(f"- {e['date']} [{arc}] {e['event']}")
        text = "\n".join(f"{t['speaker'].upper()}: {t['text']}" for t in conv["turns"])
        msg = PROMPT.format(name=name, date=conv["date"], n=n, lang=conv["lang"],
                            qlang="Vietnamese" if conv["lang"] == "vi" else "English",
                            conv=text[:14000], later="\n".join(later) or "(none)")
        for _ in range(3):
            try:
                out = parse_json(await chat(http, [{"role": "user", "content": msg}]))
                qs = []
                for q in out.get("questions", []):
                    if not q.get("q") or not q.get("answer") or q.get("type") not in TYPES:
                        continue
                    q.update(cid=conv["cid"], conv_date=conv["date"], lang=conv["lang"])
                    q["changed"] = bool(q.get("changed")) or q["type"] == "changed"
                    qs.append(q)
                return qs
            except Exception:  # noqa: BLE001
                continue
        return []


async def gen(a):
    convs = [json.loads(l) for l in open(os.path.join(a.src, "convs.jsonl"))]
    plan = [json.loads(l) for l in open(os.path.join(a.src, "plan.jsonl"))]
    bible = json.load(open(os.path.join(a.src, "bible.json")))
    name = bible["person"]["name"]
    plan_by_cid = {p["cid"]: p for p in plan}
    # Only events that some generated conversation actually discussed.
    have = {c["cid"] for c in convs}
    later_by_arc = collections.defaultdict(list)
    for p in plan:
        if p["cid"] not in have:
            continue
        for f in p.get("focus", []):
            later_by_arc[f["arc"]].append({"date": p["date"], "event": f["event"]})
    for v in later_by_arc.values():
        v.sort(key=lambda e: e["date"])
    sem = asyncio.Semaphore(a.parallel)
    async with aiohttp.ClientSession() as http:
        res = await asyncio.gather(*[one(http, sem, c, plan_by_cid, later_by_arc, name, a.per_conv) for c in convs])
    allq = [q for r in res for q in r]
    with open(os.path.join(a.out, "questions_all.jsonl"), "w") as f:
        for q in allq:
            f.write(json.dumps(q, ensure_ascii=False) + "\n")
    print("generated", len(allq), collections.Counter(q["type"] for q in allq), collections.Counter(q["lang"] for q in allq))


def sample(a):
    allq = [json.loads(l) for l in open(os.path.join(a.out, "questions_all.jsonl"))]
    seen, uniq = set(), []
    for q in allq:
        k = re.sub(r"\W+", " ", q["q"].lower()).strip()
        if k not in seen:
            seen.add(k)
            uniq.append(q)
    rng = random.Random(1000)
    vi = [q for q in uniq if q["lang"] == "vi"]
    en = [q for q in uniq if q["lang"] == "en"]
    rng.shuffle(vi)
    rng.shuffle(en)
    n_vi = min(len(vi), round(a.n * 0.2))
    pick = vi[:n_vi] + en[:a.n - n_vi]
    rng.shuffle(pick)
    for i, q in enumerate(pick):
        q["id"] = f"q{i:04d}"
    with open(os.path.join(a.out, "questions.jsonl"), "w") as f:
        for q in pick:
            f.write(json.dumps(q, ensure_ascii=False) + "\n")
    print("unique", len(uniq), "picked", len(pick), collections.Counter(q["type"] for q in pick),
          collections.Counter(q["lang"] for q in pick), "changed", sum(q["changed"] for q in pick))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["gen", "sample"])
    ap.add_argument("--src", required=True, help="folder with convs.jsonl, plan.jsonl, bible.json")
    ap.add_argument("--out", default=".")
    ap.add_argument("--parallel", type=int, default=12)
    ap.add_argument("--per-conv", type=int, default=9)
    ap.add_argument("--n", type=int, default=1000)
    a = ap.parse_args()
    if a.cmd == "gen":
        asyncio.run(gen(a))
    else:
        sample(a)


if __name__ == "__main__":
    main()
