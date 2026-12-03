# Opt-in room-level demo: changes the lasting light; restores it if still ours.
# Listen: ears/level. Read: light/state. Publish: light/command; no direction.
# Run: python sound_light.py HOST (or set LAMP); Ctrl-C stops/restores.
import math
import sys
from time import monotonic
import lamp


def light_state():
    state = lamp.latest("light/state", timeout=.2)
    if (not isinstance(state, dict) or type(state.get("on")) is not bool
            or type(state.get("level")) is not int or not 1 <= state["level"] <= 5
            or state.get("colour") not in ("yellow", "red", "green", "blue", "cyan",
                                          "purple", "orange", "pink", "white", "warm")):
        raise RuntimeError("Known light/state required; refusing to change the light")
    return {key: state[key] for key in ("on", "colour", "level")}


def main(address=None):
    with lamp.connect(address) as connection:
        original, last = light_state(), None
        smooth, previous, changed, level = None, monotonic(), float("-inf"), 1
        try:
            with lamp.listen("ears/level", queue_size=1, timeout=1) as sounds:
                next(sounds, None)  # Ignore a possibly old kept level.
                for sound in sounds:
                    now = monotonic()
                    if (not isinstance(sound, dict) or sound.get("own_voice") is not False
                            or any(type(sound.get(k)) not in (int, float) or not -120 <= sound[k] <= 0
                                   for k in ("level_db", "floor_db"))):
                        smooth, previous = None, now
                        continue
                    rise = max(0, sound["level_db"] - sound["floor_db"])
                    alpha = 1 - math.exp(-min(now - previous, .1) / .3)
                    smooth = 0 if smooth is None else smooth
                    smooth += alpha * (rise - smooth)
                    previous = now
                    target = 1 + min(2, smooth / 12)
                    step = 1 if target > level + .65 else -1 if target < level - .65 else 0
                    desired = 1 if last is None else level + step
                    if now - changed < .25 or (last is not None and desired == level):
                        continue
                    if light_state() != (last if last is not None else original):
                        break  # Another writer changed the person's setting.
                    command = {"on": True, "colour": original["colour"], "level": desired}
                    lamp.publish("light/command", command)
                    last, level, changed = command, desired, monotonic()
        finally:
            if last is not None and not connection.closed and light_state() == last:
                lamp.publish("light/command", original)  # Best effort; no atomic ownership token.


if __name__ == "__main__":  # Ctrl-C ends it quietly (exit 130), after the finally above
    lamp.run(lambda: main(sys.argv[1] if len(sys.argv) > 1 else None))
