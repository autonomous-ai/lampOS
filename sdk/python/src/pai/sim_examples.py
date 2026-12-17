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
    "late-check-in",
    "ramen-nearby",
    "visitor-host",
    "delivery",
    "keep-time",
    "wrong-chord",
    "wake-up-call",
    "find-the-way",
    "tune-up",
    "group-photo",
    "share-photo",
    "everyone-smiles",
    "light-chase",
    "cat-photo",
    "off-the-keyboard",
    "precio-y-reparacion",
    "welcome-in",
    "phone-drop-off",
    "painting-story",
    "visita-en-espanol",
    "closing-time",
    "agent-check-in",
    "ask-the-handbook",
    "fresh-air-break",
    "pitch-practice",
    "recipe-steps",
    "onion-check",
    "calorie-coach",
    "candle-story",
    "sunrise-wake",
    "movie-night",
    "doorbell",
    "keep-on-time",
    "night-light",
    "find-the-remote",
    "review-nudge",
}

STORY = (
    "Once, a small lamp lived on a windowsill. Every night it watched the moon cross the sky, "
    "and every night the moon winked back. One night the moon came close and whispered: "
    "thank you for keeping the light on."
)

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
            now = max(self.player.t, getattr(self.player, "reaching", self.player.t))
            self.player.schedule(now + delay, "example", response)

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
        elif moment == "candle-story" and words:
            if "story" in words.lower():
                self.once("candle", 0.6, None, "warm", 1)
                self.once("story", 1.2, None, None, 0, STORY)
            if "night" in words.lower():
                self.once("night", 0.8, "nod", None, 0, "Goodnight. Sweet dreams.")
                self.once("dark", 4, None, "release")
        elif moment == "sunrise-wake":
            if topic == "home/alarm" and data.get("state") == "soon":
                self.once("dawn", 0.8, None, "orange", 1)
            if topic == "home/alarm" and data.get("state") == "due":
                self.once("day", 0.4, None, "white", 5)
            if "morning" in words.lower():
                self.once("hello", 0.8, "greeting", None, 0, "Good morning! It's seven, and the sun is up.")
                self.once("release", 6, None, "release")
        elif moment == "movie-night":
            if "movie" in words.lower():
                self.once("dim", 0.6, "nod", "warm", 1, "Enjoy the film.", None, ("home/scene", {"scene": "movie"}))
            if topic == "media/tv" and data.get("state") == "ended":
                self.once("lights", 1, None, "release", 0, None, None, ("home/scene", {"scene": "normal"}))
        elif moment == "doorbell" and topic == "home/doorbell" and data.get("state") == "ringing":
            seen = data.get("seen", "")
            who = data.get("known")
            line = f"It's {who} at the door." if who else "It's a courier with a parcel at the door."
            if who and "cake" in seen.lower():
                line = f"It's {who} from next door, with a cake!"
            self.once(seen, 0.8, None, None, 0, line)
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
        elif moment == "keep-time":
            if topic == "music/playing" and data.get("state") == "started":
                for bar in range(4):
                    self.once(("bar", bar), 0.2 + bar * 240 / 90, "nod")
            if topic == "music/tempo" and data.get("rushing"):
                self.once("rushing", 0.6, None, None, 0, "You're rushing a little. Back to ninety.")
        elif moment == "wrong-chord" and topic == "music/chord" and data.get("chord") != data.get("expected"):
            self.once("name", 0.6, None, None, 0, "Bar 3 should be C major. Listen.")
            self.once("play", 1.4, "nod", None, 0, None, None, ("music/play", {"bar": data.get("bar"), "chord": data.get("expected")}))
        elif moment == "wake-up-call" and words:
            if "wake-up" in words:
                self.once("book", 0.5, None, None, 0, None, None, ("hotel/wake_up", {"room": "815", "at": "05:45"}))
                self.once("confirm", 0.9, "nod", None, 0, "Done. A wake-up call for room 815 at 5:45.")
            if "breakfast" in words:
                self.once("breakfast", 0.5, None, None, 0, "Breakfast is from 6:30 to 10:00 on the second floor.")
        elif moment == "find-the-way" and words:
            if "design" in words:
                self.once("way", 0.5, "greeting", "warm", 3, "Welcome! Design is on the 2nd floor. Take the lift on your left.")
            if "Thank" in words:
                self.once("release", 0.5, None, "release")
        elif moment == "tune-up" and topic == "music/pitch" and isinstance(data.get("cents"), (int, float)):
            if abs(data["cents"]) > 5:
                self.once("red", 0.3, None, "red", 3)
                self.once("say", 0.6, None, None, 0, "A bit flat. Tighten the A string.")
            else:
                self.once("green", 0.3, "nod", "green", 4, "In tune!")
                self.once("release", 4, None, "release")
        elif moment == "group-photo" and "picture" in words:
            for i, n in enumerate(("Three.", "Two.", "One.")):
                self.once(("count", i), 0.4 + i, None, "warm", 2, n)
            self.once("flash", 3.5, None, "white", 5)
            self.once("snap", 3.7, None, None, 0, None, None, ("photo/take", {"people": 3}))
            self.once("release", 5, "laugh", "release")
        elif moment == "share-photo" and "Send it" in words and "Leo" in words:
            self.once("mia", 0.5, None, None, 0, None, None, ("messages/send", {"to": "Mia", "photo": "booth-0421.jpg"}))
            self.once("leo", 0.7, None, None, 0, None, None, ("messages/send", {"to": "Leo", "photo": "booth-0421.jpg"}))
            self.once("sent", 1, "nod", None, 0, "Sent to Mia and Leo!")
        elif moment == "everyone-smiles" and topic == "photo/faces" and data.get("people"):
            if data.get("smiling") == data.get("people"):
                self.once("flash", 0.3, None, "white", 5)
                self.once("snap", 0.5, "laugh", None, 0, None, None, ("photo/take", {"people": data["people"]}))
            else:
                self.once("ask", 0.5, None, None, 0, "Big smiles, everyone! Say cheese!")
        elif moment == "light-chase" and topic == "pet/cat":
            if data.get("state") == "bored":
                self.once("spot", 0.5, None, "red", 5)
                for i in range(3):
                    self.once(("sweep", i), 1 + i * 3, "headshake")
            if data.get("state") == "tired":
                self.once("rest", 0.3, None, "release")
        elif moment == "cat-photo" and topic == "pet/cat" and data.get("state") == "asleep":
            self.once("photo", 0.6, None, None, 0, None, None, ("photo/take", {"of": "Biscuit"}))
            self.once("send", 1, None, None, 0, None, None, ("messages/send", {"to": "Jo", "text": "Biscuit is napping in her basket.", "photo": "biscuit.jpg"}))
        elif moment == "off-the-keyboard" and topic == "pet/cat" and data.get("where") == "keyboard":
            self.once("notice", 0.4, "headshake")
            self.once("lock", 0.6, None, None, 0, None, None, ("laptop/lock", {"why": "cat"}))
            self.once("ask", 1, None, None, 0, "Biscuit, off you get.")
        elif moment == "precio-y-reparacion" and "cámara" in words:
            self.once("answer", 0.6, "nod", None, 0, "La cámara cuesta 129 dólares. Sí, la reparamos aquí, y la revisión es gratis.")
        elif moment == "welcome-in":
            if topic == "humans/faces/tracked" and data.get("faces"):
                self.once("greet", 0.4, "greeting", "warm", 3, "Hi, welcome in!")
            if "repair" in words:
                self.once("point", 0.5, None, None, 0, "Right here at the counter. The repair bench is on your left.")
        elif moment == "phone-drop-off" and "screen" in words:
            self.once("ticket", 0.5, None, None, 0, None, None, ("shop/ticket", {"item": "phone", "repair": "screen", "price": 79}))
            self.once("quote", 0.8, "nod", None, 0, "A new screen is 79 dollars, ready in about an hour.")
        elif moment == "painting-story" and "story" in words:
            self.once("story", 0.8, "nod", None, 0, "This is Harbour at Dusk, painted by Clara Vos in 1889.")
            self.once("detail", 4, None, None, 0, "Look for the one red sail: it's her signature.")
        elif moment == "visita-en-espanol" and "pintó" in words:
            self.once("answer", 0.6, "nod", None, 0, "Es Puerto al anochecer, pintado por Clara Vos en 1889.")
        elif moment == "closing-time" and topic == "museum/closing" and data.get("in_min"):
            self.once("dim", 0.4, None, "warm", 1)
            self.once("say", 0.8, None, None, 0, "We close in five minutes. Thank you for visiting!")
        elif moment == "keep-on-time" and topic == "work/calendar":
            left = data.get("ends_in_s", 9999)
            if left <= 300:
                self.once("soon", 0.4, None, None, 0, "Five minutes left.")
            if left <= 0:
                self.once("end", 0.4, "nod", None, 0, "That's time. Shall we wrap up?")
        elif moment == "night-light" and topic == "home/motion":
            if data.get("state") == "moving":
                self.once("glow", 0.2, None, "warm", 1)
            if data.get("state") == "still" and "glow" in self.seen:
                self.once("fade", 0.5, None, "release")
        elif moment == "find-the-remote" and words:
            if "remote" in words.lower():
                seen = (self.player.bridge.kept.get("camera/caption") or {}).get("text", "")
                self.once("where", 0.8, None, None, 0, "It's " + seen.split("remote is ")[-1])
            if "thank" in words.lower():
                self.once("welcome", 0.6, "nod", None, 0, "You're welcome. Enjoy the film.")
        elif moment == "review-nudge":
            if topic == "work/review" and data.get("state") == "requested":
                self.deadline = data
            if topic == "room/activity" and data.get("state") != "head_down" and isinstance(self.deadline, dict):
                review, self.deadline = self.deadline, None
                self.once("nudge", 0.5, None, None, 0, f"{review['by']} asked for a review: {review['title']}.")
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
