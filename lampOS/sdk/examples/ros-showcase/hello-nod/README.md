# Hello nod

**Level 1 · Simple · a reflex, about 15 lines** · `hello-nod/main.py`, 20 lines

## What you'll see the lamp do

Come back to your desk after a minute or more, and the lamp gives you a small nod while its light glows warm for ten seconds, then gives you your own light back. A short trip, or a voice in the room, gets nothing.

## Features it uses

`lamp.listen` (`room/presence`), `lamp.light` (a warm glow for 10 s that gives your light back by itself), `lamp.gesture` (the body's own nod, asked as a skill's so it gives way when someone talks; it waits for the body's word, and says why when the body drops it).

## Run it

```sh
# once: lamp pair CODE --pin PIN --host lamp-xxxx.local   (a pairing with the `bus` grant and the program's own)
python main.py
```

## The code

```python
"""Hello nod: come back to your desk, and the lamp greets you with a small nod and a warm glow."""
import lampos.ros as lamp

away_s = None                                        # how long the desk was empty, once seen empty
try:
    lamp.connect()                                   # the lamp named in $LAMP
    for presence in lamp.listen("room/presence"):    # about once a second
        if not presence["someone"]:
            away_s = presence["nobody_s"]            # nobody here, for this many seconds
            continue
        if away_s and away_s >= 60 and presence.get("by") == "face":     # back, after a minute or more
            try:                                     # a warm glow that gives your light back, and a small nod
                lamp.light("warm", 3, seconds=10, wait=False)
                lamp.gesture("nod", source="skill:hello-nod", priority="skill")   # a skill's: it gives way to talk
                print(f"welcome back, after {away_s} s away")
            except lamp.LampError as e:              # the body dropped it, and says why (asleep, someone talking)
                print("no nod:", e)
        away_s = None
except KeyboardInterrupt:                            # Ctrl-C: a quiet end
    pass
```

## How it works

1. `room/presence` says about once a second whether someone is at the desk, and how long nobody was.
2. When a face is back after 60 s or more, it asks the ring for a warm light that lapses by itself 10 s later (`lamp.light`, timed on the lamp's own clock, so your light setting never changes), and the body for its built-in nod, as a skill (`source`, `priority`): if someone starts talking to the lamp, the nod gives way.
3. `lamp.gesture` waits for the body's word on the nod: over, or dropped with why (the lamp asleep, someone talking), which it raises as a `lamp.LampError` and the program prints. Ctrl-C ends it quietly.

## Try changing

- A welcome that grows with the time away: the nod after a few minutes, `lamp.gesture("greeting")` after an hour.
- A nod the body dropped (the `except`): try once more two seconds later.

*The lamp's own Welcome back says hello after 5 minutes away; this nod is the quiet one, for short trips too. A busy body may drop a nod; `lamp.gesture` says why.*

Its tests, on the kit's fake bridge: `../tests/test_reflexes.py` (`pytest tests` in the showcase folder).
