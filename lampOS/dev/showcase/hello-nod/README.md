# Hello nod

**Level 1 · Simple · a reflex, about 15 lines** · `hello-nod/main.py`, 24 lines

## What you'll see the lamp do

Come back to your desk after a minute or more, and the lamp gives you a small nod while its light glows warm for ten seconds, then gives you your own light back. A short trip, or a voice in the room, gets nothing.

## Features it uses

`lamp.listen` (`room/presence`), `lamp.call` (`body/mood`, the built-in nod, asked as a skill's so it gives way when someone talks), `lamp.latest` (the lamp's clock on `expression/state`), `lamp.publish` (`light/request`: a light that lapses).

## Run it

```sh
export LAMP=lamp-xxxx.local
python main.py
```

## The code

```python
"""Hello nod: come back to your desk, and the lamp greets you with a small nod and a warm glow."""
import lamp


def main():
    lamp.connect()                                       # the lamp named in $LAMP
    away_s = None                                        # how long the desk was empty, once seen empty
    for presence in lamp.listen("room/presence"):        # about once a second
        if not presence["someone"]:
            away_s = presence["nobody_s"]                # nobody here, for this many seconds
            continue
        if away_s and away_s >= 60 and presence.get("by") == "face":     # back, after a minute or more
            lamp.call("body/mood", {"gesture": "nod",    # a small nod, asked as a skill's: it gives way to talk
                                    "source": "skill:hello-nod", "priority": "skill"})
            clock = lamp.latest("expression/state")["stamp"]              # the lamp's own clock
            lamp.publish("light/request", {              # a warm glow that gives your light back by itself
                "claim": {"source": "skill:hello-nod", "priority": "skill",
                          "clock_id": clock["clock_id"], "until_us": clock["at_us"] + 10_000_000},
                "light": {"on": True, "colour": "warm", "level": 3}})
            print(f"welcome back, after {away_s} s away")
        away_s = None


lamp.run(main)                                       # Ctrl-C ends it quietly
```

## How it works

1. `room/presence` says about once a second whether someone is at the desk, and how long nobody was.
2. When a face is back after 60 s or more, it asks the body for its built-in nod, as a skill (`source`, `priority`): if someone starts talking to the lamp, the nod gives way.
3. It asks the ring for a warm light that lapses by itself 10 s later, timed on the lamp's own clock, so your light setting never changes.

## Try changing

- A welcome that grows with the time away: the nod after a few minutes, `{"gesture": "happy"}` after an hour.
- Listen to `body/gesture`: if the nod comes back `dropped` (the body was busy), try once more two seconds later.

*The lamp's own Welcome back says hello after 5 minutes away; this nod is the quiet one, for short trips too. A busy body may drop a nod; `body/gesture` says so.*

Its tests, on the kit's fake bridge: `../tests/test_reflexes.py` (`pytest tests` in the showcase folder).
