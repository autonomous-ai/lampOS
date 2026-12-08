"""recall-1k step 3: grade answers with Qwen4 as judge, plus a token match, then the stats for the report."""
import argparse
import asyncio
import collections
import datetime
import json
import os
import re
import unicodedata

import aiohttp

LLM = os.environ.get("VOICE_LLM_URL", "").rstrip("/")
MODEL = "qwen/qwen4-35b-a3b"
NOTHINK = {"chat_template_kwargs": {"enable_thinking": False}}
END = datetime.date(2026, 12, 6)

PROMPT = """Grade a voice assistant's spoken answer to a person's question about their own life.
Question: {q}
Reference answer (the truth as of now): {ref}
Assistant's answer: {ans}

Labels:
- correct: gives the reference fact (wording, language, number format may differ). Extra details that the
  reference does not mention are fine and are NOT wrong claims: you cannot check them, so ignore them unless they
  contradict the reference.
- partly: gives only part of the reference (e.g. 1 of 2 items, the right day but wrong time), or gives the
  reference value together with a claim that contradicts it
- wrong: gives a different fact, an outdated value, or invents something
- dont_know: says it does not know / remember / have that, asks the person, or does not answer the question
Return JSON only: {{"label": "...", "why": "<10 words>"}}"""

VERSIONS = """
Known conflict: the person's own past talks told this in more than one way (fake data generated talk by talk).
These versions are all acceptable for the detail they name; an answer that gives any one of them for that detail is
correct on that point, even if it differs from the reference:
{versions}"""

WORD = re.compile(r"[\wÀ-ỹ$]{3,}")


def relevant_conflicts(q, by_cid, cap=6):
    """Flagged conflicts from the question's own talk that share a word with the question or reference."""
    words = {w.lower() for w in WORD.findall(q["q"] + " " + str(q["answer"]))}
    out = []
    for c in by_cid.get(q.get("cid"), []):
        text = c.get("detail", "") + " " + " ".join(str(v.get("value", "")) for v in c.get("versions", []))
        if words & {w.lower() for w in WORD.findall(text)}:
            out.append(c)
    return out[:cap]


NUM = {"zero": 0, "one": 1, "two": 2, "three": 3, "four": 4, "five": 5, "six": 6, "seven": 7, "eight": 8, "nine": 9,
       "ten": 10, "eleven": 11, "twelve": 12, "thirteen": 13, "fourteen": 14, "fifteen": 15, "sixteen": 16,
       "seventeen": 17, "eighteen": 18, "nineteen": 19, "twenty": 20, "thirty": 30, "forty": 40, "fifty": 50,
       "sixty": 60, "seventy": 70, "eighty": 80, "ninety": 90}


def norm(s):
    s = unicodedata.normalize("NFD", str(s).lower())
    s = "".join(c for c in s if unicodedata.category(c) != "Mn").replace("đ", "d")
    s = re.sub(r"(\d),(\d)", r"\1\2", s)
    s = re.sub(r"(\d+)(st|nd|rd|th)\b", r"\1", s)
    words = re.findall(r"[a-z0-9.]+", s)
    out, i = [], 0
    while i < len(words):
        w = words[i]
        if w in NUM:
            v = NUM[w]
            if i + 1 < len(words) and words[i + 1] in NUM and NUM[words[i + 1]] < 10 and v >= 20:
                v += NUM[words[i + 1]]
                i += 1
            out.append(str(v))
        else:
            out.append(w)
        i += 1
    return " " + " ".join(out) + " "


def token_hit(must, ans):
    if not must:
        return None
    a = norm(ans)
    return all(norm(m).strip() and norm(m) in a for m in must)


async def chat(http, msg):
    body = {"model": MODEL, "messages": [{"role": "user", "content": msg}], "max_tokens": 200, "temperature": 0,
            **NOTHINK}
    for attempt in range(4):
        try:
            async with http.post(LLM + "/chat/completions", json=body,
                                 timeout=aiohttp.ClientTimeout(total=120)) as r:
                return (await r.json())["choices"][0]["message"]["content"]
        except Exception:  # noqa: BLE001
            if attempt == 3:
                raise
            await asyncio.sleep(2 + 3 * attempt)


async def grade_one(http, sem, q, a, by_cid=None):
    async with sem:
        ans = a.get("answer") or ""
        g = {"id": q["id"]}
        if a.get("error") and not ans:
            g.update(label="error", why=a["error"][:80])
            return g
        if not ans:
            g.update(label="dont_know", why="empty answer")
            return g
        prompt = PROMPT.format(q=q["q"], ref=q["answer"], ans=ans)
        conf = relevant_conflicts(q, by_cid) if by_cid else []
        if conf:
            lines = "\n".join("- " + c.get("detail", "") + ": " + " | ".join(str(v.get("value", "")) for v in
                                                                        c.get("versions", [])) for c in conf)
            prompt = prompt.replace("\nLabels:", VERSIONS.format(versions=lines) + "\n\nLabels:", 1)
            g["conflicts"] = len(conf)
        txt = await chat(http, prompt)
        m = re.search(r"\{.*\}", txt, re.S)
        try:
            j = json.loads(m.group(0))
            lab = j.get("label")
            g.update(label=lab if lab in ("correct", "partly", "wrong", "dont_know") else "wrong", why=j.get("why", ""))
        except Exception:  # noqa: BLE001
            g.update(label="wrong", why="judge parse")
        return g


