# Knock for a thought: ask for purple first, then say one line from think fast.
# Uses ears/sudden, lamp.light, lamp.think_fast and lamp.say. On lm sim: lm pub ears/sudden '{"short": true, "peak_db": -20, "floor_db": -60}'
# Run: LAMP=lamp-xxxx.local python knock_thought.py
import queue
import time

import lamp

RISE_DB, REST_S = 25, 20             # a knock: short, 25 dB or more over the room's quiet; then 20 s of rest
knocks = queue.Queue(maxsize=1)       # one pending knock; never block the input callback


def sudden(m):
    """ears/sudden: only a short, loud sound counts, timed from when it began."""
    if m.get("short") and m.get("peak_db", 0) - m.get("floor_db", 0) >= RISE_DB:
        try:
            knocks.put_nowait(time.monotonic() - m.get("ago_ms", 0) / 1000)
        except queue.Full:
            pass


def thought():
    """One line from think fast; a plain one when the lamp has none, is slow, or writes nothing."""
    try:
        line = lamp.think_fast(
            f"It is {time.strftime('%H:%M')}. Someone knocked on the desk beside you. Give one small thought "
            "for this hour, under twelve words.",
            system="One plain sentence. No emoji, no quotes, no questions.", timeout=5)
        line = (line.strip().splitlines() or [""])[0].strip().strip('"')[:150]
    except lamp.LampError:
        line = ""
    return line or "Knock heard. Carry on, you are doing fine."


def main():
    rest_until = 0.0
    with lamp.connect() as connection:
        lamp.latest("expression/state", timeout=2)           # read the light's clock before listening
        lamp.subscribe("ears/sudden", sudden)
        print("Knock once on the desk beside the lamp (Ctrl-C ends)", flush=True)
        while not connection.closed:
            try:
                at = knocks.get(timeout=0.2)
            except queue.Empty:
                continue
            if at < rest_until:                              # a knock while it thought, spoke or rested
                continue
            thinking = None
            try:
                thinking = lamp.light("purple", 3, wait=False)   # request feedback before slow work
                line = thought()
                with lamp.light("warm", 3) as glow:          # the newest light shows: warm while it speaks
                    thinking.release()                       # purple given back under it: no flash after
                    said = lamp.say(line, timeout=30)
                print(line, said, "ring showed it:", glow.shown, flush=True)
            except lamp.LampError as error:                  # no voice, say: why, and keep listening
                print("no thought:", error, flush=True)
            finally:
                if thinking is not None:
                    thinking.release()                       # give back only this program's light
                rest_until = time.monotonic() + REST_S       # ignore knocks during work and rest
    print("Connection lost; ending.", flush=True)
    return 3


if __name__ == "__main__":
    lamp.run(main)  # Ctrl-C stops it quietly
