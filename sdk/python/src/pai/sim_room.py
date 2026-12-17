"""Turn stage coordinates into the virtual lamp's readings."""

import math
import time

from .testing import STANDING


def distance(p):
    x, z, _ = p["at"]
    return max(0.3, math.hypot(x + 0.42, z + 0.1))


def facing(p):
    x, z, angle = p["at"]
    bearing = math.degrees(math.atan2(-0.42 - x, -0.1 - z))
    return p.get("look") == "lamp" or ("look" not in p and abs((angle - bearing + 180) % 360 - 180) <= 30.01)


def project(p, joints):
    x, z, _ = p["at"]
    d = distance(p)
    yaw = joints[0] - STANDING["position"][0]
    pitch = joints[4] - STANDING["position"][4]
    # Across the desk and in the chair are the two sides of the stage.
    bearing = math.atan2(x, abs(z)) - 0.18
    cx = 0.5 + math.tan(max(-1.5, min(1.5, bearing - yaw))) / (2 * math.tan(math.radians(37.5)))
    height = 0.24 / d
    dy = 0.36 if p["pose"] in ("stand", "stretch", "walk") else -0.06
    cy = 0.5 - (dy / d - pitch) / (2 * math.tan(math.radians(30)))
    if not (0 <= cx <= 1 and 0 <= cy <= 1 and height >= 0.03):
        return None
    return {
        "xmin": max(0, cx - height * 0.32),
        "xmax": min(1, cx + height * 0.32),
        "ymin": max(0, cy - height / 2),
        "ymax": min(1, cy + height / 2),
        "confidence": 1.0,
        "facing": facing(p),
        "looking": facing(p),
        "speaking": {
            "state": "yes" if p["speaking"] else "no",
            "score": 0.1 if p["speaking"] else 0.0,
            "from": "corners",
        },
    }


