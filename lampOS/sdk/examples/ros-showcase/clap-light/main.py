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
