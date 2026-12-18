"""The slow brain as a topic service: agent/task in {id, text}; agent/update out {id, kind: partial|final, text}.
Backed by the same model (web_search, NO lamp tools, so no second key). Its model calls count toward the one cap."""
import threading, time
import pai

TASK, UPDATE = "agent/task", "agent/update"
SYSTEM = "You are a slow research helper for a robot lamp. Answer the task in two or three plain sentences. You have no tools to act on the lamp."


class Slow:
    def __init__(self, port, model, log, spend, scrub=str, receivers=lambda t: []):
        """spend() -> True if a model call is allowed (and counts it); model.chat(messages) -> {"content": ...}."""
        self.lamp, self.model, self.log, self.spend, self.scrub = pai.connect("127.0.0.1", port, timeout=5), model, log, spend, scrub
        self.receivers = receivers
        self.lamp.subscribe(TASK, self.on_task)
        threading.Thread(target=self.keep_topics, daemon=True).start()

    def keep_topics(self):
        """A topic a program makes goes away about 10 s after its last publisher, and a message sent before
        anyone listens is lost: so the service holds both topics open with an empty message, ignored."""
        while True:
            try:
                self.lamp.publish(TASK, {"id": "", "text": ""})
                self.lamp.publish(UPDATE, {"id": "", "kind": "idle", "text": ""})
            except Exception:
                return
            time.sleep(4)

    def say(self, id_, kind, text):
        text = self.scrub(text)
        self.log("publish", source="slow brain", kind="publish", topic=UPDATE, summary=f"{kind}: {text[:50]}", receivers=self.receivers(UPDATE))
        self.lamp.publish(UPDATE, {"id": id_, "kind": kind, "text": text})

    def on_task(self, msg):
        text = next((msg[k] for k in ("text", "task", "question", "prompt", "query") if isinstance(msg.get(k), str) and msg[k]), "")
        if not text:
            return
        threading.Thread(target=self.work, args=(msg.get("id", "t"), text), daemon=True).start()

    def work(self, id_, text):
        self.log("slow_task", id=id_, text=text[:120])
        self.say(id_, "partial", "looking into it")
        if not self.spend():
            return self.say(id_, "final", "no model calls left in this session")
        try:
            r = self.model.chat([{"role": "system", "content": SYSTEM}, {"role": "user", "content": text}])
            self.say(id_, "final", r["content"] or "no answer")
        except Exception as e:  # the fast brain hears of it as a final, not as silence
            self.say(id_, "final", f"the slow brain failed: {type(e).__name__}")
