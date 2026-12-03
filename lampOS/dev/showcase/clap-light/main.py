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
