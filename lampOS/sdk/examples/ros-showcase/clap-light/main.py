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
