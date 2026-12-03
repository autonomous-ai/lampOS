# Focus buddy

**Level 6 · Advanced · deploy: it runs on the lamp all day** · `focus-buddy/main.py`, 137 lines

## What you'll see the lamp do

Sit down and settle: its light breathes once, softly. After 25 minutes it stretches itself, and a soft light goes once round the ring: your cue for a break. Take one and come back: a small, proud wiggle and a warm glow. It never speaks, and never nags: no break taken, it lets it be.

## Features it uses

`lm deploy`, `lm apps`, `lm logs -f`, `lm stop`, `lm rm`; topics of its own (`focus/state` it tells, `focus/start` it takes, checked); `room/activity`, `light/request`, moves asked as a skill's.

## Run it

```sh
export LAMP=lamp-xxxx.local
# From the repository root:
lm deploy lampOS/dev/showcase/focus-buddy && lm apps && lm logs focus-buddy -f
lm pub focus/start '{"minutes": 25}'      # a round now
lm echo focus/state                         # what it is doing
lm stop focus-buddy; lm rm focus-buddy
```

## The code

```python
"""Focus buddy: a quiet pomodoro companion that runs on the lamp all day.
- You sit down and settle (2 minutes at the desk): its light breathes once, softly.
- After 25 minutes of focus it stretches itself, and a soft light goes once round the ring: break time.
- Take a break and come back: a small, proud wiggle and a warm glow. Then the next round.
It never speaks, and its moves give way the moment someone talks to the lamp.
Start a round now from your laptop: lm pub focus/start '{"minutes": 25}'
Deploy it from the repository root: lm deploy lampOS/dev/showcase/focus-buddy, then lm apps and
lm logs focus-buddy -f."""
import math
import time

import lamp

SETTLE_MIN, FOCUS_MIN, BREAK_MIN = 2, 25, 2                  # settling in, a round of focus, a real break
BREAK_WAIT_MIN, LONG_AWAY_MIN, GONE_S = 10, 45, 120           # no break taken; a new start; unseen = gone
ROUND_MIN = (0.1, 180)                                       # the rounds focus/start may ask for, in minutes
AT_DESK = ("at_desk", "leaning_in", "head_down")              # room/activity's states at the desk
STRETCH = [[0, 0, 0, 0, 0], [0, 0, 0, 5, 5], [0, 0, 0, 10, 10], [0, 0, 0, 10, 10], [-4, 0, -4, 5, 5], [0, 0, 0, 0, 0]]
PROUD = [[0, 0, 0, 0, 0], [0, 0, 6, 4, 4], [-3, 0, -6, 4, 4], [0, 0, 6, 4, 4], [0, 0, 0, 0, 0]]
seen, asked = {}, {}                                          # the newest of each topic; the round asked for


def fresh(topic, within=3.0):
    message, at = seen.get(topic, (None, 0.0))
    return message if time.monotonic() - at <= within else None


def at_desk():
    activity = fresh("room/activity")
    if activity is not None:
        return activity.get("state") in AT_DESK
    return bool((fresh("room/presence") or {}).get("someone"))


def free():
    """Nobody is talking with the lamp, and it isn't asleep."""
    voice = (fresh("voice/state", float("inf")) or {}).get("state")
    return voice in (None, "resting") and not (fresh("expression/state", 5) or {}).get("asleep")


def glow(colour, seconds, kind):
    """A light of ours over the person's, which lapses by itself; none when their light is off."""
    person, clock = fresh("light/state", 5), (fresh("expression/state", 5) or {}).get("stamp")
    if not person or not person.get("on") or not clock:
        return
    request = {"claim": {"source": "skill:focus-buddy", "priority": "skill", "clock_id": clock["clock_id"],
                         "until_us": clock["at_us"] + int(seconds * 1e6)},
               "light": {"on": True, "colour": colour or person["colour"], "level": person["level"]}}
    if person["level"] >= 2:                     # a breath dips under your level; a pulse rises over it
        request["pattern"] = {"kind": kind, "period_ms": 6000 if kind == "breathe" else 4000,
                              "low": person["level"] - 1}
    lamp.publish("light/request", request)


def move(frames, step_ms):
    """A move of ours, under one name, asked as a skill's: the body ends it the moment someone talks."""
    lamp.call("body/mood", {"move": {"name": "focus-buddy", "step_ms": step_ms, "frames": lamp.move_counts(frames)},
                            "source": "skill:focus-buddy", "priority": "skill"})


def ask(message):
    """A round asked on focus/start, {"minutes": 0.1 to 180}: the newest wins; anything else is let go."""
    minutes = message.get("minutes") if isinstance(message, dict) else None
    if isinstance(minutes, bool) or not isinstance(minutes, (int, float)) or not math.isfinite(minutes) \
            or not ROUND_MIN[0] <= minutes <= ROUND_MIN[1]:
        if not (isinstance(message, dict) and message.get("ready")):  # not our own hello, which made the topic
            print(f'focus/start takes {{"minutes": {ROUND_MIN[0]} to {ROUND_MIN[1]}}}, not {str(message)[:80]}', flush=True)
        return
    asked["minutes"] = float(minutes)


def tell(phase, **more):
    print(time.strftime("%H:%M:%S"), phase, *(f"{k}={v}" for k, v in more.items()), flush=True)
    lamp.publish("focus/state", dict(phase=phase, **more))


def main():
    lamp.connect()
    for name in ("room/activity", "room/presence", "light/state", "expression/state", "voice/state"):
        try:
            lamp.subscribe(name, lambda m, name=name: seen.update({name: (m, time.monotonic())}))
        except lamp.UnknownTopic:                                 # a lamp (or the sim) without it: do without
            print("this lamp has no", name, flush=True)
    lamp.subscribe("body/gesture", lambda m: print("  body:", m["name"], m["state"], m.get("why", ""), flush=True)
                   if m.get("name") == "focus-buddy" else None)
    lamp.publish("focus/start", {"ready": True})                  # makes our command topic, then listens to it
    lamp.subscribe("focus/start", ask, timeout=5)

    phase, since, last_here, here_since, focus_min, by_ask = "away", time.monotonic(), 0.0, None, FOCUS_MIN, False
    tell(phase)
    while True:
        time.sleep(1)
        now, here = time.monotonic(), at_desk()
        last_here, here_since = (now, here_since or now) if here else (last_here, None)
        gone = now - last_here                                    # how long nobody has been at the desk
        try:
            minutes = asked.pop("minutes", None)
            if minutes is not None:                               # a round asked for from the laptop
                focus_min, last_here, phase, since, by_ask = minutes, now, "focus", now, True
                tell(phase, minutes=focus_min, asked=True)
            elif phase == "away" and here:
                phase, since = "settling", now
                tell(phase)
            elif phase in ("settling", "focus") and gone > GONE_S and not by_ask:
                phase = "away"
                tell(phase)
            elif phase == "settling" and now - since >= SETTLE_MIN * 60:
                glow(None, 6, "breathe")                          # one soft breath: I'm with you
                phase, since, focus_min, by_ask = "focus", now, FOCUS_MIN, False
                tell(phase, minutes=focus_min)
            elif phase == "focus" and now - since >= focus_min * 60 and free():
                move(STRETCH, 700)                                # it stretches itself: your cue
                glow(None, 6, "pulse")                            # and a soft light goes once round the ring
                phase, since = "break time", now
                tell(phase)
            elif phase == "break time" and gone >= BREAK_MIN * 60:
                phase, since = "on break", now
                tell(phase)
            elif phase == "break time" and now - since > BREAK_WAIT_MIN * 60:
                phase, since = "focus", now                       # still working: a new round, no nagging
                tell(phase, minutes=focus_min, kept_working=True)
            elif phase == "on break" and here_since and now - here_since >= 3:
                if free():
                    move(PROUD, 450)                              # back from a break: a proud wiggle
                    glow("warm", 8, "breathe")
                phase, since = "settling", now
                tell(phase, back_from_break=True)
            elif phase == "on break" and gone > LONG_AWAY_MIN * 60:
                phase = "away"
                tell(phase, long_break=True)
        except lamp.NotConnected:
            raise                                                 # the lamp starts a deployed program again
        except lamp.LampError as e:
            print("could not:", e, flush=True)


lamp.run(main)                                       # Ctrl-C ends it quietly
```

## How it works

1. A small state machine over `room/activity`: away, settling (2 min), focus (25), break time, on break, back.
2. Each change goes on its own topic `focus/state` (Mirror and `lm echo` show it); `focus/start` starts a round from your laptop: 0.1 to 180 minutes, the newest asked wins, anything else is said and let go.
3. Deployed, the lamp runs it supervised (started again if it ends), and its prints are what `lm logs` shows.

## Try changing

- Longer rounds: `FOCUS_MIN = 50` (default 25). A break counts once you've been away `BREAK_MIN` minutes (default 2): the lamp doesn't time your break, it waits for you to come back.
- Tell another program: a second program that listens to `focus/state` and keeps your day's count.

Its tests, on the kit's fake bridge: `../tests/test_focus_buddy.py` (`pytest tests` in the showcase folder).
