"""Places and timed sensor inputs for the local simulator. No device or application commands."""

from __future__ import annotations

import json
import re
import time
from pathlib import Path
from typing import Any, Callable

from .testing import FakeBridge

FILES = Path(__file__).with_name("scenes")
ACTIONS = {"arrive", "walk", "sit", "stand", "leave", "talk", "pause", "clap", "knock", "pat", "push", "release"}
WORLD = {"calendar", "build", "email", "review", "agent"}


def number(value: Any, low: float, high: float) -> bool:
    return type(value) in (int, float) and low <= value <= high


def catalog(folder: Path = FILES) -> tuple[dict, dict]:
    """Validate all scripts before advertising controls. Clients select an ID, never a file."""
    places: dict[str, dict] = {}
    moments: dict[str, dict] = {}
    for path in sorted(folder.glob("*.json")):
        item = json.loads(path.read_text(encoding="utf-8"))
        name = path.stem
        if (not re.fullmatch("[a-z0-9]+(-[a-z0-9]+)*", name) or not isinstance(item, dict)
                or not isinstance(item.get("title"), str) or not item["title"].strip()):
            raise ValueError(f"{name}: expected a short name and title")
        item["name"] = name
        if "scene" in item:
            if not isinstance(item["scene"], str) or not isinstance(item.get("events"), list):
                raise ValueError(f"{name}: expected a scene name and an event list")
            moments[name] = item
        else:
            if not isinstance(item.get("people"), list) or "events" in item:
                raise ValueError(f"{name}: expected a place with a list of people")
            if not number(item.get("level_db"), -100, 0) or not number(item.get("light"), 0, 1):
                raise ValueError(f"{name}: invalid sound or light level")
            places[name] = item
    for item in [*places.values(), *moments.values()]:
        name = item["name"]
        duration = item.get("duration_s", 0)
        if name in moments and (item["scene"] not in places or not number(duration, 30, 120)):
            raise ValueError(f"{name}: expected a known scene and 30 to 120 seconds")
        prior = 0
        people = set()
        initial = places[item.get("scene", name)].get("people", [])
        for person in initial:
            if (not isinstance(person, dict) or not isinstance(person.get("id"), str) or not person["id"]
                    or person["id"] in people or not number(person.get("x"), 0, 1)
                    or person.get("pose", "sitting") not in ("sitting", "standing")):
                raise ValueError(f"{name}: invalid person or position")
            people.add(person["id"])
        for event in item.get("events", []):
            if not isinstance(event, dict) or not isinstance(event.get("action"), str):
                raise ValueError(f"{name}: expected an event with an action")
            at, action = event.get("at"), event["action"]
            if not number(at, prior, duration):
                raise ValueError(f"{name}: events must be in time order within the moment")
            prior = at
            if action == "world" and isinstance(event.get("kind"), str) and event["kind"] in WORLD and isinstance(event.get("text"), str):
                continue
            if action == "air" and event.get("value") in ("fresh", "stuffy"):
                continue
            who = event.get("person")
            if action not in ACTIONS or not isinstance(who, str) or not who:
                raise ValueError(f"{name}: invalid action or person at {at}")
            if action == "arrive":
                if who in people or not number(event.get("x"), 0, 1):
                    raise ValueError(f"{name}: invalid arrival at {at}")
                people.add(who)
            elif who not in people:
                raise ValueError(f"{name}: {who} is absent at {at}")
            if action == "leave":
                people.remove(who)
            if action == "walk" and (not number(event.get("x"), 0, 1)
                                     or not number(event.get("seconds"), 0.1, duration - at)):
                raise ValueError(f"{name}: invalid walk at {at}")
            if action == "talk" and (not isinstance(event.get("text"), str) or not event["text"].strip()):
                raise ValueError(f"{name}: missing words at {at}")
    return places, moments


