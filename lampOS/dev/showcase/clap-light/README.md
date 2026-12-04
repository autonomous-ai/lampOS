# Clap twice for light

**Level 2 · Simple+ · sound and light** · `clap-light/main.py`, 54 lines

## What you'll see the lamp do

Clap twice, quickly, within an arm's length: the light goes off. Clap twice again: it comes back on, in your colour and brightness. A knock on the desk works too. One clap does nothing. Talk, music and the lamp's own voice don't count. Other sharp sounds can.

## Features it uses

`lamp.subscribe` (`ears/level`, `ears/sudden`), `lamp.latest` (`light/state`), `lamp.publish` (`light/command`).

## Run it

Save the code below as `main.py`, then:

```sh
python main.py
```

On `lm sim`, send two claps from another terminal (venv on, same `LAMP`):

```sh
for i in 1 2; do lm pub ears/sudden '{"short": true, "peak_db": -20, "floor_db": -60}'; done
```

It starts with `this lamp has no ears/level: it hears loud claps and knocks only`.
The simulator does not apply `light/command`. Its saved light stays on, so each pair prints `light off`.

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

- `ears/level` gives the loudness of each 100 ms. A clap lifts one reading 13 dB (`CLAP_RISE_DB`) or more over the quiet, with quiet around it.
- `ears/sudden` also counts a loud clap or a knock: short, 25 dB or more over the quiet.
- A second clap 0.2 to 1.2 s after the first flips `on` on `light/command`. Colour and level stay.

## Try changing

- Softer claps: `CLAP_RISE_DB=11 python main.py`. More talk and typing may pass as claps.
- If talk switches the light: `CLAP_RISE_DB=16 python main.py`. Soft claps are then missed.
- Three claps for one level brighter (`level + 1`, up to 5).
