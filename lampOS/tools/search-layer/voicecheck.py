"""The voice service's request shape through the layer: tools, tool_choice, max_tokens, usage.

    python voicecheck.py

Each case prints what a voice client would see: tool calls by name, finish_reason, usage chunks,
text, and whether a web_search call or a [n] marker leaked out. Prints no keys.
"""

from __future__ import annotations

import asyncio
import json
import os
import re
import time

import httpx

# Base URLs from the environment: the layer and the model server behind it.
LAYER = os.environ["SL_BENCH_LAYER"] + "/v1/chat/completions"
DIRECT = os.environ["SL_BENCH_DIRECT"] + "/v1/chat/completions"
MODEL = "qwen/qwen4-35b-a3b"


def fn(name: str, desc: str, props: dict, required: list[str]) -> dict:
    return {"type": "function", "function": {"name": name, "description": desc,
            "parameters": {"type": "object", "properties": props, "required": required}}}


TOOLS = [
    fn("read_camera", "Look through the lamp's camera and describe what is seen.", {}, []),
    fn("calculate", "Evaluate an arithmetic expression.", {"expression": {"type": "string"}}, ["expression"]),
    fn("get_time", "Get the current time.", {}, []),
    fn("set_timer", "Set a timer.", {"seconds": {"type": "integer"}, "label": {"type": "string"}}, ["seconds"]),
    fn("memory_search", "Search what you remember about the user.", {"query": {"type": "string"}}, ["query"]),
    fn("remember", "Store facts about the user.", {"facts": {"type": "array", "items": {"type": "string"}}}, ["facts"]),
    fn("web_search", "Search the web for current information (news, weather, opening hours).",
       {"query": {"type": "string"}}, ["query"]),
]
SYSTEM = ("You are Lamp, a friendly desk lamp. Your reply is spoken aloud: short, plain spoken words, no lists, "
          "no markdown. Use web_search for current facts you do not know.")


async def run(url: str, user: str, tools=TOOLS, tool_choice=None, max_tokens=300) -> dict:
    body = {"model": MODEL, "stream": True, "temperature": 0.3, "stream_options": {"include_usage": True},
            "max_tokens": max_tokens, "messages": [{"role": "system", "content": SYSTEM}, {"role": "user", "content": user}],
            "tools": tools, "chat_template_kwargs": {"enable_thinking": False}}
    if tool_choice:
        body["tool_choice"] = tool_choice
    seen = {"tool_calls": [], "finish": [], "usage_chunks": 0, "text": "", "ids": set(), "citations": 0}
    t0 = time.perf_counter()
    async with httpx.AsyncClient(timeout=60) as http:
        async with http.stream("POST", url, json=body) as r:
            seen["status"] = r.status_code
            async for line in r.aiter_lines():
                if not line.startswith("data:") or line[5:].strip() == "[DONE]":
                    continue
                j = json.loads(line[5:])
                seen["ids"].add(j.get("id"))
                if j.get("usage"):
                    seen["usage_chunks"] += 1
                    seen["usage"] = j["usage"]
                if j.get("citations"):
                    seen["citations"] = len(j["citations"])
                for ch in j.get("choices") or []:
                    d = ch.get("delta") or {}
                    seen["text"] += d.get("content") or ""
                    for tc in d.get("tool_calls") or []:
                        if (tc.get("function") or {}).get("name"):
                            seen["tool_calls"].append(tc["function"]["name"])
                    if ch.get("finish_reason"):
                        seen["finish"].append(ch["finish_reason"])
    seen["ms"] = round((time.perf_counter() - t0) * 1000)
    seen["ids"] = len(seen["ids"])
    seen["leaks"] = {"web_search_call": "web_search" in seen["tool_calls"],
                     "bracket_marker": bool(re.search(r"\[\d+\]", seen["text"]))}
    return seen


async def main() -> None:
    no_search_tools = [t for t in TOOLS if t["function"]["name"] != "web_search"]
    cases = [
        ("timer via layer", LAYER, "Set a timer for five minutes for the tea.", TOOLS, None, 300),
        ("timer direct", DIRECT, "Set a timer for five minutes for the tea.", TOOLS, None, 300),
        ("search question", LAYER, "What's the weather in Hanoi today?", TOOLS, None, 300),
        ("search + timer words", LAYER, "Who won the 2026 F1 title? Then set a two minute timer.", TOOLS, None, 300),
        ("tool_choice none", LAYER, "What's the weather in Hanoi today?", TOOLS, "none", 300),
        ("forced set_timer", LAYER, "Set a timer for ten seconds.", TOOLS, {"type": "function", "function": {"name": "set_timer"}}, 300),
        ("max_tokens 5", LAYER, "Tell me about the Eiffel Tower.", TOOLS, None, 5),
        ("no web_search tool (relay)", LAYER, "Set a timer for five minutes.", no_search_tools, None, 300),
    ]
    for name, url, user, tools, choice, mt in cases:
        r = await run(url, user, tools, choice, mt)
        print(f"{name}: " + json.dumps(r, ensure_ascii=False))


if __name__ == "__main__":
    asyncio.run(main())
