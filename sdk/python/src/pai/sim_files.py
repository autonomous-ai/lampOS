"""Load local, data-only scenes. A client sends JSON, never a path for the server to open."""

from __future__ import annotations

import json
import math
import re
from copy import deepcopy
from pathlib import Path

FILES = Path(__file__).with_name("scenes")
if not FILES.is_dir() or not (FILES / "open-office.json").exists():
    FILES = Path(__file__).resolve().parents[3] / "scenes"

LIMIT = 65536
PEOPLE = {
    "walk",
    "sit",
    "stand",
    "leave",
    "say",
    "look",
    "type",
    "stretch",
    "lean",
    "wave",
    "nod",
    "clap",
    "knock",
    "pat",
    "push",
    "drink",
    "yawn",
    "laugh",
    "squat",
    "plank",
    "read",
    "write",
}
ROOM = {"sound", "event", "air", "door", "screen", "clock", "shot", "if"}


def read(path: Path) -> dict:
    with path.open("rb") as file:
        data = file.read(LIMIT + 1)
    if len(data) > LIMIT:
        raise ValueError("Scene files can use up to 64 KB.")
    return json.loads(data.decode("utf-8"))


def check(ok):
    if not ok:
        raise ValueError("Invalid scene data.")


def clean(value, depth=0):
    check(depth < 20)
    if isinstance(value, dict):
        return {clean(k, depth + 1): clean(v, depth + 1) for k, v in value.items()}
    if isinstance(value, list):
        return [clean(v, depth + 1) for v in value]
    if type(value) in (float, int):
        check(math.isfinite(value))
        return max(-86400, min(value, 86400))
    if isinstance(value, str):
        check("://" not in value and not any(ord(c) < 32 for c in value))
    return value


TOPIC = re.compile("[a-z][a-z0-9_]{0,31}(/[a-z][a-z0-9_]{0,31})*")


def topic(t):
    """A name the bridge takes for a topic (pai's own rule): a goal or event on another could never be met."""
    return isinstance(t, str) and len(t) <= 96 and TOPIC.fullmatch(t)


def number(x, low=0):
    return type(x) in (float, int) and x >= low


def valid_id(s):
    return isinstance(s, str) and re.fullmatch("[a-z0-9]+(-[a-z0-9]+)*", s)


