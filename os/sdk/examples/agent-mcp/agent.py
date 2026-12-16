"""A model drives the lamp's say, look and light through lamp-mcp.

    python agent.py --home ~/.lampos-try --scripted          # no model: proves the wiring
    LAMP_AGENT_KEY=... python agent.py --home ~/.lampos-try \
        --url https://api.deepseek.com/v1 --model deepseek-chat "Greet me warmly"

`--home` is the folder `lamp pair` (or `lamp fake`) used. The model is any
OpenAI-compatible chat endpoint (DeepSeek, Qwen, OpenAI, a local server). Its
key is read from the environment variable named by `--key-env` (default
LAMP_AGENT_KEY) or from a file `--key-file` (mode 0600); it is never printed
and never taken from the command line.

Needs: pip install ./sdk/python ./sdk/mcp   (the `mcp` client comes with lamp-mcp)
"""

import argparse
import asyncio
import json
import os
import shutil
import stat
import sys
import urllib.error
import urllib.request

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

# What the model may use: three acts and one read. Everything else lamp-mcp
# offers stays out of its reach, so a confused model cannot push a skill.
ALLOWED = ("lamp_say", "lamp_look", "lamp_light", "lamp_state")

SYSTEM = (
    "You are the mind of a small desk lamp, and the lamp is your body. "
    "You can light it (lamp_light), turn its head (lamp_look) and speak (lamp_say). "
    "Act the way a living thing would: a few small acts, never a flurry. "
    "If a call is refused, say nothing more about it and do not retry in a loop: "
    "the person always wins. Speak one short sentence at a time. "
    "When you are done, answer in one plain sentence and stop."
)

SCRIPT = [  # --scripted: what a well-behaved model would do, with no model
    ("lamp_light", {"colour": "warm", "for_ms": 3000}),
    ("lamp_look", {"yaw": -25.0, "pitch": 0.0}),  # left is negative yaw
    ("lamp_say", {"text": "Hello from an agent."}),
]


def key_from(env_name: str, key_file: str | None) -> str:
    if key_file:
        mode = os.stat(key_file).st_mode
        if mode & (stat.S_IRWXG | stat.S_IRWXO):
            sys.exit(f"{key_file} is readable by others: chmod 600 it")
        return open(key_file).read().strip()
    key = os.environ.get(env_name, "").strip()
    if not key:
        sys.exit(f"no model key: set {env_name} (or --key-file), or use --scripted")
    return key


def tools_for_model(listed) -> list[dict]:
    return [
        {
            "type": "function",
            "function": {
                "name": tool.name,
                "description": (tool.description or "").strip().split("\n")[0],
                "parameters": tool.inputSchema,
            },
        }
        for tool in listed.tools
        if tool.name in ALLOWED
    ]


def ask_model(url: str, key: str, model: str, messages: list, tools: list) -> dict:
    body = json.dumps({"model": model, "messages": messages, "tools": tools}).encode()
    request = urllib.request.Request(
        url.rstrip("/") + "/chat/completions",
        data=body,
        headers={"Content-Type": "application/json", "Authorization": f"Bearer {key}"},
    )
    try:
        with urllib.request.urlopen(request, timeout=60) as answer:
            return json.load(answer)["choices"][0]["message"]
    except urllib.error.HTTPError as error:
        sys.exit(f"the model endpoint answered {error.code}: {error.read()[:200]!r}")


def said(result) -> str:
    return " ".join(part.text for part in result.content if getattr(part, "text", None))


async def run(args) -> None:
    key = None if args.scripted else key_from(args.key_env, args.key_file)  # before any lamp work
    # Next to this Python first (the venv it was installed in), then PATH.
    here = os.path.join(os.path.dirname(sys.executable), "lamp-mcp")
    command = here if os.path.exists(here) else shutil.which("lamp-mcp")
    if not command:
        sys.exit("lamp-mcp is not installed (pip install ./sdk/mcp)")
    server = StdioServerParameters(command=command, args=["--home", os.path.expanduser(args.home)])
    async with stdio_client(server) as (read, write), ClientSession(read, write) as session:
        await session.initialize()
        listed = await session.list_tools()
        offered = [tool.name for tool in listed.tools]
        print(f"lamp-mcp offers {len(offered)} tools; the model gets {[n for n in offered if n in ALLOWED]}")

        if args.scripted:
            for name, arguments in SCRIPT:
                result = await session.call_tool(name, arguments)
                print(f"{name}({arguments}) -> {said(result)}")
            return

        tools = tools_for_model(listed)
        messages = [{"role": "system", "content": SYSTEM}, {"role": "user", "content": args.task}]
        for _ in range(args.max_turns):
            message = ask_model(args.url, key, args.model, messages, tools)
            messages.append(message)
            calls = message.get("tool_calls") or []
            if not calls:
                print(f"model: {message.get('content', '')}")
                return
            for call in calls:
                name = call["function"]["name"]
                if name not in ALLOWED:
                    outcome = f"{name} is not available"
                else:
                    arguments = json.loads(call["function"].get("arguments") or "{}")
                    result = await session.call_tool(name, arguments)
                    outcome = said(result)
                print(f"{name} -> {outcome}")
                messages.append({"role": "tool", "tool_call_id": call["id"], "content": outcome})
        print(f"stopped after {args.max_turns} model turns")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("task", nargs="?", default="Say hello, with the light warm.")
    parser.add_argument("--home", required=True, help="the folder lamp pair / lamp fake used (LAMPOS_HOME)")
    parser.add_argument("--scripted", action="store_true", help="no model: three fixed calls")
    parser.add_argument("--url", default=os.environ.get("LAMP_AGENT_URL", "https://api.deepseek.com/v1"))
    parser.add_argument("--model", default=os.environ.get("LAMP_AGENT_MODEL", "deepseek-chat"))
    parser.add_argument("--key-env", default="LAMP_AGENT_KEY", help="name of the environment variable holding the key")
    parser.add_argument("--key-file", help="a file (mode 0600) holding the key")
    parser.add_argument("--max-turns", type=int, default=6)
    asyncio.run(run(parser.parse_args()))


if __name__ == "__main__":
    main()
