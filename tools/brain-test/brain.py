"""A local test of an LLM "fast brain" on `pai sim` (branch sim-2/brain-test, no PR).

The model has three tools: watch(name, code), run(code), drop(name). Code it writes runs in a
docker container with no network but one unix socket to the sim (sandbox.py). A watch calls
emit(data, important=...): important wakes the brain now; the rest is queued (last 50, oldest
dropped, with a count) and shown to the brain, batched, on the next important wake. A watch or run
that raises, crashes or times out gives the brain an important event with the error's last lines
(scrubbed); at most 3 re-creates of one watch name in 5 minutes. At most 200 model calls a session.
Every wire event (watch created / fired / crashed, publish and who got it) goes to events.jsonl and
the panel (panel.html) from the bus's own records, not from the model's words."""
import argparse, collections, json, os, queue, re, subprocess, sys, threading, time, types
from pathlib import Path

import sandbox

HERE = Path(__file__).resolve().parent
ENV_FILE = Path.home() / "brain-test" / ".env"
MODEL = "qwen/qwen4-35b-a3b"
MAX_CALLS, QUEUE_MAX, RUN_CEILING, QUICK_S, WATCH_MAX = 200, 50, 300, 3, 600  # a run is a background job; 5 min is only its ceiling
SAY_WINDOW, SAY_LIMIT = 60, 30  # runaway guard, no quota: more than one spoken line every 2 s for a full minute stops the session
RECREATES, RECREATE_WINDOW = 3, 300
SYSTEM = """You are the fast brain of a small robot lamp in a simulator, and the lamp is a living thing: it expresses itself with its body, light and
voice together, the way a pet or a person does. There is no limit on how many watches, runs or lines of code you write. You act through four tools.
- watch(name, code): code runs in a sandbox with `pai` and `lamp` (a connected pai.Lamp) and emit(data, important=False).
  Subscribe to topics (lamp.subscribe(topic, fn)), check your own condition, then emit(...). emit(important=True) wakes you
  NOW; important=False is queued and you see it batched at your next wake. A watch ends when its code ends, so its last
  line must be wait_forever() (it keeps the subscriptions alive). A watch that ends, raises or times out stops.
  Start a watch BEFORE the action that will make it fire: a message sent before it is subscribed is lost.
  A message is a dict; room/presence messages look like {"someone": true, "nobody_s": 0}, and arrive on every change and
  often again unchanged: to catch someone coming back, remember the last value and emit only on a change from false to true.
  Example watch:
    last = {"v": None}
    def on(m):
        here = bool(m.get("someone"))
        if here and last["v"] is False: emit({"someone_back": True}, important=True)
        last["v"] = here
    lamp.subscribe("room/presence", on)
    wait_forever()
A slow research helper answers on topics. Ask it, exactly (with run):
    lamp.publish("agent/task", {"id": "t1", "text": "your question"})
It replies on agent/update {"id", "kind": "partial"|"final", "text"} (and an empty kind "idle" every few seconds: ignore it).
Emit partials with important=False and the final with important=True.
Speak, exactly (with run): lamp.call("voice/say", {"text": "one short sentence"}). voice/say is a SERVICE: always lamp.call,
never lamp.publish (a publish makes no sound).
BODY LANGUAGE (pai's own calls, all on `lamp`; use them while you talk, not instead of talking):
- lamp.gesture(name, wait=True): one of nod, headshake, greeting, laugh, shy, stretching (about 3 s each). wait=False starts it and returns at once.
- lamp.move(frames, step_ms=600, name="mine"): a move of your own; frames are [head pitch, head roll, base yaw, shoulder, elbow] in
  degrees from standing, pitch positive up, yaw positive to the lamp's right; it must start and end at [0,0,0,0,0], last 1.5 to 10 s,
  step_ms 40 to 1000, name of a-z, 0-9, - or _. Example (a sway): lamp.move([[0,0,0,0,0],[10,0,20,5,0],[10,0,-20,5,0],[0,0,0,0,0]], step_ms=600, name="sway")
- lamp.light(colour, level, seconds=None, wait=False): the ring; colour one of yellow, red, green, blue, cyan, purple, orange, pink, white, warm; level 1 (dim) to 5.
- lamp.call("voice/say", {"text": "..."}) speaks (a service; it returns when the line has been spoken).
Speech and motion run together when you start the body first with wait=False, or run them in threads, then say the line:
    lamp.light("warm", 4, seconds=8)
    lamp.gesture("greeting", wait=False)
    lamp.call("voice/say", {"text": "Welcome back."})
A run that takes longer than 3 s keeps going as a background job: you get its id, and may stop it with the stop tool. Every run ends by itself after 5 minutes.
Topics: room/presence {"someone": bool, "nobody_s": int}, voice/heard {"text": str, "finished": bool} (a sentence the person said; act on finished=true), tasks/status.
On each wake you may run code, add/replace a watch, or do nothing (answer without a tool) to wait. When nobody is at the
desk, wait with a watch on room/presence rather than speak. Keep code short. Errors reach you as important events."""
TOOLS = [
    {"type": "function", "function": {"name": "watch", "description": "Start or replace a named watch.",
     "parameters": {"type": "object", "properties": {"name": {"type": "string"}, "code": {"type": "string"}}, "required": ["name", "code"]}}},
    {"type": "function", "function": {"name": "run", "description": "Run code that acts on the sim (a background job if it takes over 3 s).",
     "parameters": {"type": "object", "properties": {"code": {"type": "string"}}, "required": ["code"]}}},
    {"type": "function", "function": {"name": "stop", "description": "Stop a background run by its job id (j1, j2, ...).",
     "parameters": {"type": "object", "properties": {"job": {"type": "string"}}, "required": ["job"]}}},
    {"type": "function", "function": {"name": "drop", "description": "Stop a watch.",
     "parameters": {"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}}},
]


class Secrets:
    """The key, the URL and any key-shaped string: scrubbed from everything that is logged or shown.
    ~/brain-test/.env names exactly BRAIN_BASE_URL and BRAIN_API_KEY (BRAIN_ENV_FILE points a test elsewhere)."""
    def __init__(self, path=None):
        path = Path(path or os.environ.get("BRAIN_ENV_FILE") or ENV_FILE)
        self.values, self.url, self.key, self.model = [], None, None, MODEL
        if path.is_file() and path.stat().st_size:
            env = {}
            for line in path.read_text().splitlines():
                if "=" in line and not line.lstrip().startswith("#"):
                    k, v = line.split("=", 1)
                    env[k.strip().removeprefix("export ").strip()] = v.strip().strip("'\"")
            self.url, self.key = env.get("BRAIN_BASE_URL"), env.get("BRAIN_API_KEY")
            self.values = [v for v in (self.url, self.key) if v and len(v) >= 6]
        self.home = str(Path.home())

    def scrub(self, text):
        text = str(text)
        for v in sorted(self.values, key=len, reverse=True):
            text = text.replace(v, "<secret>")
        text = text.replace(self.home, "~")
        text = re.sub(r"/tmp/[^\s'\"]+", "<tmp>", text)
        return re.sub(r"\b(sk|key|tok)[-_][A-Za-z0-9_\-]{12,}\b|\b[A-Za-z0-9_\-]{32,}\b", "<secret>", text)

    def deep(self, v):
        if isinstance(v, str):
            return self.scrub(v)
        if isinstance(v, dict):
            return {k: self.deep(x) for k, x in v.items()}
        if isinstance(v, (list, tuple)):
            return [self.deep(x) for x in v]
        return v


SECRETS = Secrets()


class Log:
    """events.jsonl + a ring of the same records for the panel's late joiners + SSE listeners."""
    def __init__(self, path):
        self.f, self.lock, self.ring, self.listeners = open(path, "a", buffering=1), threading.Lock(), collections.deque(maxlen=400), []

    def __call__(self, _type, **fields):
        rec = {"t": round(time.time(), 2), "type": _type, **{k: SECRETS.deep(v) for k, v in fields.items()}}
        with self.lock:
            self.f.write(json.dumps(rec) + "\n")
            self.ring.append(rec)
            for q in list(self.listeners):
                q.put(rec)
        return rec


class OpenAIModel:
    """An OpenAI-compatible chat model; the URL and key are read in place and never shown."""
    def __init__(self):
        if not (SECRETS.url and SECRETS.key):
            raise SystemExit("no model: ~/brain-test/.env is missing or lacks BRAIN_BASE_URL and BRAIN_API_KEY")
        import urllib.request
        self.urlopen, self.Request = urllib.request.urlopen, urllib.request.Request
        self.tools = TOOLS + ([{"type": "web_search"}] if os.environ.get("BRAIN_WEB_SEARCH") else [])

    def chat(self, messages):
        base = SECRETS.url.rstrip("/")
        url = base if base.endswith("/chat/completions") else base + "/chat/completions"
        body = json.dumps({"model": SECRETS.model, "messages": messages, "tools": self.tools}).encode()
        req = self.Request(url, body, {"Content-Type": "application/json", "Authorization": "Bearer " + SECRETS.key, "User-Agent": "brain-test/1.0"})
        try:
            with self.urlopen(req, timeout=120) as r:
                data = json.load(r)
        except Exception as e:  # an error text can carry the URL: only its kind and status leave here
            raise RuntimeError(f"model call failed: {type(e).__name__} {getattr(e, 'code', '')}") from None
        m = data["choices"][0]["message"]
        calls = [{"id": c["id"], "name": c["function"]["name"], "args": json.loads(c["function"]["arguments"] or "{}")} for c in m.get("tool_calls") or []]
        return {"content": m.get("content") or "", "calls": calls, "usage": data.get("usage", {})}


class FakeModel:
    """A scripted stand-in: steps is a list of functions (wake_text) -> (content, [(tool, args)])."""
    def __init__(self, steps):
        self.steps, self.i = steps, 0

    def chat(self, messages):
        wake = messages[-1]["content"]
        step = self.steps[self.i] if self.i < len(self.steps) else (lambda w: ("", []))
        self.i += 1
        content, calls = step(wake)
        return {"content": content, "calls": [{"id": f"c{self.i}_{j}", "name": n, "args": a} for j, (n, a) in enumerate(calls)],
                "usage": {"prompt_tokens": 0, "completion_tokens": 0}}


class Watch:
    def __init__(self, name, code):
        self.name, self.code, self.proc, self.cleanup, self.topics, self.state, self.t0 = name, code, None, None, [], "starting", time.time()


class Brain:
    def __init__(self, model, sim_port, log):
        self.model, self.port, self.log = model, sim_port, log
        self.events, self.pending, self.dropped = queue.Queue(), collections.deque(maxlen=QUEUE_MAX), 0
        self.watches, self.starts, self.calls, self.stop = {}, collections.defaultdict(list), 0, False
        self.services = {}  # topic -> names of non-watch subscribers (the slow brain on agent/task)
        self.jobs, self.njobs = {}, 0
        self.history, self.lock, self.says = [], threading.Lock(), collections.deque()

    # ---- the bus's own records
    def receivers(self, topic):
        """Who is subscribed to the topic: the running watches, and services such as the slow brain (self.services)."""
        return sorted([w.name for w in self.watches.values() if topic in w.topics and w.state == "running"] + self.services.get(topic, []))

    def wire(self, who, rec):
        kind, topic = rec["wire"], rec["topic"]
        if kind in ("subscribe", "listen"):
            w = self.watches.get(who)
            if w and topic not in w.topics:
                w.topics.append(topic)
            self.log("watch_topics", name=who, topics=w.topics if w else [topic])
        else:
            if kind == "call" and topic == "voice/say":
                now = time.time()
                self.says.append(now)
                while self.says and now - self.says[0] > SAY_WINDOW:
                    self.says.popleft()
                if len(self.says) > SAY_LIMIT:
                    self.log("say_runaway", lines=len(self.says), seconds=SAY_WINDOW)
                    self.stop = True
                    threading.Thread(target=self.shutdown, daemon=True).start()
            self.log("publish", source=who, kind=kind, topic=topic, summary=rec.get("summary", ""), receivers=self.receivers(topic))

    # ---- sandboxed code
    def spawn(self, mode, name, code):
        p, cleanup = sandbox.start(mode, code, self.port)
        return p, cleanup

    def read(self, who, proc, tail, w=None):
        for line in proc.stdout:
            line = line.rstrip("\n")
            try:
                rec = json.loads(line)
            except ValueError:
                tail.append(line)
                continue
            if "wire" in rec:
                self.wire(who, rec)
            elif "emit" in rec:
                e = rec["emit"]
                self.log("fired", name=who, important=e["important"], data=json.dumps(e["data"], default=str)[:200])
                self.events.put(("event", who, e["data"], e["important"]))
            elif "error" in rec:
                tail.extend(rec["error"]["tail"])
                tail.append("KIND:" + rec["error"]["kind"])

    def start_watch(self, name, code):
        now = time.time()
        recent = [t for t in self.starts[name] if now - t < RECREATE_WINDOW]
        if len(recent) > RECREATES:
            self.log("recreate_limit", name=name)
            self.events.put(("error", name, "recreate-limit", [f"{name} was started {len(recent)} times in 5 minutes; it stays stopped"]))
            return f"refused: {name} was re-created {RECREATES} times in 5 minutes"
        self.starts[name] = recent + [now]
        replaced = name in self.watches and self.watches[name].state == "running"
        self.stop_watch(name, quiet=True)
        w = Watch(name, code)
        self.watches[name] = w
        w.proc, w.cleanup = self.spawn("watch", name, code)
        w.state = "running"
        self.log("watch_replaced" if replaced else "watch_created", name=name, topics=[])
        threading.Thread(target=self.babysit, args=(w,), daemon=True).start()
        return "watching " + name

    def babysit(self, w):
        tail = collections.deque(maxlen=40)
        rd = threading.Thread(target=self.read, args=(w.name, w.proc, tail), daemon=True)
        rd.start()
        try:
            w.proc.wait(timeout=WATCH_MAX)
            timed_out = False
        except subprocess.TimeoutExpired:
            timed_out = True
        if w.state == "dropped":
            w.cleanup()
            return
        subprocess.run(["docker", "kill", w.proc.container], capture_output=True)
        w.proc.wait()
        rd.join(2)
        w.cleanup()
        if self.watches.get(w.name) is not w:
            return  # replaced
        if timed_out:
            w.state, kind = "timeout", "timeout"
        elif w.proc.returncode == 0:
            w.state = "ended"
            self.log("watch_ended", name=w.name)
            self.events.put(("event", w.name, "the watch ended", False))
            return
        else:
            w.state, kind = "crashed", "crashed"
        lines = [l for l in tail if not l.startswith("KIND:")][-10:]
        for l in tail:
            if l.startswith("KIND:") and not timed_out:
                kind = l[5:]
        self.log("watch_" + w.state, name=w.name, kind=kind, tail=lines)
        self.events.put(("error", w.name, kind, lines))

    def stop_watch(self, name, quiet=False):
        w = self.watches.get(name)
        if w and w.state == "running":
            w.state = "dropped"
            subprocess.run(["docker", "kill", w.proc.container], capture_output=True)
            if not quiet:
                self.log("watch_dropped", name=name)
            return True
        return False

    def run_code(self, code):
        """A run is a background job. One that ends within QUICK_S answers at once (its printed lines too); a longer one
        keeps going and the brain gets its id, to stop it. RUN_CEILING ends any run; a failure is an important event."""
        self.njobs += 1
        jid = f"j{self.njobs}"
        p, cleanup = self.spawn("run", f"job {jid}", code)
        tail = collections.deque(maxlen=40)
        job = types.SimpleNamespace(id=jid, proc=p, cleanup=cleanup, state="running", tail=tail, done=threading.Event(), result=None, bg=False)
        self.jobs[jid] = job
        threading.Thread(target=self.read, args=(f"job {jid}", p, tail), daemon=True).start()
        threading.Thread(target=self.babysit_job, args=(job,), daemon=True).start()
        if job.done.wait(QUICK_S):
            return job.result
        job.bg = True
        self.log("job_background", job=jid)
        return f"{jid} is running in the background (stop it with stop('{jid}'); it ends by itself after 5 minutes)"

    def babysit_job(self, job):
        try:
            job.proc.wait(timeout=RUN_CEILING)
            timed_out = False
        except subprocess.TimeoutExpired:
            timed_out = True
        if job.state == "stopped":
            job.result = f"{job.id} was stopped"
            job.done.set()
            job.cleanup()
            return
        if timed_out:
            subprocess.run(["docker", "kill", job.proc.container], capture_output=True)
            job.proc.wait()
        time.sleep(0.3)  # the reader drains the last lines
        job.cleanup()
        lines = [l for l in job.tail if not l.startswith("KIND:")][-10:]
        kind = "timeout" if timed_out else "raised"
        for l in job.tail:
            if l.startswith("KIND:") and not timed_out:
                kind = l[5:]
        failed = timed_out or job.proc.returncode != 0
        job.state = "failed" if failed else "done"
        if failed:
            self.log("run_failed", kind=kind, tail=lines, job=job.id)
            job.result = f"run failed ({kind}); the details come as your next wake"
            self.events.put(("error", f"job {job.id}", kind, lines))
        else:
            self.log("job_done", job=job.id)
            job.result = "ran ok" + (": " + " | ".join(lines[-5:]) if lines else "")
            if job.bg:  # it had gone to the background: the brain hears that it finished, not urgently
                self.events.put(("event", f"job {job.id}", "finished" + (": " + " | ".join(lines[-3:]) if lines else ""), False))
        job.done.set()

    def stop_job(self, jid):
        job = self.jobs.get(jid)
        if job and job.state == "running":
            job.state = "stopped"
            self.log("job_stopped", job=jid)
            subprocess.run(["docker", "kill", job.proc.container], capture_output=True)
            return True
        return False

    # ---- the loop
    def wake_text(self, ev):
        kind, who, data, extra = ev
        parts = []
        if self.pending or self.dropped:
            parts.append(f"queued since your last wake ({len(self.pending)} shown, {self.dropped} dropped before them):")
            parts += [f"  - {w}: {d}" for w, d in self.pending]
        self.pending.clear()
        self.dropped = 0
        if kind == "error":
            parts.append(f"IMPORTANT: {who} {extra and 'failed'} ({data}). Last lines:\n" + "\n".join("    " + SECRETS.scrub(l) for l in extra))
        else:
            parts.append(f"IMPORTANT event from {who}: {json.dumps(data, default=str)}")
        return "\n".join(parts)

    def queue_event(self, ev):
        if len(self.pending) == QUEUE_MAX:
            self.dropped += 1
        self.pending.append((ev[1], json.dumps(ev[2], default=str)[:200]))

    def spend(self):
        """One model call for the slow brain, from the same cap."""
        with self.lock:
            if self.calls >= MAX_CALLS:
                return False
            self.calls += 1
            self.log("slow_call", n=self.calls)
            return True

    def wake(self, text, reason):
        """One wake: the model answers; a run that printed something is shown to it at once (up to 3 more calls),
        as a tool loop does. Every call counts toward the cap."""
        self.history.append({"role": "user", "content": SECRETS.scrub(text)})
        for step in range(4):
            if self.calls >= MAX_CALLS:
                self.log("cap", calls=self.calls)
                self.stop = True
                return
            msgs = [{"role": "system", "content": SYSTEM}] + self.history[-24:]
            while len(msgs) > 1 and msgs[1]["role"] == "tool":
                msgs.pop(1)
            try:
                r = SECRETS.deep(self.model.chat(msgs))  # what comes back is scrubbed before it is kept, run or shown
            except RuntimeError as e:
                self.log("model_error", error=str(e))
                self.stop = True
                return
            self.calls += 1
            u = r.get("usage", {})
            self.log("wake", n=self.calls, reason=reason if step == 0 else "tool result", prompt_tokens=u.get("prompt_tokens"),
                     completion_tokens=u.get("completion_tokens"), batch=text.count("\n  - ") if step == 0 else 0,
                     choice=[c["name"] for c in r["calls"]] or ["wait"], said=r["content"][:200])
            asst = {"role": "assistant", "content": r["content"] or None}
            if r["calls"]:
                asst["tool_calls"] = [{"id": c["id"], "type": "function", "function": {"name": c["name"], "arguments": json.dumps(c["args"])}} for c in r["calls"]]
            self.history.append(asst)
            again = False
            for c in r["calls"]:
                a = c["args"]
                self.log("tool_call", tool=c["name"], name=a.get("name", ""), code=a.get("code", "")[:1500])
                if c["name"] == "watch":
                    res = self.start_watch(a.get("name", "watch"), a.get("code", ""))
                elif c["name"] == "run":
                    res = self.run_code(a.get("code", ""))
                    again = again or res.startswith("ran ok:")  # it printed something: the model sees it now
                elif c["name"] == "stop":
                    res = "stopped" if self.stop_job(a.get("job", "")) else "no such running job"
                elif c["name"] == "drop":
                    res = "dropped" if self.stop_watch(a.get("name", "")) else "no such watch"
                else:
                    res = "unknown tool"
                self.history.append({"role": "tool", "tool_call_id": c["id"], "content": SECRETS.scrub(res)})
            if not again:
                return

    def loop(self, first, idle_s=None):
        self.wake(first, "start")
        last = time.time()
        while not self.stop:
            try:
                ev = self.events.get(timeout=0.5)
            except queue.Empty:
                if idle_s and time.time() - last > idle_s:
                    return
                continue
            last = time.time()
            important = ev[0] == "error" or ev[3]
            if not important:
                self.queue_event(ev)
                continue
            self.wake(self.wake_text(ev), "important")

    def shutdown(self):
        for j in list(self.jobs):
            self.stop_job(j)
        for n in list(self.watches):
            self.stop_watch(n, quiet=True)


def start_panel(log, a):
    if a.panel_port:
        import panel
        panel.Tap(a.sim_port, log, SECRETS.scrub)
        panel.serve(log, a.sim_port, a.panel_port)
        print(f"panel: http://127.0.0.1:{a.panel_port}/", flush=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--sim-port", type=int, required=True)
    ap.add_argument("--goal", default="Greet whoever comes back to the desk with one short sentence. Nobody is at the desk now.")
    ap.add_argument("--events", default=str(HERE / "events.jsonl"))
    ap.add_argument("--idle", type=float, default=None)
    ap.add_argument("--panel-port", type=int, default=0, help="serve the wiring panel beside Mirror on this port")
    a = ap.parse_args()
    log = Log(a.events)
    start_panel(log, a)
    brain = Brain(OpenAIModel(), a.sim_port, log)
    try:
        brain.loop(a.goal, a.idle)
    finally:
        brain.shutdown()


if __name__ == "__main__":
    main()
