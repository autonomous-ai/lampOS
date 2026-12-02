# See you

**Level 4 · Intermediate · think fast** · `see-you/main.py`, 31 lines

## What you'll see the lamp do

When you stand up to leave after half an hour or more at the desk, the lamp turns your way, nods and says one short goodbye that fits the moment: the hour, how long you sat, the air. Once in two hours at most. `python main.py --now` shows it at once.

## Features it uses

`lamp.listen` (`room/stood_up`), `lamp.think_fast` (one line in about a second), `lamp.latest` (`air/state`), a look asked as a skill's on `body/mood`, `lamp.call` (`voice/say`, exact words at a quiet moment).

## Run it

```sh
export LAMP=lamp-xxxx.local
python main.py  # Or: python main.py --now
```

## The code

```python
"""See you: when you stand up to leave after a long sitting, the lamp turns your way and says one warm
line that fits the moment (the hour, how long you sat, the air), written by think fast. Once in a while,
never chatter. Try it at once with: python main.py --now"""
import sys
import time

import lamp

lamp.connect()
said_at = -1e9
departures = [{"sitting_s": 50 * 60, "side": "left"}] if "--now" in sys.argv else lamp.listen("room/stood_up")
for left in departures:                              # someone at the desk stood up and left
    minutes = left.get("sitting_s", 0) // 60
    if minutes < 30 or time.monotonic() - said_at < 2 * 3600:
        continue                                     # a short sitting, or a goodbye said lately
    air = (lamp.latest("air/state") or {}).get("feel", "fine")
    try:
        line = lamp.think_fast(
            f"It is {time.strftime('%H:%M')}. Someone is leaving their desk after {minutes} minutes there, and "
            f"the air feels {air}. Say one warm goodbye that fits, under ten words. Mention the air only if stuffy.",
            system="You are a small desk lamp. You speak rarely, warmly and briefly. No emoji, no quotes.", timeout=5)
        line = (line.strip().splitlines() or [""])[0].strip().strip('"')[:150]
    except lamp.LampError:                           # no think fast on this lamp, or too slow
        line = ""
    line = line or "See you later."                  # and when it wrote nothing: a plain goodbye
    yaw = {"left": -12, "right": 12}.get(left.get("side"), 0)       # toward the side they went
    look = [[0, 0, 0, 0, 0], [0, 0, yaw, 0, 0], [-5, 0, yaw, 0, 0], [0, 0, yaw, 0, 0], [0, 0, 0, 0, 0]]
    lamp.call("body/mood", {"move": {"name": "see-you", "step_ms": 800, "frames": lamp.move_counts(look)},
                            "source": "skill:see-you", "priority": "skill"})  # a look their way and a nod; gives way to talk
    print(line, lamp.call("voice/say", {"text": line, "exact": True, "quiet": True, "expires_in_ms": 8000}))
    said_at = time.monotonic()
```

## How it works

1. `room/stood_up` tells once when someone at the desk stands up and leaves: how long they sat, which side they went.
2. Think fast writes one line from the hour, the minutes and the air's feel; without it, or when it writes nothing, the lamp says a plain "See you later."
3. It looks toward their side and nods, and asks the voice for the line at a quiet moment, with an 8 s expiry: a line not begun within 8 s of being asked is dropped. That bounds the wait to begin, not how long it plays, and whether they are still there is not checked again.

## Try changing

- A morning one: on the day's first sit-down, one line about the day ahead.
- A personality: change the `system` prompt (a poet, a coach, a cat).

*On a lamp without think fast, it says its plain goodbye.*

Its tests, on the kit's fake bridge: `../tests/test_see_you.py` (`pytest tests` in the showcase folder).
