"""Local scene and playback services, driven by one tick and two clocks."""

from __future__ import annotations

import heapq
import itertools
import time
from copy import deepcopy

from . import sim_examples, sim_files
from .sim_goals import Goal, matches
from .sim_room import Room, distance, facing
from .testing import FakeBridge, _think_fast

WORK = ("work/calendar", "work/build", "work/mail", "work/review", "work/agent", "work/docs")
# Sample world state that moments set and change: kept for late listeners, cleared on every reset.
# camera/caption says in words what the simulated camera shows, standing in for a vision model.
WORLD = (*WORK, "kitchen/recipe", "health/today", "camera/caption")


class Player:
    def __init__(self, bridge: FakeBridge, change, clock=time.monotonic):
        self.bridge = bridge
        self.change = change
        self.clock = clock
        self.places = sim_files.catalog()
        self.seq = itertools.count()
        self.track = self.request = self.seconds = self.run_id = self.own_until = 0
        self.goals = []
        self.example = False
        self.injecting = False
        self.manual = set()
        # A moment a trusted client started (FakeBridge.trust: the simulator's runner, never a program) is judged:
        # while it plays, a program may not send what the room says, nor work the simulator (FakeBridge.refused_*).
        self.judged = False
        self.playing = False
        self.owned = set()  # the topics this moment's own steps and start send
        bridge.judging = lambda: self.playing and self.judged
        bridge.judged_topics = lambda: self.owned | ROOM_SAYS
        for topic in ("sim/scene", "sim/stage", "sim/clock", *WORLD):
            bridge.add_topic(topic, kind="event" if topic == "work/mail" else "latest")
        bridge.add_service("sim/scene", self.scene)
        bridge.add_service("sim/play", self.play)
        bridge.on_publish.append(self.published)
        bridge.on_emit.append(self.observe)
        self.answer = _think_fast  # what think/fast answered before the room: the relay's model, or the stand-in
        for service in bridge.services.values():
            if service["name"] == "think/fast":
                self.answer = service["handler"]
                service["handler"] = self.think
        self.scene({"scene": "home-office-morning"})

    def think(self, req):
        reply = self.answer(req)  # (a relay's model with a key: the room never puts a stand-in in its place)
        if self.moment == "rubber-duck" and self.trusted and "text" in reply:
            return {"text": sim_examples.QUESTION}
        return reply

    def published(self, topic, _data):
        """Silence the room here. The bridge already retains publications according to topic kind."""
        if topic in ("body/hand", "voice/heard", "controls/touch", "controls/pet") or topic.split("/")[0] in (
            "air",
            "eyes",
            "ears",
            "room",
            "humans",
            "world",
            "attention",
            "name",
            "work",
        ):
            with self.bridge.lock:
                self.manual.add(topic)

    def observe(self, topic, data):
        if self.injecting or not isinstance(data, dict):
            return
        if topic == "voice/said":
            self.own_until = self.clock() + 0.85 + 0.05 * len(str(data.get("text", "")))
        if self.goals and self.playing and not self.paused:
            for goal in self.goals:
                goal.observe(self.t, topic, data)

    def send(self, topic, data, keep=False):
        if topic not in self.manual:
            self.bridge.emit(topic, data, keep=keep)
            if self.example and self.playing and isinstance(data, dict):
                self.example.hear(topic, data)

    def keep(self, topic, data):
        self.send(topic, data, True)

    def scene(self, req):
        with self.bridge.lock:
            if not req:
                return {
                    "scene": self.file["name"],
                    "scenes": [{"name": x["name"], "title": x["title"]} for x in self.places.values()],
                }
            name = req.get("scene", req.get("name"))
            if isinstance(name, str) and name in self.places:
                file = self.places[name]
            elif name == 1:
                file = sim_files.load(req, self.places)
                # A custom room cannot run examples, including ones inherited through "in".
                for moment in file["moments"]:
                    moment.pop("example", None)
            else:
                raise ValueError("Unknown scene. Choose from pai sim scene.")
            self.file = file
            self.trusted = file is self.places.get(file["name"])
            self.place = file["place"]
            self.keep("sim/scene", file)
            return self.reset()

    def play(self, req):
        with self.bridge.lock:
            if not req:
                return {
                    "moment": self.moment,
                    "moments": [
                        {k: m[k] for k in ("name", "title", "promise", "lasts", "example") if k in m}
                        for m in self.file["moments"]
                    ],
                }
            if req.get("stop") is True:
                return self.reset()
            if "pause" in req:
                if type(req["pause"]) is not bool or not self.playing:
                    raise ValueError("Play a moment first.")
                self.advance()
                self.paused = req["pause"] and self.playing
                return self.stage()
            m = next((x for x in self.file["moments"] if x["name"] == req.get("moment", req.get("name"))), None)
            if m is None:
                raise ValueError("Unknown moment here. Choose from pai sim play.")
            speed = req.get("speed", 1)
            if not sim_files.number(speed, 0.1) or not speed <= 100:
                raise ValueError("Choose a speed from 0.1 to 100.")
            example = req.get("example", False)
            if (
                type(example) is not bool
                or example
                and (not self.trusted or m["name"] not in sim_examples.BUNDLED)
            ):
                raise ValueError("Only bundled moments have examples.")
            return self.reset(m, speed, example)

    def reset(self, m=None, speed=1, example=False, *, preserve_manual=False):
        if self.example:
            sim_examples.respond(self.bridge, colour="release")
        self.run_id += 1
        if not preserve_manual:
            self.manual.clear()
        self.moment = m["name"] if m else None
        self.playing = bool(m)
        caller = getattr(self.bridge.calling, "client", None)  # (the client whose call this is; none: the simulator's own)
        self.judged = self.playing and (caller is None or caller.trusted)
        self.owned = sent_by(m) if m else set()
        self.paused = False
        self.example = sim_examples.Example(self) if example else None
        self.speed = speed
        self.last = self.clock()
        self.t = self.step = 0
        self.rate = 1
        self.shot = "hero"
        self.caption = ""
        self.lines = []
        self.queue = []
        self.doors = {}
        self.screens = {}
        self.people = {}
        self.hands = set()
        self.goals = []
        self.hand()
        for topic in WORLD:
            if topic not in self.manual:
                self.bridge.kept.pop(topic, None)
        if "light/state" in self.bridge.kept:
            light = {"on": True, "colour": "warm", "level": 2 if self.place["light"]["luma"] < 30 else 1}
            self.keep("light/state", light)
            self.keep("light/drawn", light)
        m = m or {}
        self.duration = m.get("lasts", 0)
        start = m.get("start", {})
        for original in self.place["people"]:
            who = original["id"]
            p = dict(original, **start.get(who, {}))
            spot = p["at"]
            p.update(at=self.place["spots"][spot], away=spot == "away", speaking=False)
            p.setdefault("pose", "stand")
            self.people[who] = p
        self.room = Room(self, start)
        for key, value in start.items():
            if "/" in key:
                self.inject(key, value)
        for s in m.get("steps", self.place.get("rest", [])):
            self.schedule(s["at"], "step", s)
        self.goals = [Goal(g, self.duration) for g in m.get("goals", [])]
        for g in m.get("goals", []):
            self.schedule(max(g.get("at", g.get("to", self.duration)), g.get("hold", 0)), "check", None)
        return self.advance(self.last, True)

    def schedule(self, t, kind, data):
        heapq.heappush(self.queue, (t, next(self.seq), kind, data))

    def hand(self):
        if getattr(self.bridge, "body", None):
            self.bridge.body.held = bool(self.hands)
        self.keep(
            "body/hand", {"pushed": bool(self.hands), "since_us": time.monotonic_ns() // 1000 if self.hands else 0}
        )

    def inject(self, topic, data):
        if not any(c["topic"] == topic for c in self.bridge.channels.values()):
            self.bridge.add_topic(topic, kind="event")
        self.injecting = True
        try:
            self.send(topic, data, topic in WORLD and topic != "work/mail")
        finally:
            self.injecting = False

    def set_people(self, present):
        self.reset(preserve_manual=True)
        self.queue.clear()
        for i, p in enumerate(self.people.values()):
            p["away"] = not present or i != 0
        self.room.absent = self.seconds - 21
        self.room.readings(True)
        self.stage()

    def manual_action(self, action, text=""):
        if self.moment and not self.playing:
            self.reset()
        p = next(iter(self.people.values()), None)
        if p is None:
            raise ValueError("This room has no people.")
        if action == "say" and p["away"]:
            p.update(away=False, at=self.place["spots"].get("chair", [0.5, 0.82, 194]))
        self.apply({"who": p["id"], "do": action, "text": text, "to": "lamp"})
        self.room.readings(True)
        self.stage()

    def apply(self, s):
        op = s.get("do", "shot")
        if "shot" in s:
            self.shot = s["shot"]
        who = s.get("who")
        p = self.people.get(who)
        takes = s.get("takes", 1)
        self.step += 1
        verbs = {
            "sit": "sit down",
            "stand": "stand up",
            "look": "look up",
            "lean": "lean in",
            "pat": "pat the lamp",
        }
        name = p.get("name", who) if p else ""
        # The visitor named "You" is addressed in the second person: "You sit down", "Sam sits down".
        you = name == "You"

        def verb(phrase):
            first, _, rest = phrase.partition(" ")
            if not you:
                first += "es" if first.endswith(("ch", "sh")) else "s"
            return " ".join(x for x in (first, rest) if x)

        line = (name + " " if p else "") + (verb(verbs.get(op, op)) if p else op)
        if op == "if":
            branch = "then" if matches(self.bridge.kept.get(s["topic"]), s["is"]) else "else"
            for item in s[branch]:
                self.schedule(item["at"], "step", item)
        elif op == "clock":
            self.rate = s["rate"]
            self.elapse(s.get("advance", 0))
            line = f"Clock x{self.rate}"
        elif op == "event":
            self.inject(s["topic"], s["message"])
            line = s["topic"] + " " + str(s["message"].get("event", s["message"].get("state", "")))
        elif op == "air":
            self.room.co2 = s["co2_ppm"]
        elif op == "sound":
            self.room.sound(s["kind"], s.get("db", -30), takes)
        elif op == "door":
            self.doors[s.get("name", "door")] = s.get("value", "open")
            self.room.sound("door", -22)
        elif op == "screen":
            self.screens[s.get("name", "screen")] = s.get("value", "on")
        elif op == "walk":
            spots = self.place["spots"]
            a = spots[s["from"]] if "from" in s else p["at"]
            p.update(
                away=False, pose="walk", at=a, move={"from": a, "to": spots[s["to"]], "t0": self.t, "takes": takes}
            )
            p.pop("look", None)
            self.schedule(self.t + takes, "arrive", (who, p["move"], s["to"]))
            line = name + " " + verb("walk") + " to " + {"across": "the desk", "chair": "the chair", "away": "the exit"}.get(
                s["to"], s["to"]
            )
        elif op == "leave":
            p.update(away=True, speaking=False)
            self.hands.discard(who)
            self.hand()
            p.pop("move", None)
        elif op == "say":
            p.update(speaking=True, look=s.get("to", "lamp"))
            self.request += 1
            request = self.request
            p["request"] = request
            line = name + " " + verb("say") + ": " + s["text"]
            if distance(p) <= 3:
                name = s["text"].lower().startswith(("hey lamp", "lamp"))
                if name:
                    self.send("name/heard", {"score": 0.93, "ago_ms": 0})
                close = distance(p) <= 1.5
                self.send(
                    "attention/addressed",
                    {
                        "addressed": close and facing(p),
                        "near": close,
                        "facing_close": close and facing(p),
                        "request": request,
                        "name_score": 0.93 if name else 0,
                    },
                )
                words = s["text"].split()
                for n in range(1, min(len(words), int(takes / 0.6) + 1)):
                    if n * 0.6 < takes:
                        self.schedule(
                            self.t + n * 0.6,
                            "heard",
                            (who, request, " ".join(words[: max(1, int(len(words) * n * 0.6 / takes))]), False),
                        )
            self.schedule(self.t + takes, "heard", (who, request, s["text"], True))
            p["locale"] = s.get("locale", "en-US")
        elif op == "push":
            self.hands.add(who)
            self.hand()
            self.schedule(self.t + takes, "release", who)
        elif op == "pat":
            self.change({"sense": "touch", "value": "pet"})
        elif op in ("clap", "knock", "laugh"):
            self.room.sound(
                "laughter" if op == "laugh" else op,
                {"clap": -12, "knock": -20, "laugh": -25}[op],
                takes,
                distance(p),
            )
        elif op == "look":
            p["look"] = s.get("to", "lamp")
        elif op != "shot":
            p["pose"] = op
            if op == "type":
                p["look"] = "screen"
        self.caption = s.get("caption", line)
        if self.playing:
            self.lines.append(self.caption)
        if not self.moment and "every" in s:
            self.schedule(self.t + s["every"], "step", s)

    def elapse(self, dt):
        self.seconds += dt
        self.room.evolve(dt)

    def position(self, t):
        self.elapse((t - self.t) * self.rate)
        self.t = t
        for p in self.people.values():
            move = p.get("move")
            if move:
                f = min(1, (t - move["t0"]) / move["takes"])
                p["at"] = [a + (b - a) * f for a, b in zip(move["from"], move["to"])]

    def dispatch(self, kind, data):
        if kind == "step":
            self.apply(data)
        elif kind == "arrive":
            who, move, spot = data
            p = self.people[who]
            if p.get("move") is move:
                p.pop("move")
                p.update(at=move["to"], away=spot == "away")
                if p["pose"] == "walk":
                    p["pose"] = "stand"
        elif kind == "release":
            self.hands.discard(data)
            self.hand()
        elif kind == "heard":
            who, request, text, finished = data
            p = self.people[who]
            if request == p.get("request"):
                if finished:
                    p["speaking"] = False
                if distance(p) <= 3 and not p["away"]:
                    self.send(
                        "voice/heard",
                        {"request": request, "text": text, "finished": finished, "locale": p.get("locale", "en-US")},
                    )
        elif kind == "example":
            sim_examples.respond(self.bridge, *data)
        elif kind == "check":
            for goal in self.goals:
                goal.result(self.t, self.bridge.kept)

    def advance(self, now=None, force=False):
        with self.bridge.lock:
            now = self.clock() if now is None else now
            dt = max(0, now - self.last)
            self.last = now
            if self.paused:
                return self.stage()
            if self.moment and not self.playing:
                self.elapse(dt)
                self.room.readings()
                return self.stage()
            target = self.t + dt * self.speed
            if self.playing:
                target = min(self.duration, target)
            while self.queue and self.queue[0][0] <= target:
                t, _, kind, data = heapq.heappop(self.queue)
                self.position(t)
                self.dispatch(kind, data)
                self.room.readings(True)
            self.position(target)
            if self.playing and self.t >= self.duration:
                self.playing = False
                if self.example:
                    sim_examples.respond(self.bridge, colour="release")
                    self.example = None
                self.rate = 1
                self.hands.clear()
                self.hand()
                for p in self.people.values():
                    p["speaking"] = False
            if not self.moment and self.t >= 60:
                self.t -= 60
                self.queue = [(t - 60, n, k, d) for t, n, k, d in self.queue if k != "step"]
                heapq.heapify(self.queue)
                for person in self.people.values():
                    if "move" in person:
                        person["move"]["t0"] -= 60
                self.room.sounds = [(t - 60, k, db) for t, k, db in self.room.sounds]
                for s in self.place.get("rest", []):
                    self.schedule(s["at"], "step", s)
            self.room.readings(force)
            return self.stage()

    def stage(self):
        minutes = int(self.seconds / 60) + 540
        rate = 0 if self.paused else self.speed * self.rate if self.playing else 1
        self.keep(
            "sim/clock",
            {"s": round(self.seconds, 4), "rate": rate, "time": f"{minutes // 60 % 24:02}:{minutes % 60:02}"},
        )
        state = {
            "scene": self.file["name"],
            "moment": self.moment,
            "playing": self.playing,
            "paused": self.paused,
            "speed": self.speed,
            "elapsed_s": round(self.t, 4),
            "duration_s": self.duration,
            "step": self.step,
            "run": self.run_id,
            "lines": list(self.lines),
            "people": deepcopy([p for p in self.people.values() if not p["away"]]),
            "doors": dict(self.doors),
            "screens": dict(self.screens),
            "shot": self.shot,
            "caption": self.caption,
            "goals": [g.result(self.t, self.bridge.kept) for g in self.goals],
        }
        self.keep("sim/stage", state)
        return state

    def run(self):
        while not self.bridge._closed.wait(0.1):
            self.advance()


# What the room says of itself, before it has said it: the people, their words, the camera and the senses. In a
# judged moment a program may not send these (FakeBridge.refused_publish), nor any topic the moment's steps send
# (sent_by). Named one by one: a room's world has topics a program also sends as commands (home/scene), which stay its.
ROOM_SAYS = frozenset((
    *WORK, "kitchen/recipe", "health/today", "camera/caption", "camera/jpeg", "air/state", "attention/addressed",
    "body/hand", "body/joint_states", "controls/pet", "controls/touch", "ears/classes", "ears/level", "ears/sudden",
    "eyes/light", "eyes/near", "humans/faces/tracked", "humans/familiar", "name/heard", "room/activity",
    "room/presence", "room/state", "room/stood_up", "voice/heard", "world/state",
))


def sent_by(moment):
    """Every topic a moment's own steps send (an event, at any depth of its ifs) and its start sets."""
    topics = {key for key in moment.get("start", {}) if "/" in key}
    steps = list(moment.get("steps", []))
    while steps:
        step = steps.pop()
        if not isinstance(step, dict):
            continue
        if isinstance(step.get("topic"), str) and step.get("do") == "event":
            topics.add(step["topic"])
        for branch in ("then", "else"):
            steps.extend(step.get(branch) or [])
    return topics
