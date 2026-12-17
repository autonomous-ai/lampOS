"""Bundled example reactions, selected only for the kit's own moments."""

from . import testing

QUESTION = "Which environment does the test client read its host from?"


PITCH_QUESTION = "Our build server already posts failures in chat. Why would I pay 199 dollars for a lamp?"

BUNDLED = {
    "focus-timer",
    "desk-greeter",
    "rubber-duck",
    "do-not-disturb",
    "build-light",
    "meeting-sidekick",
    "agent-check-in",
    "ask-the-handbook",
    "fresh-air-break",
    "pitch-practice",
    "recipe-steps",
    "onion-check",
    "calorie-coach",
    "late-check-in", "ramen-nearby", "visitor-host", "delivery",
}

CALORIES = {"salmon": 650, "cake": 350}


def handbook(question, docs):
    """The handbook page sharing the most words with the question, or None when none shares two."""
    words = {w.strip("?.,!'").lower() for w in question.split()} - {"the", "a", "i", "my", "can", "how", "what", "is"}
    best, score = None, 1
    for page in (docs or {}).get("pages", []):
        text = {w.strip("?.,!'").lower() for w in (page.get("title", "") + " " + page.get("text", "")).split()}
        if len(words & text) > score:
            best, score = page, len(words & text)
    return best


