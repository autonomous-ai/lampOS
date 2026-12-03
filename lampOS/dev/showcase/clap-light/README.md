# Clap twice for light

**Level 2 · Simple+ · a reflex with sound and light** · `clap-light/main.py`, 54 lines

## What you'll see the lamp do

Clap twice, quickly, within an arm's length of the lamp: the light goes off. Clap twice again: it comes back on, in your own colour and brightness. A knock on the desk beside the lamp works too. One clap does nothing, and talk beside the lamp, music or the lamp's own voice don't count as claps. It hears short sounds, not claps as such: two other sharp sounds can switch it too.

## Features it uses

`lamp.subscribe` (`ears/level`: the room's loudness ten times a second, its quiet, and whether the lamp's own voice is in it; `ears/sudden`: a sound that rose suddenly and loudly), `lamp.latest` (`light/state`), `lamp.publish` (`light/command`: your lasting light, as the lamp's own light tools set it).

## Run it

```sh
export LAMP=lamp-xxxx.local
python main.py
```

## The code

```python
"""Clap twice for light: two quick claps switch the lamp's light on or off. It hears a clap in the room's
loudness (ears/level, 10 a second): a tenth of a second or two well over the room's quiet, with quiet just
before and after, as a clap is and talk rarely is. A loud clap or a knock (ears/sudden) counts too.
Soft claps missed: CLAP_RISE_DB=11 python main.py (13 unless set; lower lets more talk and typing in)."""
import os
import queue
import time

import lamp

RISE_DB = float(os.environ.get("CLAP_RISE_DB", 13))  # a clap's tenth: this many dB or more over the room's quiet
QUIET_DB = 6                         # quiet: under 6 dB over it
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
            light = lamp.latest("light/state")       # your light, as it is now
            lamp.publish("light/command", {"on": not light["on"], "colour": light["colour"], "level": light["level"]})
            print("light", "off" if light["on"] else "on")
            first = -9.0
        else:
            first = at
except KeyboardInterrupt:            # Ctrl-C: a quiet end
    pass
```

## How it works

1. `ears/level` says how loud the last 100 ms were, and the room's quiet. A clap lasts 5 to 10 ms, so it lifts one tenth (two, when it falls across them) 13 dB or more over the quiet, with quiet (under 6 dB over it) just before and after. Talk and music stay loud tenth after tenth, and tenths with the lamp's own voice are left out. On 6.8 minutes of people talking beside a lamp (recorded on its room microphone, its own voice left out), this rule heard 10 clap-like sounds, about 1.5 a minute, and no pair; at 12 dB it heard 13, and one pair.
2. Why 13 dB, the default `CLAP_RISE_DB` changes: a clap's energy fills one 20 ms block of a tenth's five, so its tenth is about 7 dB under its loudest 20 ms. `ears/sudden` needs that block 30 dB over the quiet, which claps beside a lamp rarely reach; 13 dB in the tenth is about 20 dB in the block. Short test sounds played to a lamp from a laptop's speaker (68 of them, 50 ms each) lifted their tenth 14.7 to 15.8 dB over the quiet: 13 dB heard all 68, 15 dB only 11. `ears/sudden` still counts a loud clap or a knock (short, 25 dB or more over the quiet), and a clap heard both ways counts once.
3. A second clap 0.2 to 1.2 s after the first flips `on` on `light/command`, keeping the colour and the level you have.

## Try changing

- Three claps for one level brighter (`level + 1`, up to 5).
- Softer claps: `CLAP_RISE_DB=11 python main.py`, no edit needed (more talk may pass for a clap: at 12 dB, 6.8 minutes of talk made one pair, and key clicks land around there too). Talk that switches the light: `CLAP_RISE_DB=16` (soft claps are missed).
- A gentler switch: `lamp.light(light["colour"], 1, seconds=2)` just before turning it off, a dim moment first.

*On lm sim, which has no `ears/level`, it says so and hears `ears/sudden` alone. A pair of claps there: `for i in 1 2; do lm pub ears/sudden '{"short": true, "peak_db": -20, "floor_db": -60}'; done`.*

Its tests, on the kit's fake bridge: `../tests/test_reflexes.py` (`pytest tests` in the showcase folder).
