# See you

**Level 4 · Intermediate · think fast** · `see-you/main.py`, 49 lines

## What you'll see the lamp do

Stand up to leave after 30 minutes or more at the desk. The lamp turns your way, nods up and says one short goodbye. At most once in two hours.

## Features it uses

`lamp.listen` (`room/stood_up`), `lamp.think_fast`, `lamp.latest` (`air/state`), `lamp.move`, `lamp.call` (`voice/say`).

## Run it

Save the code below as `main.py`, then:

```sh
python main.py
```

To see it at once:

```sh
python main.py --now
```

On `lm sim`, leave from another terminal (venv on, same `LAMP`):

```sh
lm pub room/stood_up '{"sitting_s": 3000, "side": "right"}'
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

- `room/stood_up` comes once when someone leaves: how long they sat, and which side they went.
- Think fast writes the goodbye from the hour, the minutes sat and the air. Without it, the lamp says "See you later."
- The look runs on its own thread while the voice speaks. A line not begun within 8 s is dropped.

## Try changing

- A morning line: on the day's first sit-down, one line about the day ahead.
- A personality: change the `system` prompt (a poet, a coach, a cat).
