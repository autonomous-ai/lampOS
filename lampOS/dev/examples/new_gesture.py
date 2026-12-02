# Play one small curious look made from four of the lamp's own poses.
# Uses body/mood and body/gesture; pose order: pitch, roll, yaw, shoulder, elbow.
# Run: LAMP=lamp-xxxx.local python new_gesture.py
import sys
import time
import lamp

# Human-readable degrees from standing; the mood socket requires encoder counts.
POSES = [[0, 0, 0, 0, 0], [4, 0, -3, 0, 0], [2, 0, 3, 0, 0], [0, 0, 0, 0, 0]]
MOVE = {"name": "kit-curious", "step_ms": 600,
        "frames": [[round(angle * 4096 / 360) for angle in pose] for pose in POSES]}


def main(address=None):
    with lamp.connect(address), lamp.listen("body/gesture", timeout=5) as events:
        reply = lamp.call("body/mood", {"move": MOVE, "source": "skill:kit-curious",
                                        "priority": "skill"}, timeout=2)
        if reply.get("sent") is not True:
            raise RuntimeError(f"Move was not sent: {reply}")
        print("Move sent; waiting for the body's result.")
        deadline = time.monotonic() + 5
        for event in events:
            if time.monotonic() > deadline:
                break
            if event.get("name") != MOVE["name"]:
                continue
            print(event)
            if event.get("state") == "dropped":
                raise RuntimeError(f"Body declined the move: {event.get('why')}")
            if event.get("state") == "over":
                return
        raise RuntimeError("No completion received; do not assume the move played.")


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else None)
