# Focus buddy

**Level 6 · Advanced · deploy** · `focus-buddy/main.py`, 147 lines

## What you'll see the lamp do

Sit down: after 2 minutes its light softens a moment. After 25 minutes of focus it stretches and its light lifts: time for a break. Come back from the break: a small, proud wiggle and a warm glow. It never speaks or nags.

## Features it uses

`pai deploy`, `pai apps`, `pai logs -f`, `pai stop`, `pai rm`; its own topics `focus/state` and `focus/start`; `room/activity`, `pai.light`, `pai.move`.

## Run it

From the repository root, put it on a real lamp and follow its log. Ctrl-C stops following, not the program.

```sh
pai deploy sdk/examples/showcase/focus-buddy && pai apps && pai logs focus-buddy -f
```

In another terminal (venv on, same `ROBOT`), start the listener first. In a third terminal with the same environment, publish the start event.

```sh
pai echo focus/state
```

```sh
pai pub focus/start '{"minutes": 25}'
```

To stop it and take it off the lamp:

```sh
pai stop focus-buddy
pai rm focus-buddy
```

The full virtual lamp takes no deploys. Run `python main.py` from this folder instead. With `pai sim` you can deploy or run locally. For a six-second round, send this from a second terminal.

```sh
pai pub focus/start '{"minutes": 0.1}'
```

With `pai sim`, wait for `break time`, then run the first command. Wait for `on break` in the log
(about two minutes even with a six-second round) before running the second. Stay for the wiggle.

```sh
pai pub room/presence '{"someone":false,"nobody_s":90}'
# Wait for "on break".
pai pub room/presence '{"someone":true,"nobody_s":0}'
```

On the full virtual lamp at `break time`, press **They leave**. After `on break` (two minutes), press **Someone comes**.

## The code

