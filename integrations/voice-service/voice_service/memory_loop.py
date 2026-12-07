"""After the conversation: the memory agent loop .

A bounded tool loop on Qwen4 (thinking off), in the session's user_id scope: at most 6 rounds and 60 s wall time,
keeping what is done when a cap stops it. Input: the session's messages since the last run (camera frames already
dropped) and the facts the session retrieved. Logs and client summaries carry counts and tool names only.
"""
import asyncio
import datetime
import json
import re
import time

TASK = ("The conversation has ended. Bring this person's memory up to date: check what is already known, keep new "
        "facts worth keeping, correct or drop facts this conversation shows are outdated, pin to short-term memory "
        "what matters in the coming days and unpin what no longer does, write one short note of the conversation, "
        "then call done.")

SYSTEM = ("You keep the long-term memory of a desk lamp about the person it talks with. Facts are short, "
          "self-contained sentences about the person (preferences, plans, people, corrections), written in {language}. "
          "Use memory_search before remember, update_memory or forget, so you know what is stored and its id. Prefer "
          "update_memory when a stored fact is corrected. Facts have short ids (m1, m2, ...) from memory_search; use them "
          "exactly. When a new short-term pin replaces or corrects an older one, unpin the older one. Results with kind talk_note are notes of past "
          "conversations: leave them alone, even when they mention something that has since changed. Never store what the lamp said about itself, small talk, "
          "or anything not said by the person. Work with tools only; do not write prose.")

TOOLS = [
    {"type": "function", "function": {
        "name": "memory_search", "description": "Search the stored facts about this person; returns up to 5 with ids.",
        "parameters": {"type": "object", "properties": {"query": {"type": "string"}}, "required": ["query"]}}},
    {"type": "function", "function": {
        "name": "remember", "description": "Store one new fact about the person.",
        "parameters": {"type": "object", "properties": {"fact": {"type": "string"}}, "required": ["fact"]}}},
    {"type": "function", "function": {
        "name": "update_memory", "description": "Replace a stored fact (by its id) with a corrected one.",
        "parameters": {"type": "object", "properties": {"id": {"type": "string"}, "fact": {"type": "string"}},
                       "required": ["id", "fact"]}}},
    {"type": "function", "function": {
        "name": "forget", "description": "Delete a stored fact (by its id) this conversation shows is wrong or no longer true.",
        "parameters": {"type": "object", "properties": {"id": {"type": "string"}}, "required": ["id"]}}},
    {"type": "function", "function": {
        "name": "note", "description": "Write one short dated note of this conversation (what was asked, open items), at most 400 characters.",
        "parameters": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}},
    {"type": "function", "function": {
        "name": "pin_short_term", "description": "Keep an item in the short-term memory the lamp sees at the start of "
        "every conversation: something that matters now (a plan this week, a current worry). At most 200 characters; "
        "refused when full, so unpin something first. Give expires (YYYY-MM-DD) when it has an end.",
        "parameters": {"type": "object", "properties": {"text": {"type": "string"}, "expires": {"type": "string"}},
                       "required": ["text"]}}},
    {"type": "function", "function": {
        "name": "unpin_short_term", "description": "Remove a short-term item (by its id) that no longer matters now.",
        "parameters": {"type": "object", "properties": {"id": {"type": "integer"}}, "required": ["id"]}}},
    {"type": "function", "function": {
        "name": "done", "description": "End: the memory is up to date.", "parameters": {"type": "object", "properties": {}}}},
]

MAX_ROUNDS = 6
WALL_S = 60.0
MAX_FORGET = 3
NOTE_CHARS = 400
DUP_SCORE = 0.9


STOP = {"with", "about", "from", "that", "this", "have", "will", "they", "their", "there", "what", "when", "your",
        "person", "today", "tomorrow"}


def same_topic(a: str, b: str) -> bool:
    """Two pins about the same thing: 2+ shared content words and a word overlap of 0.3 or more."""
    def words(t):
        return {w for w in re.findall(r"[^\W\d_]{4,}", t.lower()) if w not in STOP}
    x, y = words(a), words(b)
    shared = len(x & y)
    return shared >= 2 and shared / max(1, len(x | y)) >= 0.3


def transcript(messages) -> str:
    """Person:/You: lines from the session's messages; tool traffic and camera frames are not part of it."""
    lines = []
    for m in messages:
        c = m.get("content")
        if m.get("role") not in ("user", "assistant") or not isinstance(c, str) or not c.strip():
            continue
        if m["role"] == "user":
            if c.startswith("(a camera frame"):
                continue
            # The turn's facts block and notes are the server's, not the person's words.
            if c.startswith("(known facts about me:"):
                c = c.split(")\n", 1)[-1]
            lines.append("Person: " + c.strip())
        else:
            lines.append("You: " + c.strip())
    return "\n".join(lines)


