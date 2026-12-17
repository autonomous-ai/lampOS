"""Watch lamp outputs in script time. Never count the room's injected messages as responses."""

import re


def said(word, text):
    """`word` in `text`, case ignored, as a whole word or number where it begins or ends with a letter or digit of
    the Latin alphabet ("79" is not in "179", "18" not in "1889"), and anywhere in a script without spaces ("です")."""
    edge = "(?<![0-9a-z])" if word[:1].isascii() and word[:1].isalnum() else ""
    tail = "(?![0-9a-z])" if word[-1:].isascii() and word[-1:].isalnum() else ""
    # A number is the whole amount: not the cents of $179.79, not $79.99 or $79,000; $79.00 and a full stop are fine.
    if word[:1].isdigit():
        edge += "(?<![0-9][.,])"
    if word[-1:].isdigit():
        tail += "(?!,[0-9])(?!\\.(?!00(?![0-9]))[0-9])"
    return re.search(edge + re.escape(word.lower()) + tail, text.lower()) is not None



SPELLED = re.compile(r"[a-z](?:[\s,.\-]+[a-z])+")


def spelled(word, text):
    """A word spelled out letter by letter (`"f-r-i"`) in `text` with any separators between its letters: spaces,
    commas, full stops or hyphens ("F R I E N D.", "f, r, i", "F. R. I."), case ignored. False for any other word."""
    if not SPELLED.fullmatch(word.lower()):
        return False
    letters = re.findall(r"[a-z]", word.lower())
    return re.search("(?<![a-z])" + r"[\s,.\-]+".join(letters) + "(?![a-z])", text.lower()) is not None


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
        # "after": only what comes once this topic has been sent (a message with the photo, after the photo).
        self.ready = "after" not in spec

    def observe(self, t, topic, data):
        g = self.spec
        if self.status != "pending" or t < self.start or "same" in g:
            return
        if topic == g.get("after"):
            self.ready = True
        # A gesture finishing on the body clock may belong to an earlier moment.
        if topic == "body/gesture" and (not matches(data, {"state": "began"}) or data.get("name") == "idle"):
            return
        if "never" in g:
            if t < self.end and topic in g["never"]:
                self.broken = True
            return
        topics = g["topic"]
        if topic not in (topics if isinstance(topics, list) else [topics]) or not self.ready:
            return
        good = matches(data, g.get("is", {}))
        text = str(data.get("text", "")) if isinstance(data, dict) else ""
        if g.get("question") and not text.rstrip().endswith("?"):
            good = False
        # Spoken answers pass when they name any one of the expected words, in any case.
        if "mentions" in g and not any(word.lower() in text.lower() for word in g["mentions"]):
            good = False
        # Any of these words in what was said or sent (case ignored): a room number, a name, a language's greeting.
        if g.get("words") and not any(said(w, text) for w in g["words"]):
            good = False
        # None of these words in the goal's window, or it is missed: a maths hint must not give the answer, a spelling
        # hint must not spell the word, with any separators between its letters.
        if t <= self.end and any(said(w, text) or spelled(w, text) for w in g.get("not_says", [])):
            self.broken = True
            good = False
        if self.count and t < g.get("hold", 0) and not good:
            self.broken = True
        if t <= self.end and good:
            self.count += 1
            # Each window runs from its start up to, not including, its end: a shared boundary is the next window's.
            for i, (a, b) in enumerate(g.get("windows", [])):
                if a <= t < b:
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