class Player:
    """One playback clock per bridge. The bridge lock also serializes switches and emissions."""

    def __init__(self, bridge: FakeBridge, change: Callable, clock: Callable[[], float] = time.monotonic):
        self.bridge = bridge
        self.change = change
        self.clock = clock
        self.places, self.moments = catalog()
        self.track = self.request = 0
        self.people: dict[str, dict] = {}
        self.events: list[dict] = []
        self.pushers: set[str] = set()
        self.walks: dict[str, tuple[float, float, float, float]] = {}
        bridge.add_topic("sim/scene", kind="latest")
        bridge.add_topic("sim/world", kind="event")
        self.select({"name": "home-morning"})
        bridge.add_service("sim/scenes", self.listing)
        bridge.add_service("sim/scene", self.select)
        bridge.add_service("sim/play", lambda request: self.select(request, play=True))

    def listing(self, request: dict) -> dict:
        def summary(item: dict) -> dict:
            return {key: item[key] for key in ("name", "title", "scene", "duration_s") if key in item}

        return {"scenes": [summary(p) for p in self.places.values()],
                "moments": [summary(m) for m in self.moments.values()]}

    def select(self, request: dict, *, play: bool = False) -> dict:
        name = request.get("name")
        options = self.moments if play else self.places
        if not isinstance(name, str) or name not in options:
            raise ValueError(f"Unknown {'moment' if play else 'scene'}. Choose from {', '.join(options)}")
        speed = request.get("speed", 1)
        if not number(speed, 0.1, 100):
            raise ValueError("Playback speed must be between 0.1 and 100")
        item = options[name]
        with self.bridge.lock:
            self.place = self.places[item["scene"]] if play else item
            self.moment = name if play else None
            self.duration = item["duration_s"] if play else 0
            self.speed = speed
            self.start = self.clock()
            self.elapsed = self.index = 0
            self.events = item.get("events", [])
            self.people.clear()
            self.walks.clear()
            self.pushers.clear()
            self.left = 0
            for person in self.place["people"]:
                self.arrive(person["id"], person["x"])
                self.people[person["id"]]["pose"] = person.get("pose", "sitting")
            self.change({"sense": "air", "value": "fresh"})
            self.keep("eyes/light", {"luma": self.place["light"] * 255})
            self.keep("body/hand", {"pushed": False, "since_us": 0})
            return self.advance(self.start)

    def set_people(self, present: bool) -> None:
        """A manual occupancy change replaces the cast, so retire its pending actions too."""
        with self.bridge.lock:
            self.moment = None
            self.events = []
            self.duration = self.index = self.elapsed = self.left = 0
            self.speed = 1
            self.people.clear()
            self.walks.clear()
            self.pushers.clear()
            self.keep("body/hand", {"pushed": False, "since_us": 0})
            if present:
                self.arrive("guest", 0.5)
            self.advance()

    def arrive(self, who: str, x: float) -> None:
        self.track += 1
        self.people[who] = {"id": who, "track": f"sim-{self.track}", "x": x, "pose": "standing",
                            "speaking": False, "since": self.elapsed}

    def keep(self, topic: str, payload: dict) -> None:
        self.bridge.emit(topic, payload, keep=True)

    def advance(self, now: float | None = None) -> dict:
        with self.bridge.lock:
            now = self.clock() if now is None else now
            elapsed = min(self.duration, max(0.0, (now - self.start) * self.speed))
            while self.index < len(self.events) and self.events[self.index]["at"] <= elapsed:
                event = self.events[self.index]
                self.index += 1
                self.position(event["at"])
                self.apply(event)
                self.readings()
            self.position(elapsed)
            if elapsed >= self.duration and self.moment:
                for person in self.people.values():
                    person["speaking"] = False
                if self.pushers:
                    self.pushers.clear()
                    self.keep("body/hand", {"pushed": False, "since_us": 0})
            self.readings()
            state = {"scene": self.place["name"], "moment": self.moment, "playing": elapsed < self.duration,
                     "elapsed_s": round(elapsed, 3), "speed": self.speed,
                     "people": [dict(person) for person in self.people.values()]}
            self.keep("sim/scene", state)
            return state

    def position(self, elapsed: float) -> None:
        """Interpolate in script time, including steps skipped during accelerated playback."""
        self.elapsed = elapsed
        for who, (start, seconds, origin, target) in list(self.walks.items()):
            fraction = min(1.0, (elapsed - start) / seconds)
            person = self.people[who]
            person["x"] = origin + fraction * (target - origin)
            if fraction == 1:
                person.update(pose="standing", since=start + seconds)
                del self.walks[who]

    def run(self) -> None:
        while not self.bridge._closed.wait(0.1):
            with self.bridge.lock:
                if self.elapsed < self.duration:
                    self.advance()

    def apply(self, event: dict) -> None:
        action = event["action"]
        if action == "world":
            self.bridge.emit("sim/world", {"kind": event["kind"], "text": event["text"], "at": event["at"]})
            return
        if action == "air":
            self.change({"sense": "air", "value": event["value"]})
            return
        who = event["person"]
        if action == "arrive":
            self.arrive(who, event["x"])
            return
        person = self.people[who]
        if action in ("leave", "sit", "stand", "walk"):
            self.walks.pop(who, None)
        if action == "walk":
            self.walks[who] = (self.elapsed, event["seconds"], person["x"], event["x"])
            person.update(pose="walking", since=self.elapsed)
        elif action == "leave":
            del self.people[who]
            if not self.people:
                self.left = self.elapsed
        elif action in ("sit", "stand"):
            if action == "stand" and person["pose"] == "sitting":
                self.bridge.emit("room/stood_up", {"side": "left" if person["x"] < 0.5 else "right",
                                                   "sitting_s": int(self.elapsed - person["since"])})
            person.update(pose="sitting" if action == "sit" else "standing", since=self.elapsed)
        elif action == "talk":
            person["speaking"] = True
            self.request += 1
            self.bridge.emit("voice/heard", {"text": event["text"], "finished": True,
                                              "locale": event.get("locale", "en-US"), "request": self.request})
        elif action == "pause":
            person["speaking"] = False
        elif action in ("clap", "knock"):
            self.change({"sense": "hear", "value": "clap"})
        elif action == "pat":
            self.change({"sense": "touch", "value": "pet"})
        if action in ("push", "release", "leave"):
            if action == "push":
                self.pushers.add(who)
            else:
                self.pushers.discard(who)
            self.keep("body/hand", {"pushed": bool(self.pushers),
                                    "since_us": time.monotonic_ns() // 1000 if self.pushers else 0})

    def readings(self) -> None:
        faces = []
        for person in self.people.values():
            x = max(0.09, min(person["x"], 0.91))
            y = 0.56 if person["pose"] == "sitting" else 0.33
            talking = person["speaking"]
            faces.append({"id": person["track"], "xmin": x - 0.08, "xmax": x + 0.08,
                          "ymin": y - 0.11, "ymax": y + 0.11, "confidence": 1.0, "facing": True, "looking": True,
                          "speaking": {"state": "yes" if talking else "no", "score": 0.1 if talking else 0.0,
                                       "from": "corners"}})
        self.keep("humans/faces/tracked", {"faces": faces})
        self.keep("room/presence", {"someone": True, "nobody_s": 0, "by": "face"} if faces else
                  {"someone": False, "nobody_s": 21 + int(self.elapsed - self.left)})
        speakers = sum(person["speaking"] for person in self.people.values())
        seated = [p["since"] for p in self.people.values() if p["pose"] == "sitting"]
        since = min((p["since"] for p in self.people.values()), default=self.left)
        self.keep("room/activity", {"state": "at_desk" if faces else "away", "for_s": int(self.elapsed - since),
                                    "sitting_s": int(self.elapsed - min(seated)) if seated else 0,
                                    "baseline": bool(seated), "yawns": 0})
        self.keep("room/state", {"state": "busy" if speakers else "quiet", "another_voice": speakers > 1})
        level = self.place["level_db"]
        self.keep("ears/level", {"level_db": max(level, -26) if speakers else level,
                                 "floor_db": level - 2, "own_voice": False})
        now = time.monotonic_ns() // 1000
        recent = self.events[self.index - 1] if self.index else None
        action = recent["action"] if recent and self.elapsed - recent["at"] < 0.5 else ""
        self.keep("ears/classes", {"status": "scored", "model_id": "sim", "own_voice": "clear",
                  "window": {"start_us": now - 100_000, "end_us": now, "completed_us": now, "capture_epoch": 1},
                  "scores": {"speech": float(bool(speakers)), "door": float(action == "knock"),
                             "footsteps": float(bool(self.walks) or action in ("arrive", "leave")), "music": 0.0, "laughter": 0.0}})
