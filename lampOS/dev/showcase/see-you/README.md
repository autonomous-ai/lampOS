# See you

**Level 4 · Intermediate · think fast** · `see-you/main.py`, 49 lines

## What you'll see the lamp do

When you stand up to leave after half an hour or more at the desk, the lamp turns your way with a small nod up and, as it looks, says one short goodbye that fits the moment: the hour, how long you sat, the air. Once in two hours at most. `python main.py --now` shows it at once.

## Features it uses

`lamp.listen` (`room/stood_up`), `lamp.think_fast` (one line in about a second), `lamp.latest` (`air/state`), `lamp.move` (a look their way, asked as a skill's, on a thread of its own while the voice speaks; it says why when the body drops it), `lamp.call` (`voice/say`, exact words begun within 8 s or not at all: `lamp.say` has no option for that).

## Run it

```sh
export LAMP=lamp-xxxx.local
python main.py
```

To see it at once, without waiting for you to leave after a long sitting:

```sh
python main.py --now
```

## The code

```python
"""See you: when you stand up to leave after a long sitting, the lamp turns your way with a small nod up and
says one warm line that fits the moment (the hour, how long you sat, the air), written by think fast. Once
in a while, never chatter. Try it at once with: python main.py --now"""
import sys
import threading
import time

import lamp


def look_their_way(yaw):
    """A look toward the side they went and a small nod up (a head lifts more than it dips), as a skill's:
    it gives way the moment someone talks to the lamp."""
    look = [[0, 0, 0, 0, 0], [0, 0, yaw, 0, 0], [6, 0, yaw, 0, 0], [0, 0, yaw, 0, 0], [0, 0, 0, 0, 0]]
    try:
        lamp.move(look, step_ms=800, name="see-you", source="skill:see-you", priority="skill")
    except lamp.LampError as e:                      # dropped, and why (someone talking, the lamp asleep)
        print("no look:", e)


said_at = -1e9
try:
    lamp.connect()
    departures = [{"sitting_s": 50 * 60, "side": "left"}] if "--now" in sys.argv else lamp.listen("room/stood_up")
    for left in departures:                          # someone at the desk stood up and left
        minutes = left.get("sitting_s", 0) // 60
        if minutes < 30 or time.monotonic() - said_at < 2 * 3600:
            continue                                 # a short sitting, or a goodbye said lately
        air = (lamp.latest("air/state") or {}).get("feel", "fine")
        try:
            line = lamp.think_fast(
                f"It is {time.strftime('%H:%M')}. Someone is leaving their desk after {minutes} minutes there, and "
                f"the air feels {air}. Say one warm goodbye that fits, under ten words. Mention the air only if stuffy.",
                system="You are a small desk lamp. You speak rarely, warmly and briefly. No emoji, no quotes.", timeout=5)
            line = (line.strip().splitlines() or [""])[0].strip().strip('"')[:150]
        except lamp.LampError:                       # no think fast on this lamp, or too slow
            line = ""
        line = line or "See you later."              # and when it wrote nothing: a plain goodbye
        looking = threading.Thread(target=look_their_way, args=({"left": -12, "right": 12}.get(left.get("side"), 0),))
        looking.start()                              # it turns their way as it says goodbye, word for word, as
        try:                                         # they go: begun within 8 s or not at all (no quiet: it waits 15 s)
            said = lamp.call("voice/say", {"text": line, "exact": True, "expires_in_ms": 8000})
        except lamp.LampError as e:                  # the voice didn't answer, or isn't there
            said = {"outcome": "not said", "why": str(e)}
        print(line, said)                            # {"outcome": "spoken"}, or why not
        looking.join()
        said_at = time.monotonic()
except KeyboardInterrupt:                            # Ctrl-C: a quiet end
    pass
```

## How it works

1. `room/stood_up` tells once when someone at the desk stands up and leaves: how long they sat, which side they went.
2. Think fast writes one line from the hour, the minutes and the air's feel; without it, or when it writes nothing, the lamp says a plain "See you later."
3. It looks toward their side with a small nod up (`lamp.move`, on a thread that waits for it to play) as it asks the voice for the line, with an 8 s expiry: the voice waits only while someone talks with the lamp, it is speaking, or an answer is owed, and a line not begun within 8 s of being asked is dropped. That bounds the wait to begin, not how long it plays, and whether they are still there is not checked again. It doesn't ask `quiet`: a quiet line waits for 15 s with no talk at all first, so a goodbye asked as someone gets up would come after they had gone, or not at all. A look the body drops is said ("no look: ..."), and the goodbye still goes.

## Try changing

- A morning one: on the day's first sit-down, one line about the day ahead.
- A personality: change the `system` prompt (a poet, a coach, a cat).

*On a lamp without think fast, it says its plain goodbye.*

Its tests, on the kit's fake bridge: `../tests/test_see_you.py` (`pytest tests` in the showcase folder).
