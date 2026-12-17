"""Watch lamp outputs in script time. Never count the room's injected messages as responses."""


def matches(payload, fields):
    return isinstance(payload, dict) and all(
        payload.get(k) in (v if isinstance(v, list) else [v]) for k, v in fields.items()
    )


class Goal:
    def __init__(self, spec, duration):
        self.spec = spec
        self.start = spec.get("from", 0)
        self.end = spec.get("at", spec.get("to", duration))
        self.status = "pending"
        self.count = 0
        self.windows = set()
        self.broken = False

    def observe(self, t, topic, data):
        g = self.spec
        if self.status != "pending" or t < self.start or "same" in g:
            return
        # A gesture finishing on the body clock may belong to an earlier moment.
        if topic == "body/gesture" and (not matches(data, {"state": "began"}) or data.get("name") == "idle"):
            return
        if "never" in g:
            if t < self.end and topic in g["never"]:
                self.broken = True
            return
        topics = g["topic"]
        if topic not in (topics if isinstance(topics, list) else [topics]):
            return
        good = matches(data, g.get("is", {}))
        text = str(data.get("text", "")) if isinstance(data, dict) else ""
        if g.get("question") and not text.rstrip().endswith("?"):
            good = False
        # Spoken answers pass when they name any one of the expected words, in any case.
        if "mentions" in g and not any(word.lower() in text.lower() for word in g["mentions"]):
            good = False
        # Any of these words in what was said or sent (case ignored): a room number, a name, a language's greeting.
        if g.get("words") and not any(w.lower() in str(data.get("text", "")).lower() for w in g["words"]):
            good = False
        if self.count and t < g.get("hold", 0) and not good:
            self.broken = True
        if t <= self.end and good:
            self.count += 1
            for i, (a, b) in enumerate(g.get("windows", [])):
                if a <= t <= b:
                    self.windows.add(i)

    def result(self, t, kept):
        g = self.spec
        if self.status == "pending" and t >= max(self.end, g.get("hold", 0)):
            if "same" in g:
                a, b = g["same"]
                success = a in kept and kept[a] == kept.get(b)
            elif "never" in g:
                success = True
            else:
                low, high = g.get("count", [1, float("inf")])
                success = low <= self.count <= high and len(self.windows) >= g.get("minimum", 0)
            self.status = "met" if success and not self.broken else "missed"
        return {"say": g["say"], "status": self.status}