async def run(srv, s, messages, reason: str) -> dict:
    mem, llm = srv.memory, srv.llm
    t0 = time.monotonic()
    calls: dict[str, int] = {}
    counts = {"skipped_dup": 0, "refused": 0}
    forgets = notes = 0
    from .prompt import LANG_NAMES
    lang_name = LANG_NAMES.get(s.lang.code, "English")
    known = "\n".join(f"- {t}" for t in s.retrieved[-20:]) or "(none)"
    st = srv.short_term
    pinned = st.items(s.user_id) if st else []
    pins = "\n".join(f"- id {i['id']} ({i['created']}{', until ' + i['expires'] if i['expires'] else ''}): {i['text']}"
                     for i in pinned) or "(empty)"
    today = datetime.date.today().isoformat()
    msgs = [{"role": "system", "content": SYSTEM.format(language=lang_name)},
            {"role": "user", "content": f"Today is {today}.\n\nConversation:\n{transcript(messages)}\n\n"
                                        f"Facts it retrieved:\n{known}\n\nShort-term memory now (max 20 items):\n{pins}\n\n{TASK}"}]
    meta = {"client_id": s.client_id, "session_id": s.id, "source": "end_loop"}
    rounds = 0
    finished = False
    outcomes: dict[str, int] = {}
    handles: dict[str, str] = {}     # short id the model sees -> memory id
    seen_text: dict[str, str] = {}   # memory id -> its text, for matching by text

    def out(name, outcome, res):
        k = f"{name}:{outcome}"
        outcomes[k] = outcomes.get(k, 0) + 1
        return res

    def short(mid: str) -> str:
        for h, m in handles.items():
            if m == mid:
                return h
        h = f"m{len(handles) + 1}"
        handles[h] = mid
        return h

    def norm(t: str) -> str:
        return " ".join(re.sub(r"[^\w\s]", " ", t.lower()).split())

    async def resolve(arg: str) -> str | None:
        """The memory id for what the model passed: a short id, a full or prefix id it saw, or the fact's text."""
        arg = (arg or "").strip()
        if arg in handles:
            return handles[arg]
        if arg in seen_text:
            return arg
        if len(arg) >= 6:
            hits = [m for m in seen_text if m.startswith(arg)]
            if len(hits) == 1:
                return hits[0]
        hits = [m for m, t in seen_text.items() if norm(t) == norm(arg)]
        if len(hits) == 1:
            return hits[0]
        return None

    BAD_ID = ("no fact with id '{}'. Use an id exactly as memory_search gave it (m1, m2, ...); run memory_search "
              "first if you have not.")

    async def tool(name, args):
        nonlocal forgets, notes, finished
        if name == "memory_search":
            facts = await mem.search(s.user_id, str(args.get("query", "")), s.lang.code)
            for f in facts:
                seen_text[f.id] = f.text
            return out(name, "ok", {"facts": [{"id": short(f.id), "fact": f.text, "kind": f.kind or "fact"}
                                              for f in facts]})
        if name == "remember":
            fact = str(args.get("fact", "")).strip()[:500]
            if not fact:
                return out(name, "empty", {"error": "empty fact"})
            near = await mem.search(s.user_id, fact, s.lang.code, k=1)
            if near and near[0].score >= DUP_SCORE:
                counts["skipped_dup"] += 1
                seen_text[near[0].id] = near[0].text
                return out(name, "duplicate", {"status": "skipped", "reason": "a stored fact says this",
                                               "id": short(near[0].id)})
            await mem.add(s.user_id, fact, s.lang.code, meta)
            return out(name, "stored", {"status": "stored"})
        if name in ("update_memory", "forget"):
            arg = str(args.get("id", ""))
            mid = await resolve(arg)
            try:
                owner = await mem.owner(mid) if mid else None
            except Exception:
                owner = None
            if owner != s.user_id:
                counts["refused"] += 1
                return out(name, "bad_id", {"error": BAD_ID.format(arg[:60])})
            if await mem.kind(mid) == "talk_note":
                # Talk notes are the record of past conversations: never corrected or dropped by a later one.
                counts["refused"] += 1
                return out(name, "refused_note",
                           {"error": "talk notes are history and are never changed; correct the fact instead"})
            if name == "forget":
                if forgets >= MAX_FORGET:
                    counts["refused"] += 1
                    return out(name, "refused_cap", {"error": f"at most {MAX_FORGET} forgets per run"})
                forgets += 1
                await mem.delete(mid)
                seen_text.pop(mid, None)
                return out(name, "deleted", {"status": "forgotten"})
            fact = str(args.get("fact", "")).strip()[:500]
            if not fact:
                return out(name, "empty", {"error": "empty fact"})
            await mem.update(mid, fact, s.lang.code)
            seen_text[mid] = fact
            return out(name, "updated", {"status": "updated"})
        if name == "note":
            if notes >= 1:
                counts["refused"] += 1
                return out(name, "refused", {"error": "one note per run"})
            notes += 1
            day = datetime.date.today().isoformat()
            body = str(args.get("text", "")).strip()
            body = re.sub(r"^\s*\d{4}-\d{2}-\d{2}\s*[:\-–]\s*", "", body)   # the model often dates it itself
            text = f"{day}: " + body[:NOTE_CHARS]
            await mem.add(s.user_id, text, s.lang.code, {**meta, "kind": "talk_note"})
            return out(name, "noted", {"status": "noted"})
        if name == "pin_short_term":
            if not st:
                return {"error": "short-term memory is off"}
            text = str(args.get("text", ""))
            before = st.items(s.user_id)
            res = st.pin(s.user_id, text, args.get("expires") or None)
            if res.get("status") != "pinned":
                return out(name, "refused", res)
            similar = [{"id": i["id"], "text": i["text"]} for i in before if same_topic(i["text"], text)]
            if similar:
                res = {**res, "similar_pins": similar,
                       "note": "These older pins look like the same topic. If the new pin replaces or corrects one "
                               "of them, unpin_short_term it now."}
            return out(name, "pinned_similar" if similar else "pinned", res)
        if name == "unpin_short_term":
            if not st:
                return {"error": "short-term memory is off"}
            try:
                res = st.unpin(s.user_id, int(args.get("id")))
            except (TypeError, ValueError):
                res = {"error": "id must be a number, as shown in the short-term memory list"}
            return out(name, "unpinned" if res.get("status") == "unpinned" else "bad_id", res)
        if name == "done":
            finished = True
            return out(name, "ok", {"status": "done"})
        return out(name, "unknown", {"error": f"unknown tool {name}"})

    async def loop():
        nonlocal msgs, rounds
        while rounds < MAX_ROUNDS and not finished:
            rounds += 1
            text, tcs = [], {}
            async for kind, v in llm.stream(msgs, tools=TOOLS, tool_choice="required", temperature=0.2,
                                            max_tokens=srv.cfg.llm.remember_max_tokens,
                                            extra=srv.cfg.llm.extra_body):
                if kind == "content":
                    text.append(v)
                elif kind == "tool_call":
                    c = tcs.setdefault(v["index"], {"id": v["id"], "name": "", "arguments": ""})
                    c["id"] = c["id"] or v["id"]
                    c["name"] += v["name"]
                    c["arguments"] += v["arguments"]
            if not tcs:
                break
            ordered = [tcs[i] for i in sorted(tcs)]
            for i, c in enumerate(ordered):
                c["id"] = c["id"] or f"loop_{rounds}_{i}"
            msgs = msgs + [{"role": "assistant", "content": "".join(text) or None,
                            "tool_calls": [{"id": c["id"], "type": "function",
                                            "function": {"name": c["name"], "arguments": c["arguments"] or "{}"}}
                                           for c in ordered]}]
            for c in ordered:
                calls[c["name"]] = calls.get(c["name"], 0) + 1
                try:
                    args = json.loads(c["arguments"] or "{}")
                    res = await tool(c["name"], args if isinstance(args, dict) else {})
                except Exception as e:
                    outcomes[f"{c['name']}:error"] = outcomes.get(f"{c['name']}:error", 0) + 1
                    res = {"error": f"that call failed ({type(e).__name__}); check its arguments and try again"}
                msgs.append({"role": "tool", "tool_call_id": c["id"], "content": json.dumps(res, ensure_ascii=False)})

    stopped = "done"
    try:
        await asyncio.wait_for(loop(), WALL_S)
        if not finished:
            stopped = "max_rounds"
    except asyncio.TimeoutError:
        stopped = "wall_cap"
    except Exception as e:
        stopped = "error:" + type(e).__name__
    return {"session_id": s.id, "reason": reason, "rounds": rounds, "calls": calls, "outcomes": outcomes,
            "stopped": stopped,
            "ms": round((time.monotonic() - t0) * 1000), **counts}