async def grade(a):
    qs = {q["id"]: q for q in map(json.loads, open(a.questions))}
    ans = {r["id"]: r for r in map(json.loads, open(a.answers))}
    sem = asyncio.Semaphore(a.parallel)
    by_cid = {}
    if a.conflicts:
        for r in map(json.loads, open(a.conflicts)):
            for cid in r["cids"]:
                by_cid.setdefault(cid, []).extend(c for c in r["conflicts"] if c.get("kind") == "conflict")
    async with aiohttp.ClientSession() as http:
        gs = await asyncio.gather(*[grade_one(http, sem, qs[i], ans[i], by_cid) for i in ans])
    with open(a.grades, "w") as f:
        for g in sorted(gs, key=lambda g: g["id"]):
            q, r = qs[g["id"]], ans[g["id"]]
            g["token"] = token_hit(q.get("must"), r.get("answer") or "")
            f.write(json.dumps(g, ensure_ascii=False) + "\n")
    print("graded", len(gs), collections.Counter(g["label"] for g in gs))


def pct(xs, p):
    xs = sorted(x for x in xs if x is not None)
    if not xs:
        return None
    k = (len(xs) - 1) * p
    lo = int(k)
    hi = min(lo + 1, len(xs) - 1)
    return round(xs[lo] + (xs[hi] - xs[lo]) * (k - lo))


def stats(a):
    qs = {q["id"]: q for q in map(json.loads, open(a.questions))}
    ans = {r["id"]: r for r in map(json.loads, open(a.answers))}
    gs = [json.loads(l) for l in open(a.grades)]

    def summ(rows):
        c = collections.Counter(g["label"] for g in rows)
        n = len(rows)
        return {"n": n, **{k: c.get(k, 0) for k in ("correct", "partly", "wrong", "dont_know", "error")},
                "acc": round(100 * c.get("correct", 0) / n, 1) if n else None}

    def age_bucket(q):
        try:
            d = datetime.date.fromisoformat(str(q.get("fact_date") or q["conv_date"])[:10])
        except Exception:  # noqa: BLE001
            d = datetime.date.fromisoformat(q["conv_date"])
        w = (END - d).days // 7
        return "0-1 wk" if w <= 1 else "2-3 wk" if w <= 3 else "4-7 wk" if w <= 7 else "8-13 wk"

    by = lambda key: {k: summ([g for g in gs if key(qs[g["id"]]) == k])  # noqa: E731
                      for k in sorted({key(qs[g["id"]]) for g in gs})}
    tok = [g["token"] for g in gs if g.get("token") is not None]
    searched = [bool((ans[g["id"]].get("info") or {}).get("tools")) or "memory_search" in (ans[g["id"]].get("tools") or [])
                for g in gs]
    marks = [ans[g["id"]].get("marks") or {} for g in gs]
    out = {
        "overall": summ(gs),
        "by_type": by(lambda q: q["type"]),
        "by_lang": by(lambda q: q["lang"]),
        "by_age": by(age_bucket),
        "changed": summ([g for g in gs if qs[g["id"]]["changed"]]),
        "token_match": {"n": len(tok), "hit": sum(tok)},
        "first_words_ms": {"p50": pct([ans[g["id"]].get("first_words_ms") for g in gs], .5),
                           "p95": pct([ans[g["id"]].get("first_words_ms") for g in gs], .95)},
        "total_ms": {"p50": pct([ans[g["id"]].get("total_ms") for g in gs], .5),
                     "p95": pct([ans[g["id"]].get("total_ms") for g in gs], .95)},
        "llm_first_token_ms": {"p50": pct([(m.get("llm_first_token") or 0) - (m.get("llm_request") or 0)
                                           if m.get("llm_first_token") else None for m in marks], .5)},
        "memory_search_info": collections.Counter(json.dumps((ans[g["id"]].get("info") or {}).get("memory"))[:40]
                                                  for g in gs).most_common(5),
    }
    json.dump(out, open(a.stats, "w"), ensure_ascii=False, indent=1)
    print(json.dumps(out, ensure_ascii=False)[:3000])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["grade", "stats"])
    ap.add_argument("--questions", default="questions.jsonl")
    ap.add_argument("--answers", default="answers.jsonl")
    ap.add_argument("--grades", default="grades.jsonl")
    ap.add_argument("--stats", default="stats.json")
    ap.add_argument("--parallel", type=int, default=16)
    ap.add_argument("--conflicts", default="", help="conflicts.jsonl: accept any flagged version (judge v3)")
    a = ap.parse_args()
    asyncio.run(grade(a)) if a.cmd == "grade" else stats(a)


if __name__ == "__main__":
    main()
