"""The model: an OpenAI-compatible streaming chat endpoint (SGLang at :9090 for Qwen4), with tools.

stream() yields ("content", text), ("tool_call", {index, id, name, arguments-fragment}), ("usage", dict),
("finish", reason). One conversation is one append-only message list, so the server's prefix cache reuses
it every turn.
"""
import json
import os

import httpx


class ChatClient:
    def __init__(self, url: str, model: str, key_env: str = "", extra_body=None, timeout_s: float = 30.0):
        self.url = url.rstrip("/") + "/chat/completions"
        self.model = model
        headers = {"User-Agent": "voice-service/0.1"}
        if key_env:
            key = os.environ.get(key_env, "")
            if key:
                headers["Authorization"] = f"Bearer {key}"
        self.extra = extra_body or {}
        self.http = httpx.AsyncClient(headers=headers, timeout=httpx.Timeout(timeout_s, connect=5.0),
                                      limits=httpx.Limits(keepalive_expiry=120))

    async def stream(self, messages, tools=None, tool_choice=None, max_tokens=300, temperature=0.3, extra=None):
        body = {"model": self.model, "messages": messages, "stream": True,
                "temperature": temperature, "stream_options": {"include_usage": True}}
        if max_tokens:
            body["max_tokens"] = max_tokens
        if tools:
            body["tools"] = tools
            if tool_choice:
                body["tool_choice"] = tool_choice
        body.update(self.extra if extra is None else extra)
        async with self.http.stream("POST", self.url, json=body) as r:
            if r.status_code != 200:
                text = (await r.aread()).decode(errors="replace")[:300]
                raise RuntimeError(f"model HTTP {r.status_code}: {text}")
            async for line in r.aiter_lines():
                if not line.startswith("data:"):
                    continue
                data = line[5:].strip()
                if data == "[DONE]":
                    break
                j = json.loads(data)
                if j.get("usage"):
                    yield "usage", j["usage"]
                if j.get("citations"):
                    # A search layer in front of the model sends the pages it searched on the last chunk.
                    yield "citations", j["citations"]
                for ch in j.get("choices") or []:
                    d = ch.get("delta") or {}
                    if d.get("content"):
                        yield "content", d["content"]
                    for tc in d.get("tool_calls") or []:
                        fn = tc.get("function") or {}
                        yield "tool_call", {"index": tc.get("index", 0), "id": tc.get("id"),
                                            "name": fn.get("name") or "", "arguments": fn.get("arguments") or ""}
                    if ch.get("finish_reason"):
                        yield "finish", ch["finish_reason"]

    async def warm(self, messages, tools=None):
        """One 1-token call: fills the prefix cache with the session's system prompt and tools."""
        async for _ in self.stream(messages, tools=tools, max_tokens=1):
            pass

    async def aclose(self):
        await self.http.aclose()


class ScriptedChat:
    """Test stand-in: each call pops the next scripted answer: a string (spoken text) or a list of tool calls
    [{"name":..., "arguments": {...}}]."""

    def __init__(self, script):
        self.script = list(script)
        self.calls = []
        self.choices = []

    async def stream(self, messages, tools=None, tool_choice=None, max_tokens=300, temperature=0.3, extra=None):
        self.calls.append([dict(m) for m in messages])
        self.choices.append(tool_choice)
        self.max_tokens = getattr(self, "max_tokens", []) + [max_tokens]
        self.tools_seen = getattr(self, "tools_seen", []) + [list(tools or [])]
        step = self.script.pop(0) if self.script else "Okay."
        if isinstance(step, dict) and "cite" in step:   # {"say": text, "cite": [...]}: a searched answer
            for w in step["say"].split(" "):
                yield "content", w + " "
            yield "finish", "stop"
            yield "citations", step["cite"]
            return
        if isinstance(step, dict):          # {"say": text, "calls": [...]}: words, then tool calls, one round
            for w in step["say"].split(" "):
                yield "content", w + " "
            for i, c in enumerate(step["calls"]):
                yield "tool_call", {"index": i, "id": f"call_{len(self.calls)}_{i}", "name": c["name"],
                                    "arguments": json.dumps(c.get("arguments", {}))}
            yield "finish", "tool_calls"
            return
        if isinstance(step, str):
            for w in step.split(" "):
                yield "content", w + " "
            yield "finish", "stop"
        else:
            for i, c in enumerate(step):
                yield "tool_call", {"index": i, "id": f"call_{len(self.calls)}_{i}", "name": c["name"],
                                    "arguments": json.dumps(c.get("arguments", {}))}
            yield "finish", "tool_calls"

    async def warm(self, messages, tools=None):
        pass

    async def aclose(self):
        pass
