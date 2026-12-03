# Clap twice for light

**Level 2 · Simple+ · a reflex with sound and light** · `clap-light/main.py`, 24 lines

## What you'll see the lamp do

Clap twice, quickly: the light goes off. Clap twice again: it comes back on, in your own colour and brightness. It listens for two short, sharp sounds, not for claps as such: two knocks, or other sharp sounds, can switch it too. One clap does nothing.

## Features it uses

`lamp.listen` (`ears/sudden`), `lamp.latest` (`light/state`), `lamp.publish` (`light/command`: your lasting light, as the lamp's own light tools set it).

## Run it

```sh
export LAMP=lamp-xxxx.local
python main.py
```

## The code

```python
"""Clap twice for light: two quick claps switch the lamp's light on or off. It hears short, sharp sounds,
not claps as such: two knocks can switch it too."""
import time

import lamp


def main():
    lamp.connect()
    first = 0.0                                          # when the first clap of a pair came
    for sound in lamp.listen("ears/sudden"):             # a sound that rose suddenly out of the quiet
        if not sound.get("short") or sound["peak_db"] - sound["floor_db"] < 25:
            continue                                     # too long or too soft for a clap (a knock may still pass)
        now = time.monotonic()
        if 0.2 <= now - first <= 1.2:                    # the second clap of a pair
            light = lamp.latest("light/state")           # your light, as it is now
            lamp.publish("light/command", {"on": not light["on"], "colour": light["colour"], "level": light["level"]})
            print("light", "off" if light["on"] else "on")
            first = 0.0
        else:
            first = now


lamp.run(main)                                       # Ctrl-C ends it quietly
```

## How it works

1. `ears/sudden` tells of each sound that rose suddenly out of the room's quiet: whether it was short, and how loud over the quiet.
2. A short sound 25 dB or more over the quiet counts as a clap (a knock may too); a second one 0.2 to 1.2 s later makes a pair.
3. A pair flips `on` on `light/command`, keeping the colour and the level you have.

## Try changing

- Three claps for one level brighter (`level + 1`, up to 5).
- Fade instead of switching: a `light/request` with `fade_ms` (as in hello-nod) that dims over 3 s.

Its tests, on the kit's fake bridge: `../tests/test_reflexes.py` (`pytest tests` in the showcase folder).
