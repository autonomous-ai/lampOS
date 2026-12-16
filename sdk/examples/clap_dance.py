# Clap once and the lamp dances: a sway of its own, then its laugh.
# Listen: ears/sudden. Move: body/mood, waiting on body/gesture. Your light stays as it is.
# Run: python clap_dance.py, with ROBOT set. On pai sim, clap from a second terminal:
#   pai pub ears/sudden '{"short": true, "peak_db": -20, "floor_db": -60}'
import sys
from time import monotonic
import pai

# Degrees from standing: head pitch (up), head roll, base yaw (right), shoulder, elbow.
SWAY = [[0, 0, 0, 0, 0], [8, 0, -18, 0, 0], [0, 0, 0, 0, 0], [8, 0, 18, 0, 0], [0, 0, 0, 0, 0]]


def main(address=None):
    with pai.connect(address):
        print("Clap once. Ctrl-C ends it.", flush=True)
        danced = float("-inf")
        for sound in pai.listen("ears/sudden"):
            if sound.get("short") and monotonic() - danced > 2:  # not its own motors, just after
                print("A clap: it sways...", flush=True)
                pai.move(SWAY, step_ms=500, name="kit-sway", wait=True, timeout=20)
                print("...and laughs.", flush=True)
                pai.gesture("laugh", wait=True, timeout=20)
                danced = monotonic()


if __name__ == "__main__":
    pai.run(lambda: main(sys.argv[1] if len(sys.argv) > 1 else None))