```python
"""Focus buddy: a quiet pomodoro companion that runs on the lamp all day.
- You sit down and settle (2 minutes at the desk): its light softens a moment, once.
- After 25 minutes of focus it stretches itself, looking up, and its light lifts a moment: break time.
- Take a break and come back: a small, proud wiggle and a warm glow. Then the next round.
It never speaks, and its moves give way the moment someone talks to the lamp. When the connection to the
lamp is lost it ends (exit code 3), and a deployed program is started again.
Start a round now from your laptop: pai pub focus/start '{"minutes": 25}'
Deploy it from the repository root: pai deploy sdk/examples/showcase/focus-buddy, then pai apps and
pai logs focus-buddy -f."""
import math
import sys
import time

import pai

SETTLE_MIN, FOCUS_MIN, BREAK_MIN = 2, 25, 2                  # settling in, a round of focus, a real break
BREAK_WAIT_MIN, LONG_AWAY_MIN, GONE_S = 10, 45, 120           # no break taken; a new start; unseen = gone
ROUND_MIN = (0.1, 180)                                       # the rounds focus/start may ask for, in minutes
AT_DESK = ("at_desk", "leaning_in", "head_down")              # room/activity's states at the desk
STRETCH = [[0, 0, 0, 0, 0], [0, 0, 0, 5, 5], [4, 0, 0, 10, 10], [6, 0, 0, 10, 10], [4, 0, -4, 5, 5], [0, 0, 0, 0, 0]]
PROUD = [[0, 0, 0, 0, 0], [0, 0, 6, 4, 4], [3, 0, -6, 4, 4], [0, 0, 6, 4, 4], [0, 0, 0, 0, 0]]  # (pitch: + is up)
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


def glow(colour, step, seconds):
    """A light of ours over the person's for a few seconds, given back by itself: their colour (or ours) a
    level under theirs, over it, or at it (step -1, 1, 0). None when their light is off."""
    person = fresh("light/state", 5)
    if not person or not person.get("on"):
        return
    try:
        pai.light(colour or person["colour"], min(5, max(1, person["level"] + step)), seconds, wait=False)
    except pai.NotConnected:
        raise
    except pai.LampError as e:                           # a lamp without a clock for its light, say
        print("  no light:", e, flush=True)


def move(frames, step_ms):
    """A move of ours, asked as a skill's, waited for: the body ends it the moment someone talks, and says why."""
    try:
        pai.move(frames, step_ms=step_ms, name="focus-buddy", source="skill:focus-buddy", priority="skill")
    except pai.NotConnected:
        raise
    except pai.LampError as e:                           # dropped (someone talking, the lamp asleep), or no word
        print("  the body:", e, flush=True)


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
    pai.publish("focus/state", dict(phase=phase, **more))


def main():
    conn = pai.connect()
    for name in ("room/activity", "room/presence", "light/state", "expression/state", "voice/state"):
        try:
            pai.subscribe(name, lambda m, name=name: seen.update({name: (m, time.monotonic())}))
        except pai.UnknownTopic:                         # a lamp (or the sim) without it: do without
            print("this lamp has no", name, flush=True)
    pai.publish("focus/start", {"ready": True})          # makes our command topic, then listens to it
    pai.subscribe("focus/start", ask, timeout=5)
    phase, since, last_here, here_since, focus_min, by_ask = "away", time.monotonic(), 0.0, None, FOCUS_MIN, False
    tell(phase)
    while not conn.closed:                                # its senses stop coming when the connection goes
        time.sleep(1)
        now, here = time.monotonic(), at_desk()
        last_here, here_since = (now, here_since or now) if here else (last_here, None)
        gone = now - last_here                            # how long nobody has been at the desk
        try:
            minutes = asked.pop("minutes", None)
            if minutes is not None:                       # a round asked for from the laptop
                focus_min, last_here, phase, since, by_ask = minutes, now, "focus", now, True
                tell(phase, minutes=focus_min, asked=True)
            elif phase == "away" and here:
                phase, since = "settling", now
                tell(phase)
            elif phase in ("settling", "focus") and gone > GONE_S and not by_ask:
                phase = "away"
                tell(phase)
            elif phase == "settling" and now - since >= SETTLE_MIN * 60:
                glow(None, -1, 6)                         # its light softens a moment: I'm with you
                phase, since, focus_min, by_ask = "focus", now, FOCUS_MIN, False
                tell(phase, minutes=focus_min)
            elif phase == "focus" and now - since >= focus_min * 60 and free():
                glow(None, 1, 6)                          # its light lifts a moment
                move(STRETCH, 700)                        # as it stretches itself: your cue
                phase, since = "break time", now
                tell(phase)
            elif phase == "break time" and gone >= BREAK_MIN * 60:
                phase, since = "on break", now
                tell(phase)
            elif phase == "break time" and now - since > BREAK_WAIT_MIN * 60:
                phase, since = "focus", now               # still working: a new round, no nagging
                tell(phase, minutes=focus_min, kept_working=True)
            elif phase == "on break" and here_since and now - here_since >= 3:
                if free():
                    glow("warm", 0, 8)                    # back from a break: a warm glow
                    move(PROUD, 450)                      # and a proud wiggle
                phase, since = "settling", now
                tell(phase, back_from_break=True)
            elif phase == "on break" and gone > LONG_AWAY_MIN * 60:
                phase = "away"
                tell(phase, long_break=True)
        except pai.NotConnected:
            raise
        except pai.LampError as e:                       # a publish the bridge refused, say
            print("could not:", e, flush=True)


try:
    main()
    print("the connection to the robot was lost: ending, to be started again", flush=True)
except pai.NotConnected as e:                            # lost while it asked for something
    print("the connection to the robot was lost: ending, to be started again:", e, flush=True)
except KeyboardInterrupt:                                 # Ctrl-C: a quiet end
    sys.exit(0)
sys.exit(3)                                               # the lamp starts a deployed program that ended so
```

## How it works

- A state machine over `room/activity`: away, settling (2 min), focus (25), break time, on break, back.
- Each change goes out on `focus/state`. `focus/start` starts a round of 0.1 to 180 minutes.
- Deployed, the lamp restarts it when it ends. A lost connection ends it with exit code 3. `pai logs` shows its prints.

## Try changing

- Longer rounds: `FOCUS_MIN = 50`. A break counts after `BREAK_MIN` minutes away (default 2).
- A second program that counts your day's rounds from `focus/state`.
