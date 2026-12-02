# Toggle on clap-like short sounds (knocks can trigger too); not a classifier.
# Listen: ears/sudden Event. Read: light/state. Publish lasting light/command.
# Run: python clap_light.py HOST (or set LAMP); Ctrl-C stops.
import sys
from time import monotonic
import lamp


def main(address=None):
    last = float("-inf")
    with lamp.connect(address):
        with lamp.listen("ears/sudden", queue_size=1, timeout=None) as sounds:
            for sound in sounds:  # Event has no kept snapshot: the first clap counts.
                if (not isinstance(sound, dict) or sound.get("short") is not True
                        or any(type(sound.get(k)) not in (int, float) or not -120 <= sound[k] <= 0
                               for k in ("peak_db", "floor_db"))
                        or type(sound.get("ago_ms")) is not int or not 0 <= sound["ago_ms"] <= 1000
                        or type(sound.get("loud_ms")) is not int or not 0 < sound["loud_ms"] < 200
                        or sound["peak_db"] < -40 or sound["peak_db"] - sound["floor_db"] < 30):
                    continue
                if monotonic() - last < 2:
                    continue
                state = lamp.latest("light/state", timeout=.2)
                if (not isinstance(state, dict) or type(state.get("on")) is not bool
                        or type(state.get("level")) is not int or not 1 <= state["level"] <= 5
                        or state.get("colour") not in ("yellow", "red", "green", "blue", "cyan",
                                                      "purple", "orange", "pink", "white", "warm")):
                    raise RuntimeError("Known light/state required; refusing to toggle")
                lamp.publish("light/command", {"on": not state["on"],
                                              "colour": state["colour"], "level": state["level"]})
                last = monotonic()  # No retries; a rapid double sound toggles only once.


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else None)
