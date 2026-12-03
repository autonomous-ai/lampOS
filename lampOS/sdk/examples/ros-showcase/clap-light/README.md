# Clap twice for light

**Level 2 · Simple+ · a reflex with sound and light** · `clap-light/main.py`, 53 lines

## What you'll see the lamp do

Clap twice, quickly, within an arm's length of the lamp: the light dims. Clap twice again: it is bright again. Both are warm looks of the program's own, laid over your light; your saved light is never changed. A knock on the desk beside the lamp works too. One clap does nothing, and talk beside the lamp, music or the lamp's own voice don't count as claps. It hears short sounds, not claps as such: two other sharp sounds can switch it too.

## Features it uses

`lamp.subscribe` (`ears/level`: the room's loudness ten times a second, its quiet, and whether the lamp's own voice is in it; `ears/sudden`: a sound that rose suddenly and loudly), `lamp.light` (a warm light, level 1 or 5, as a skill's: it gives way when someone talks, and goes when the program ends).

**Kit vs ours:** the kit's version set your lasting light on `light/command`. A program here cannot (that topic is an actuator, not publishable on our door: a program asks the light only as a temporary claim), so it toggles a dim and a bright look of its own instead. A kit program that sets the saved light cannot here: it asks a temporary light.

## Run it

```sh
# once: lamp pair CODE --pin PIN --host lamp-xxxx.local   (a pairing with the `bus` grant and the program's own)
python main.py
```

## The code

```python
"""Clap twice for light: two quick claps switch the lamp's light between its bright look and a dim one. It hears a clap in the room's
loudness (ears/level, 10 a second): a tenth of a second or two well over the room's quiet, with quiet just
before and after, as a clap is and talk rarely is. A loud clap or a knock (ears/sudden) counts too. The light is a
claim of its own on the ring (it gives way to talk, and never changes the person's saved light)."""
import queue
import time

import lampos.ros as lamp

RISE_DB, QUIET_DB = 13, 6            # a clap's tenth: 13 dB or more over the room's quiet; quiet: under 6 dB over
claps = queue.Queue()                # when each clap was heard (time.monotonic())
recent = []                          # the last four tenths over the quiet; None for the lamp's own voice


def level(m):
    """ears/level: a clap is one or two loud tenths between quiet ones; the lamp's own voice is never one."""
    recent.append(None if m.get("own_voice") or m.get("floor_db") is None else m["level_db"] - m["floor_db"])
    del recent[:-4]
    loud = [v is not None and v >= RISE_DB for v in recent]
    quiet = [v is not None and v < QUIET_DB for v in recent]
    if quiet[-1] and len(recent) >= 3 and loud[-2] and (quiet[-3] or (len(recent) == 4 and loud[-3] and quiet[-4])):
        claps.put(time.monotonic() - 0.15)


def sudden(m):
    """ears/sudden: a short sound 25 dB or more over the quiet (a loud clap, a knock), as it began."""
    if m.get("short") and m["peak_db"] - m["floor_db"] >= 25:
        claps.put(time.monotonic() - m.get("ago_ms", 0) / 1000)


first = last = -9.0                  # when the first clap of a pair came; when the last clap came
bright, glow = True, None            # which look the lamp shows now; the claim that shows it
try:
    lamp.connect()
    lamp.subscribe("ears/sudden", sudden)
    try:
        lamp.subscribe("ears/level", level, timeout=3)
    except lamp.UnknownTopic:        # a lamp, or lm sim, without the room's level: ears/sudden alone
        print("this lamp has no ears/level: it hears loud claps and knocks only")
    while True:
        at = claps.get()
        if abs(at - last) < 0.15:    # the same clap, heard both ways
            continue
        last = at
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

1. `ears/level` says how loud the last 100 ms were, and the room's quiet. A clap lasts 5 to 10 ms, so it lifts one tenth (two, when it falls across them) 13 dB or more over the quiet, with quiet (under 6 dB over it) just before and after. Talk and music stay loud tenth after tenth, and tenths with the lamp's own voice are left out. On 6.8 minutes of people talking beside a lamp (recorded on its room microphone, its own voice left out), this rule heard 10 clap-like sounds, about 1.5 a minute, and no pair; at 12 dB it heard 13, and one pair.
2. Why 13 dB: a clap's energy fills one 20 ms block of a tenth's five, so its tenth is about 7 dB under its loudest 20 ms. `ears/sudden` needs that block 30 dB over the quiet, which claps beside a lamp rarely reach; 13 dB in the tenth is about 20 dB in the block. Short test sounds played to a lamp from a laptop's speaker (68 of them, 50 ms each) lifted their tenth 14.7 to 15.8 dB over the quiet: 13 dB heard all 68, 15 dB only 11. `ears/sudden` still counts a loud clap or a knock (short, 25 dB or more over the quiet), and a clap heard both ways counts once.
3. A second clap 0.2 to 1.2 s after the first flips between the two looks with `lamp.light("warm", 1 or 5, source="skill:clap-light")`; a newer light of the same source gives the older back.

## Try changing

- Three claps for one level brighter (`level + 1`, up to 5).
- Softer claps: `RISE_DB = 11` (more talk may pass for a clap). Talk that switches the light: `RISE_DB = 16` (soft claps are missed).
- Another colour for the looks: change `"warm"`, one of yellow, red, green, blue, cyan, purple, orange, pink, white, warm.

*On a lamp without `ears/level` it says so and hears `ears/sudden` alone. A pair of claps there: `for i in 1 2; do lamp pub ears/sudden '{"short": true, "peak_db": -20, "floor_db": -60}'; done`.*

Its tests, on the kit's fake bridge: `../tests/test_reflexes.py` (`pytest tests` in the showcase folder).
