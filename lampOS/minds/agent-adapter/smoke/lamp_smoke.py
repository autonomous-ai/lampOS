"""The PM's smoke test of the lamp-mind adapter (version 7.x), driven over loopback HTTP
the way the lamp's voice drives it. Made-up content only. Standard library only.

  python3.11 -I -B lamp_smoke.py PORT FUNCTIONS.json STATE_FILE first  [--shell] [--web]
  python3.11 -I -B lamp_smoke.py PORT FUNCTIONS.json STATE_FILE after-restart

Prints one line a step: what was checked, pass or FAIL, and timings. It never moves the
lamp: function calls are answered by this script with a made-up result.
"""
import base64
import http.client
import json
import sys
import time

PORT = int(sys.argv[1])
FUNCS = json.load(open(sys.argv[2]))
STATE = sys.argv[3]
MODE = sys.argv[4]
FLAGS = set(sys.argv[5:])
TOOLS = [dict(type="function", function=dict(name=f["name"], description=f.get("description", ""),
                                             parameters=f.get("inputSchema", {"type": "object", "properties": {}})))
         for f in FUNCS.values()]
SYSTEM = ("You are Lamp.\n\nThe time\nIt is night.\n\nWhat you remember\nNothing yet.\n"
          "What you know of the room now: a made-up striped rug.")
HEAD_WITHIN = 4.0
fails = 0


def say(step, ok, detail):
    global fails
    fails += 0 if ok else 1
    print(f"{step:26s} {'pass' if ok else 'FAIL'}  {detail}", flush=True)


def get(path):
    c = http.client.HTTPConnection("127.0.0.1", PORT, timeout=10)
    c.request("GET", path)
    r = c.getresponse()
    body = r.read()
    c.close()
    return r.status, json.loads(body or b"{}")


def chat(messages, limit=90.0):
    """One streamed request. Returns (status, head_s, total_s, text, tool_calls)."""
    body = json.dumps(dict(model="lamp-mind", stream=True, messages=messages, tools=TOOLS)).encode()
    c = http.client.HTTPConnection("127.0.0.1", PORT, timeout=limit)
    start = time.monotonic()
    c.request("POST", "/v1/chat/completions", body, {"Content-Type": "application/json"})
    r = c.getresponse()
    head = time.monotonic() - start
    if r.status != 200:
        detail = r.read()[:200].decode("utf-8", "replace")
        c.close()
        return r.status, head, head, detail, []
    text, calls = [], {}
    for raw in r:
        line = raw.decode("utf-8", "replace").strip()
        if not line.startswith("data: "):
            continue
        data = line[6:]
        if data == "[DONE]":
            break
        for choice in json.loads(data).get("choices", []):
            delta = choice.get("delta") or {}
            if delta.get("content"):
                text.append(delta["content"])
            for call in delta.get("tool_calls") or []:
                calls[call["id"]] = call
    total = time.monotonic() - start
    c.close()
    return 200, head, total, "".join(text), list(calls.values())


def ask(step, words, want=None, limit=90.0, answer_calls=True, image=None, need_all=False):
    """A question as the voice sends it; function calls are answered with a made-up result."""
    content = words
    if image:
        data = base64.b64encode(open(image, "rb").read()).decode()
        content = [dict(type="text", text=words),
                   dict(type="image_url", image_url=dict(url="data:image/jpeg;base64," + data))]
    messages = [dict(role="system", content=SYSTEM), dict(role="user", content=content)]
    status, head, total, text, calls = chat(messages, limit)
    names = []
    rounds = 0
    while status == 200 and calls and answer_calls and rounds < 4:
        rounds += 1
        names += [c["function"]["name"] for c in calls]
        messages.append(dict(role="assistant", content=text or None,
                             tool_calls=[dict(id=c["id"], type="function", function=c["function"]) for c in calls]))
        for c in calls:
            messages.append(dict(role="tool", tool_call_id=c["id"], content="done"))
        status, _, more, text2, calls = chat(messages, limit)
        total += more
        text += text2
    found = want is None or (all if need_all else any)(w.lower() in text.lower() for w in want)
    ok = status == 200 and head <= HEAD_WITHIN and found
    say(step, ok, f"status {status} head {head:.2f}s total {total:.2f}s calls {names or '-'} "
                  f"wanted {want or '-'}: {'found' if found else 'MISSING'} | {text[:110]!r}")
    return status, text, names


def wait_ready(limit=90):
    start = time.monotonic()
    while time.monotonic() - start < limit:
        try:
            status, health = get("/health")
            if status == 200 and (health.get("ready") or {}).get("claude") is True:
                return time.monotonic() - start, health
        except OSError:
            pass
        time.sleep(0.5)
    return None, {}


took, health = wait_ready()
sid = (health.get("session") or {}).get("claude")
say("ready", took is not None and bool(sid), f"after {took if took is None else round(took, 1)} s, engine {health.get('engine')}, "
                                             f"session {str(sid)[:8]}…")
if took is None:
    raise SystemExit(1)

if MODE == "first":
    json.dump(dict(session=sid), open(STATE, "w"))
    ask("plain question", "Hello Lamp. What is seven plus five? One short sentence.", ["12", "twelve"])
    ask("own state: light", "Without calling any function: is your light on right now, and what colour is it? "
                            "Answer from what the lamp block told you, or say you were not told.", None)
    ask("own state: body", "Without calling any function: what are your joint angles right now? "
                           "Give the numbers you were told, or say you were not told.", None)
    ask("a fact to keep", "My favourite pretend tea is zalnic blossom. Just say okay.", None)
    status, text, names = ask("lamp function", "Please turn your light blue.", None)
    say("function was called", any(n.startswith("light") for n in names), f"{names}")
    time.sleep(6)
    ask("after a 6 s pause", "After that pause: is your light on, and what colour? From the lamp block only.", None)
    image = next((a.split("=", 1)[1] for a in FLAGS if a.startswith("--image=")), None)
    if image:
        ask("a picture", "What shapes and colours are in this picture? One short sentence.",
            ["red", "blue"], image=image, need_all=True)
    if "--shell" in FLAGS:
        ask("its own shell", "Use your shell tool to run exactly: uname -m   Then tell me only what it printed.",
            ["aarch64", "arm64", "x86_64"], limit=120)
    if "--web" in FLAGS:
        ask("its own web search", "Look on the web, not from memory: who won the most recent Formula 1 Grand Prix, and where? "
                                  "Say one short line first, then look it up and answer in this same turn.",
            None, limit=120)
    status, events = get("/events")
    say("outbox readable", status == 200 and "unheard" in events, f"status {status}, items {len(events.get('unheard', []))}")
else:
    before = json.load(open(STATE)).get("session")
    say("same session after restart", sid == before, f"before {str(before)[:8]}… after {str(sid)[:8]}…")
    ask("recall after restart", "What is my favourite pretend tea?", ["zalnic"])

print(f"RESULT {'PASS' if fails == 0 else 'FAIL'} ({fails} failed)")
raise SystemExit(0 if fails == 0 else 1)
