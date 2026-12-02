# Play one small curious look made from four of the lamp's own poses.
# Uses body/mood and body/gesture; pose order: pitch, roll, yaw, shoulder, elbow.
# Run: LAMP=lamp-xxxx.local python new_gesture.py
import sys
import time
import lamp

# Degrees from standing, pitch positive up; lamp.move converts native counts/signs.
POSES = [[0, 0, 0, 0, 0], [4, 0, -3, 0, 0], [2, 0, 3, 0, 0], [0, 0, 0, 0, 0]]
NAME = "kit-curious"


def main(address=None):
    with lamp.connect(address), lamp.listen("body/gesture", timeout=5) as events:
        reply = lamp.move(POSES, step_ms=600, name=NAME, timeout=2)
        if reply.get("sent") is not True:
            raise RuntimeError(f"Move was not sent: {reply}")
        print("Move sent; waiting for the body's result.")
        deadline = time.monotonic() + 5
        for event in events:
            if time.monotonic() > deadline:
                break
            if event.get("name") != NAME:
                continue
            print(event)
            if event.get("state") == "dropped":
                raise RuntimeError(f"Body declined the move: {event.get('why')}")
            if event.get("state") == "over":
                return
        raise RuntimeError("No completion received; do not assume the move played.")


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else None)