class Room:
    def __init__(self, player, start):
        self.player = player
        self.air = dict(player.place["air"])
        self.co2 = self.air["co2_ppm"]
        self.tracks = {}
        self.sounds = []
        self.voice = -100
        self.absent = player.seconds - start.get("room/presence", {}).get("nobody_s", 21)
        activity = start.get("you", {}).get("activity", {})
        self.state = activity.get("state")
        self.since = player.seconds - activity.get("for_s", 0)
        self.seat = (
            None if start.get("you", {}).get("at") == "away" else player.seconds - activity.get("sitting_s", 0)
        )
        self.left = None
        self.last = -1
        self.last_air = -5

    def evolve(self, dt):
        r = self.player
        if "open" in r.doors.values():
            self.co2 = 440 + (self.co2 - 440) * math.exp(-dt / 240)
        else:
            n = sum(not p["away"] for p in r.people.values())
            self.co2 = min(10000, self.co2 + n * 5 * dt / self.air["room_m3"])
        calendar = r.bridge.kept.get("work/calendar")
        if isinstance(calendar, dict):
            fields = {
                k: max(0, v - dt)
                for k, v in calendar.items()
                if k in ("starts_in_s", "ends_in_s") and isinstance(v, (float, int))
            }
            if fields:
                r.keep("work/calendar", dict(calendar, **fields))

    def sound(self, kind, db, takes=0.5, d=1):
        r = self.player
        level = db - 20 * math.log10(d)
        self.sounds.append((r.t + takes, kind, level))
        if kind in ("clap", "knock", "door", "slam"):
            r.send(
                "ears/sudden",
                {
                    "peak_db": round(level),
                    "floor_db": r.place["sound"]["floor_db"],
                    "short": True,
                    "loud_ms": 70,
                    "ago_ms": 0,
                },
            )

    def readings(self, force=False):
        from .sim_senses import AIR

        r = self.player
        people = [p for p in r.people.values() if not p["away"]]
        speakers = [p for p in people if p["speaking"]]
        near = [p for p in speakers if distance(p) <= 3]
        if near:
            self.voice = r.seconds
        sound = r.place["sound"]
        floor = sound["floor_db"]
        self.sounds = [s for s in self.sounds if s[0] > r.t]
        levels = [floor + 2] + [db for _, _, db in self.sounds]
        for p in people:
            db = -24 if p["speaking"] else {"walk": -44, "type": -46}.get(p["pose"], -120)
            levels.append(db - 20 * math.log10(distance(p)))
        r.keep(
            "ears/level",
            {"level_db": round(max(levels), 1), "floor_db": floor, "own_voice": r.clock() < r.own_until},
        )
        if force or r.seconds - self.last_air >= 5:
            self.last_air = r.seconds
            ppm = round(self.co2)
            feel = "fresh" if ppm < 800 else "fine" if ppm < 1200 else "stuffy" if ppm < 2000 else "very_stuffy"
            r.keep(
                "air/state",
                dict(AIR, **{k: v for k, v in self.air.items() if k in AIR}) | {"co2_ppm": ppm, "feel": feel},
            )
        if not force and r.clock() - self.last < 0.49:
            return
        self.last = r.clock()
        scores = {"speech": 0.0, "music": 0.0, "laughter": 0.0, "door": 0.0, "footsteps": 0.0}
        scores.update(sound.get("classes", {}))
        for _, kind, _ in self.sounds:
            scores[kind] = {"laughter": 0.7, "speech": 0.9}.get(kind, 0.8)
        if speakers:
            scores["speech"] = 0.93
        if any(p["pose"] == "walk" for p in people):
            scores["footsteps"] = 0.4 if len(people) < 3 else 0.6
        stamp = time.monotonic_ns() // 1000
        r.keep(
            "ears/classes",
            {
                "status": "scored",
                "model_id": "sim",
                "own_voice": "clear",
                "scores": scores,
                "window": {"start_us": stamp - 100000, "end_us": stamp, "completed_us": stamp, "capture_epoch": 1},
            },
        )
        r.keep("eyes/light", {"luma": r.place["light"]["luma"]})
        joints = r.bridge.kept.get("body/joint_states", STANDING)["position"]
        faces = []
        tracks = {}
        known = 0
        for p in people:
            face = project(p, joints)
            if face is None or p.get("extra"):
                continue
            who = p["id"]
            if who not in self.tracks:
                r.track += 1
                self.tracks[who] = f"sim-{r.track}"
            tracks[who] = self.tracks[who]
            faces.append(dict(face, id=tracks[who]))
            known += p.get("known", "new") != "new"
            r.keep("humans/familiar", {"level": p.get("known", "new"), "id": tracks[who]})
        self.tracks = tracks
        r.keep("humans/faces/tracked", {"faces": faces})
        r.keep("eyes/near", {"size": max((f["ymax"] - f["ymin"] for f in faces), default=0)})
        if faces or r.seconds - self.voice < 20:
            self.absent = r.seconds
            presence = {"someone": True, "nobody_s": 0, "by": "face" if faces else "voice"}
        else:
            presence = {"someone": False, "nobody_s": int(r.seconds - self.absent)}
        r.keep("room/presence", presence)
        owner = next((p for p in people if p.get("role") == "owner"), None)
        pose = owner["pose"] if owner else "away"
        state = {"lean": "leaning_in", "type": "head_down", "walk": "away", "away": "away"}.get(pose, "at_desk")
        if state != self.state:
            self.since = r.seconds
            self.state = state
        if state == "away":
            if self.left is None and self.seat is not None:
                self.left = r.seconds
            if self.left is not None and r.seconds - self.left >= 2 and self.seat is not None:
                if self.left > self.seat:
                    r.send("room/stood_up", {"side": "right", "sitting_s": int(self.left - self.seat)})
                self.seat = None
        else:
            self.left = None
            if self.seat is None:
                self.seat = r.seconds
        sitting = int(r.seconds - self.seat) if self.seat is not None and state != "away" else 0
        r.keep(
            "room/activity",
            {
                "state": state,
                "for_s": int(r.seconds - self.since),
                "sitting_s": sitting,
                "baseline": sitting >= 120,
                "yawns": int(pose == "yawn"),
            },
        )
        busy = bool(speakers or scores["speech"])
        world = {
            "people_in_view": len(faces),
            "known_in_view": known,
            "facing_lamp": sum(f["facing"] for f in faces),
            "someone_talking": bool(speakers),
            "talking_to": ("lamp" if facing(speakers[0]) else "each_other") if speakers else "nobody",
            "room": "busy" if busy else "quiet",
            "another_voice": any(p != owner for p in speakers),
        }
        r.keep("world/state", world)
        r.keep("room/state", dict(world, state=world["room"]))
