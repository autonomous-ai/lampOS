# Clap twice for light

**Level 2 · Simple+ · a reflex with sound and light** · `clap-light/main.py`, 33 lines

## What you'll see the lamp do

Clap loudly twice, quickly, close to the lamp, or knock twice on the desk beside it: the light dims. Do it again: it is bright again. Both are warm looks of the program's own, laid over your light; your saved light is never changed. One clap does nothing. Soft claps, or claps further off, are not heard: our door gives only sounds that rise suddenly and loudly. It hears short sounds, not claps as such: two other sharp sounds can switch it too.

## Features it uses

`lamp.subscribe` (`ears/sudden`: a sound that rose suddenly and loudly), `lamp.light` (a warm light, level 1 or 5, as a skill's: it gives way when someone talks, and goes when the program ends).

**Kit vs ours:** the kit's version also heard softer claps in the room's level (`ears/level`), which our door does not give; and it set your lasting light on `light/command`, which a program here cannot publish, so it toggles a dim and a bright look of its own instead.

## Run it

```sh
# once: lamp pair CODE --pin PIN --host lamp-xxxx.local   (a pairing with the `bus` grant and the program's own)
python main.py
```

## The code

```python
"""Clap twice for light: two loud claps (or knocks on the desk beside the lamp) switch the lamp's light between
a bright look and a dim one. It hears them as ears/sudden says them: a short sound far over the room's quiet.
The light is a claim of its own on the ring (it gives way to talk, and never changes the person's saved light)."""
import queue
import time

import lampos.ros as lamp

claps = queue.Queue()                # when each clap was heard (time.monotonic())


def sudden(m):
    """ears/sudden: a short sound 25 dB or more over the quiet (a loud clap, a knock), as it began."""
    if m.get("short") and m["peak_db"] - m["floor_db"] >= 25:
        claps.put(time.monotonic() - m.get("ago_ms", 0) / 1000)


first = -9.0                         # when the first clap of a pair came
bright, glow = True, None            # which look the lamp shows now; the claim that shows it
try:
    lamp.connect()
    lamp.subscribe("ears/sudden", sudden)
    while True:
        at = claps.get()
        if 0.2 <= at - first <= 1.2:  # the second clap of a pair
            bright = not bright                      # a newer light of the same owner gives the older back
            glow = lamp.light("warm", 5 if bright else 1, source="skill:clap-light", wait=False)
            print("light", "bright" if bright else "dim")
            first = -9.0
        else:
            first = at
except KeyboardInterrupt:            # Ctrl-C: a quiet end
    pass
```

## How it works

1. `ears/sudden` says a sound that rose suddenly, how loud its peak was and the room's quiet. A short one 25 dB or more over the quiet counts as a clap.
2. A second clap 0.2 to 1.2 s after the first flips between the two looks with `lamp.light("warm", 1 or 5, source="skill:clap-light")`; a newer light of the same source gives the older back.

## Try changing

- Three claps for one level brighter (`level + 1`, up to 5).
- Another colour for the looks: change `"warm"`, one of yellow, red, green, blue, cyan, purple, orange, pink, white, warm.

Its tests, on the kit's fake bridge: `../tests/test_reflexes.py` (`pytest tests` in the showcase folder).
