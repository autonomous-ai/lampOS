# Play one small curious look made from four of the lamp's own poses.
# Uses body/mood and body/gesture; pose order: pitch, roll, yaw, shoulder, elbow.
# Run: python new_gesture.py, with LAMP set as in Set up.
import sys
import lamp

# Names are like file names: reuse this one. Run only one copy at a time.
NAME = "kit-curious"
POSES = [[0, 0, 0, 0, 0], [0, 0, -15, 5, -5], [0, 0, 15, -5, 5], [0, 0, 0, 0, 0]]


def main(address=None):
    with lamp.connect(address):
        print("Waiting for the body; a folded lamp stands up first.", flush=True)
        result = lamp.move(POSES, step_ms=900, name=NAME, wait=True, timeout=20)
        print(result)


if __name__ == "__main__":
    try:
        main(sys.argv[1] if len(sys.argv) > 1 else None)
    except (RuntimeError, lamp.LampError) as error:
        sys.exit(" ".join(str(error).split()))