class Example:
    """Small local skills. Only the simulator's observations can trigger them."""

    def __init__(self, player):
        self.player = player
        self.seen = set()
        self.deadline = None
        self.sentences = 0

    def once(self, key, delay, *response):
        if key not in self.seen:
            self.seen.add(key)
            self.player.schedule(self.player.t + delay, "example", response)

    def hear(self, topic, data):
        moment = self.player.moment
        words = data.get("text", "") if topic == "voice/heard" and data.get("finished") else ""
        if moment == "build-light" and topic == "work/build":
            if data.get("state") == "running":
                self.once("waiting", 1, None, "blue", 2)
            if data.get("state") == "failed":
                self.once("failed", 1, "shy", "red", 2)
            if data.get("state") == "passed":
                self.once("passed", 1, "laugh", "green", 4)
                self.once("release", 13, None, "release")
        elif moment == "meeting-sidekick" and topic == "work/calendar":
            if data.get("event") == "starts_soon":
                self.once("soon", 1, None, "orange", 3)
            if data.get("event") == "started":
                self.once("call", 1, "greeting", "red", 3)
            if data.get("event") == "ended":
                self.once("end", 1, "nod", "release")
        elif moment == "focus-timer":
            if "focus round" in words:
                self.deadline = self.player.seconds + 1500
                self.once("start", 0.5, "nod", "white", 3, "Twenty-five minutes. Go.")
            if self.deadline and self.player.seconds >= self.deadline:
                self.once("break", 0.25, "stretching", "warm", 4, "Time for a break.")
                if topic == "room/activity" and data.get("state") == "at_desk" and data.get("sitting_s") == 0:
                    self.once("back", 1, "nod", "warm", 3)
        elif moment == "do-not-disturb":
            if "got a minute" in words:
                self.once(
                    "visitor", 0.5, "greeting", "red", 2, "Deep in focus until three. Can you come back later?"
                )
            if "Later" in words:
                self.once("release", 3.3, "nod", "release")
        elif moment == "desk-greeter":
            if topic == "humans/familiar" and data.get("level") == "new":
                self.once(
                    "greet",
                    1.5,
                    "greeting",
                    "warm",
                    3,
                    "Hi! Alex is in the design review in Room 4, until half past three.",
                )
            if "Sam stopped by" in words:
                self.once("message", 0.5, "nod", None, 0, "I will.")
            if topic == "work/calendar" and data.get("event") == "ended" and "message" in self.seen:
                self.once("relay", 1, "nod", None, 0, "Sam stopped by while you were out.")
        elif moment == "agent-check-in":
            if "agent" in words.lower():
                agent = self.player.bridge.kept.get("work/agent") or {}
                self.once("summary", 0.6, "nod", None, 0, agent.get("summary", "The agent hasn't said."))
            if topic == "work/agent" and data.get("state") == "finished":
                self.once("finished", 1, "laugh", "green", 3, "The coding agent finished. " + data.get("summary", ""))
                self.once("release", 7, None, "release")
        elif moment == "ask-the-handbook" and words:
            self.sentences += 1
            page = handbook(words, self.player.bridge.kept.get("work/docs"))
            text = page["text"] if page else "The handbook doesn't say. Try asking IT."
            self.once(self.sentences, 0.6, "nod" if page else "shy", None, 0, text)
        elif moment == "fresh-air-break" and topic == "air/state":
            if data.get("feel") == "stuffy":
                self.once("stuffy", 1, "stretching", "cyan", 2, "The air is getting stale. Time for a short break and some fresh air?")
            if data.get("feel") == "fresh" and "stuffy" in self.seen:
                self.once("fresh", 1, "nod", "release", 0, "Much better. The air is fresh again.")
        elif moment == "pitch-practice" and words:
            self.sentences += 1
            if self.sentences == 1:
                self.once("agree", 0.6, "nod", None, 0, "Sure. I run a team of twelve developers. Go ahead.", "listening")
            if self.sentences == 4:
                self.once("ask", 2.5, None, None, 0, PITCH_QUESTION, "thinking")
            if self.sentences == 5:
                self.once("thanks", 1, "nod", None, 0, "Fair enough. Send me a trial.")
        elif moment == "recipe-steps":
            steps = (self.player.bridge.kept.get("kitchen/recipe") or {}).get("steps", [])
            if words and self.sentences < len(steps):
                step = steps[self.sentences]
                self.sentences += 1
                self.once(self.sentences, 0.6, "nod", None, 0, step["text"])
                if step.get("timer_s"):
                    self.deadline = self.player.seconds + step["timer_s"]
                    self.once(("timer", self.sentences), 0.7, None, "orange", 2)
            if self.deadline and self.player.seconds >= self.deadline:
                self.deadline = None
                self.once(("rang", self.sentences), 0.2, "greeting", "release", 0, "Timer's up. The onion should be soft now.")
        elif moment == "onion-check" and words:
            seen = (self.player.bridge.kept.get("camera/caption") or {}).get("text", "").lower()
            self.sentences += 1
            if "golden" in seen:
                self.once(self.sentences, 1.2, "nod", "green", 3, "Yes, it's done. Soft and golden.")
            else:
                self.once(self.sentences, 1.2, "headshake", None, 0, "Not yet. It's still white. Give it a few more minutes.")
        elif moment == "calorie-coach" and words:
            seen = (self.player.bridge.kept.get("camera/caption") or {}).get("text", "").lower()
            today = self.player.bridge.kept.get("health/today") or {}
            plate = next((kcal for food, kcal in CALORIES.items() if food in seen), 0)
            if plate and self.sentences == 0:
                self.sentences = today.get("eaten_kcal", 0)
            self.sentences += plate
            left = today.get("goal_kcal", 0) - self.sentences
            line = f"About {plate} calories. You have {left} left today." if left >= 0 else f"About {plate}. That's {-left} over today's goal, and that's fine once in a while."
            if left < 100 and left >= 0:
                line = f"About {plate}. That brings you right to today's goal. Enjoy it."
            self.once(seen, 1.2, "nod", None, 0, line)
        elif moment == "late-check-in" and words:
            if "タナカ" in words:
                self.once("greet", 0.5, "greeting", "warm", 3, "こんばんは、タナカ様。お部屋は1204号室です。エレベーターは右手です。")
            if "Wi-Fi" in words:
                self.once("wifi", 0.5, "nod", None, 0, "Wi-Fiは TSUKI-GUEST、パスワードは moonlight24 です。")
            if "おやすみ" in words:
                self.once("night", 0.3, "nod", "release")
        elif moment == "ramen-nearby" and words:
            if "open" in words:
                self.once(
                    "ramen",
                    0.6,
                    "nod",
                    None,
                    0,
                    "Menya Kaze is open until two. Turn left out of the door and walk three minutes. "
                    "It's on the right, under the red lantern.",
                )
            if "thank" in words.lower():
                self.once("bye", 0.3, "greeting")
        elif moment == "visitor-host" and words:
            if "Priya" in words:
                self.once("greet", 0.4, "greeting", "warm", 3)
                self.once("call", 1.2, None, None, 0, None, None, ("phone/call", {"to": "Priya Shah", "about": "Dana Ruiz is at reception"}))
                self.once("tell", 2.5, None, None, 0, "Welcome, Dana. Priya is on her way. Please have a seat on the sofa.")
            if "thanks" in words.lower():
                self.once("release", 1, None, "release")
        elif moment == "delivery" and words:
            if "Marco" in words:
                self.once("thanks", 0.5, "nod", None, 0, "Thank you! I'll let Marco know.")
                self.once(
                    "message",
                    1.2,
                    None,
                    None,
                    0,
                    None,
                    None,
                    ("messages/send", {"to": "Marco Rossi", "text": "A parcel from Lumen Labs is at reception. Keep it upright."}),
                )
            if "leave" in words:
                self.once("leave", 0.5, "nod", None, 0, "Yes, please leave it here on the desk.")
        elif moment == "rubber-duck" and words:
            self.sentences += 1
            if self.sentences == 1:
                self.once("listen", 0.5, None, None, 0, "Go on.", "listening")
            if self.sentences in (2, 3):
                self.once(self.sentences, 0.5, "nod")
            if self.sentences == 4:
                self.once("think", 1.5, None, None, 0, None, "thinking")
                answer = self.player.think({"prompt": words})
                self.once("ask", 3.5, None, None, 0, answer["text"])
            if self.sentences == 5:
                self.once("laugh", 1.2, "laugh")


def respond(bridge, gesture=None, colour=None, level=0, text=None, mood=None, publish=None):
    if publish:
        # As a program publishes: on the bus, where the moment's goals observe it.
        topic, message = publish
        if not any(c["topic"] == topic for c in bridge.channels.values()):
            bridge.add_topic(topic, kind="event")
        bridge.emit(topic, message)
    if mood and getattr(bridge, "body", None):
        bridge.body._mood({"mood": mood, "level": 180})
        if mood == "listening":
            bridge.body.looks({"x": 0.35, "y": 0, "size": 0.2, "turned": 0})
    if gesture and getattr(bridge, "body", None):
        bridge.body.begin_example(gesture)
    if colour:
        until = (
            bridge.kept.get("expression/state", {}).get("stamp", {}).get("at_us", 0) + 86400_000_000
            if level
            else 0
        )
        request = {
            "claim": {"source": "sim-example", "priority": "skill", "until_us": until},
            "light": {"on": True, "colour": colour, "level": level},
        }
        for listener in bridge.on_publish:
            listener("light/request", request)
    if text:
        testing._say(bridge, {"text": text}, wait=False)