def validate(file):
    check(
        type(file["scene"]) is int
        and file["scene"] == 1
        and valid_id(file["name"])
        and isinstance(file["title"], str)
    )
    p = file["place"]
    spots = p["spots"]
    check(
        "away" in spots
        and all(isinstance(v, list) and len(v) == 3 and all(number(x, -1000) for x in v) for v in spots.values())
    )
    for person in p["people"]:
        check(not ({"move", "speaking", "away", "request"} & person.keys()))
        check(all(isinstance(person.get(k, ""), str) for k in ("name", "pose", "role", "known")))
    people = {x["id"] for x in p["people"]}
    check(len(people) == len(p["people"]) <= 12 and all(valid_id(x) for x in people))
    check(all(x["at"] in spots for x in p["people"]))
    check(len(p.get("props", [])) <= 200)
    for prop in p.get("props", []) + p.get("extras", []):
        check(isinstance(prop["kind"], str))
        if "count" in prop:
            prop["count"] = max(1, min(40, int(prop["count"])))
    for obj, k, lo, hi in [
        (p["light"], "luma", 0, 255),
        (p["sound"], "floor_db", -100, 0),
        (p["air"], "room_m3", 1, 10000),
        (p["air"], "co2_ppm", 0, 10000),
    ]:
        obj[k] = max(lo, min(hi, obj[k]))
    check(isinstance(p["sound"].get("classes", {}), dict))
    check(re.fullmatch("([01][0-9]|2[0-3]):[0-5][0-9]", p.get("time", "09:00")))

    def steps(items, end, start=0):
        for s in items:
            op = s.get("do", "shot")
            check(number(s["at"], start) and s["at"] <= end and (op in PEOPLE or op in ROOM))
            start = s["at"]
            check(number(s.get("takes", 1), 0.1) and number(s.get("every", 1), 1))
            check(all(isinstance(s.get(k, ""), str) for k in ("who", "name", "shot", "caption")))
            if op in PEOPLE:
                check(s["who"] in people)
            if op == "walk":
                check(s["to"] in spots and s.get("from", "away") in spots)
            if op == "say":
                check(isinstance(s["text"], str) and s["text"].strip() and len(s["text"]) <= 2048)
                check(isinstance(s.get("locale", "en-US"), str))
            if op == "clock":
                check(number(s["rate"], 0.01) and s["rate"] <= 300 and number(s.get("advance", 0)))
            if op == "sound":
                check(isinstance(s["kind"], str) and number(s.get("db", -30), -120))
            if op == "air":
                check(number(s["co2_ppm"]))
            if op in ("if", "event"):
                check(topic(s["topic"]) and not s["topic"].startswith("sim/"))
                if op == "if":
                    check(isinstance(s["is"], dict))
                    for branch in ("then", "else"):
                        steps(s[branch], end, start)
                else:
                    check(isinstance(s["message"], dict))

    steps(p.get("rest", []), 60)
    names = set()
    for m in file.get("moments", []):
        check(valid_id(m["name"]) and m["name"] not in names and isinstance(m["title"], str))
        names.add(m["name"])
        check(number(m["lasts"], 0.1) and m["lasts"] <= 3600)
        check(isinstance(m["steps"], list) and isinstance(m.get("goals", []), list))
        for k, v in m.get("start", {}).items():
            check(isinstance(v, dict) and (k in people or "/" in k and not k.startswith("sim/")))
            if k in people:
                check(isinstance(v.get("pose", ""), str))
                check(v.get("at", "away") in spots and not (v.keys() - {"at", "pose", "activity"}))
                for key in ("for_s", "sitting_s"):
                    check(number(v.get("activity", {}).get(key, 0)))
            if k == "room/presence":
                check(number(v.get("nobody_s", 0)))
        steps(m["steps"], m["lasts"])
        for g in m.get("goals", []):
            check(isinstance(g["say"], str) and isinstance(g.get("is", {}), dict))
            check(all(number(g.get(k, 0)) for k in ("from", "to", "at", "hold", "minimum")))
            check(g.get("from", 0) <= g.get("at", g.get("to", m["lasts"])) <= m["lasts"])
            check(g.get("hold", 0) <= m["lasts"])
            for a, b in [g.get("count", [1, 1]), *g.get("windows", [])]:
                check(number(a) and number(b, a))
            if "same" in g:
                check(len(g["same"]) == 2 and all(isinstance(x, str) for x in g["same"]))
            check(any(k in g for k in ("topic", "same", "never")))
            named = g.get("topic", "voice/said")
            named = named if isinstance(named, list) else [named]
            check(all(topic(t) for t in named + g.get("never", []) + ([g["after"]] if "after" in g else [])))
            check(isinstance(g.get("never", []), list))
            check(isinstance(g.get("mentions", []), list) and all(isinstance(x, str) for x in g.get("mentions", [])))
            check(isinstance(g.get("words", []), list) and all(isinstance(w, str) and w for w in g.get("words", [])))
            # Words that must not be said in the goal's window: a hint that gives the answer misses.
            check(isinstance(g.get("not_says", []), list) and all(isinstance(w, str) and w for w in g.get("not_says", [])))


def load(data, places):
    try:
        check(len(json.dumps(data, ensure_ascii=False, separators=(",", ":"), allow_nan=False).encode()) <= LIMIT)
        item = clean(data)
        check(type(item["scene"]) is int and item["scene"] == 1)
        if "in" in item:
            check(isinstance(item["moments"], list))
            base = deepcopy(places[item["in"]])
            base["moments"].extend(item["moments"])
            item = base
        elif "like" in item:
            base = deepcopy(places[item["like"]]["place"])
            for key, v in item["place"].items():
                if isinstance(v, dict) and isinstance(base.get(key), dict):
                    base[key].update(v)
                else:
                    base[key] = v
            item["place"] = base
        item.setdefault("moments", [])
        check(isinstance(item["moments"], list))
        validate(item)
        return item
    except (KeyError, AttributeError, TypeError, ValueError, OverflowError, RecursionError) as error:
        raise ValueError("Invalid scene. Check the place, people, steps and goals.") from error


def catalog(folder=FILES):
    files = [read(path) for path in sorted(folder.glob("*.json"))]
    places = {}
    for data in sorted(files, key=lambda d: 2 if "in" in d else int("like" in d)):
        item = load(data, places)
        places[item["name"]] = item
    return places
