# Play one small curious look made from four of the lamp's own poses.
# Uses body/mood and body/gesture; pose order: pitch, roll, yaw, shoulder, elbow.
# Run: LAMP=lamp-xxxx.local python new_gesture.py
import queue
import sys
import threading
import time
import lamp

# Names are like file names: reuse this one. Run only one copy at a time.
NAME = "kit-curious"
POSES = [[0, 0, 0, 0, 0], [0, 0, -15, 5, -5], [0, 0, 15, -5, 5], [0, 0, 0, 0, 0]]


def main(address=None):
    inbox, lost = queue.Queue(maxsize=100), threading.Event()

    def receive(event):
        try:
            inbox.put_nowait((time.monotonic(), event))
        except queue.Full:
            lost.set()

    with lamp.connect(address), lamp.subscribe("body/gesture", receive, timeout=2) as events:
        sent_at = time.monotonic()
        reply = lamp.move(POSES, step_ms=900, name=NAME, timeout=2)
        if reply.get("sent") is not True:
            raise RuntimeError(f"Move was not sent: {reply}")
        print("Move sent; waiting for the body's result.")
        began = None
        while time.monotonic() < sent_at + 5:
            try:
                received, event = inbox.get(timeout=max(0, sent_at + 5 - time.monotonic()))
            except queue.Empty:
                break
            if lost.is_set() or events.dropped:
                raise RuntimeError("Gesture feedback was lost; do not assume the move played.")
            if not sent_at <= received <= sent_at + 5 or event.get("name") != NAME:
                continue
            state = event.get("state")
            if state == "dropped":
                raise RuntimeError(f"Body declined the move: {event.get('why') or 'no reason supplied'}")
            if state == "began":
                if began is not None:
                    raise RuntimeError("Overlapping gesture feedback; run only one copy at a time.")
                began = received
                print(event)
            elif state == "over" and began is not None and received >= began:
                print(event)
                return
        raise RuntimeError("No completion received; do not assume the move played.")


if __name__ == "__main__":
    try:
        main(sys.argv[1] if len(sys.argv) > 1 else None)
    except (RuntimeError, lamp.LampError) as error:
        sys.exit(" ".join(str(error).split()))
