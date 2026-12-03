# Hello nod

**Level 1 · Simple · a reflex** · `hello-nod/main.py`, 20 lines

## What you'll see the lamp do

Come back to your desk after a minute or more. The lamp nods and glows warm for 10 seconds, then gives your light back. It must see your face.

## Features it uses

`lamp.listen` (`room/presence`), `lamp.light`, `lamp.gesture`.

## Run it

Save the code below as `main.py`, then:

```sh
python main.py
```

On `lm sim`, send these from another terminal (venv on, same `LAMP`) while the program runs:

```sh
lm pub room/presence '{"someone": false, "nobody_s": 90}'
lm pub room/presence '{"someone": true, "nobody_s": 0, "by": "face"}'
```

The return needs `"by": "face"` to trigger a nod.

## The code

```python
"""Hello nod: come back to your desk, and the lamp greets you with a small nod and a warm glow."""
import lamp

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

- `room/presence` comes about once a second. `nobody_s` says how long the desk was empty.
- `lamp.light(..., seconds=10)` lapses by itself. Your light setting never changes.
- The nod is asked as a skill's (`source`, `priority`): it gives way when someone talks to the lamp.

## Try changing

- A bigger welcome after an hour away: `lamp.gesture("greeting")`.
- Another colour: `lamp.light("blue", 3, seconds=10, wait=False)`. The ring has ten.
