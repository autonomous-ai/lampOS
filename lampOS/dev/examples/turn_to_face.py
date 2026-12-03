# Follow one stable face gently; the native gaze owns limits and awake state.
# The body looks at a face only while the lamp listens or speaks: talk to it ("Hey Lamp, ...").
# A face counts from 15% of the picture's height, about an arm's length from the lamp.
# Listen: humans/faces/tracked. Call: body/gaze (sent is not motion completion).
# Run: python turn_to_face.py HOST (or set LAMP); Ctrl-C clears the face and ends it quietly.
import sys
from time import monotonic
import lamp

def valid(face):
    return (isinstance(face, dict) and isinstance(face.get("id"), str) and face["id"]
            and all(type(face.get(k)) in (int, float) and 0 <= face[k] <= 1
                    for k in ("xmin", "xmax", "ymin", "ymax", "confidence"))
            and face["xmin"] < face["xmax"] and face["ymax"] - face["ymin"] >= .15
            and face["confidence"] >= .6)


def gaze(face):
    reply = lamp.call("body/gaze", {"face": face}, timeout=.5)
    if not isinstance(reply, dict) or reply.get("sent") is not True or reply.get("error"):
        raise RuntimeError(f"Gaze was not sent: {reply}")


def main(address=None):
    chosen, count, last, active = None, 0, float("-inf"), False
    with lamp.connect(address) as connection:
        try:
            with lamp.listen("humans/faces/tracked", queue_size=1, timeout=2) as faces:
                next(faces, None)  # A kept snapshot is not a new observation.
                dropped = faces.dropped
                for message in faces:
                    if faces.dropped != dropped:
                        chosen, count, dropped = None, 0, faces.dropped
                    items = message.get("faces", []) if isinstance(message, dict) else []
                    items = [f for f in items if valid(f)] if isinstance(items, list) else []
                    face = next((f for f in items if f["id"] == chosen), None)
                    if face is None:
                        if active:
                            gaze(None)
                            active = False
                            print("lost face", chosen, "- gaze cleared")
                        face = max(items, key=lambda f: (f["xmax"] - f["xmin"]) *
                                   (f["ymax"] - f["ymin"]), default=None)
                        chosen, count = (face["id"] if face else None), 0
                    count += 1
                    x = face["xmin"] + face["xmax"] - 1 if face else 0
                    y = face["ymin"] + face["ymax"] - 1 if face else 0
                    if face is None or (abs(x) <= .15 and abs(y) <= .20):
                        if active:
                            gaze(None)  # Loss/settling clears immediately, outside the movement cap.
                            active = False
                            print("face", chosen, "centred - gaze cleared" if face else "lost - gaze cleared")
                        continue
                    now = monotonic()
                    if count >= 3 and now - last >= .5:
                        gaze({"x": x, "y": y, "size": face["ymax"] - face["ymin"], "turned": 0})
                        if not active:
                            print("looking toward face", chosen)
                        last, active = monotonic(), True
        finally:
            if not connection.closed:
                gaze(None)

if __name__ == "__main__":
    try:
        main(sys.argv[1] if len(sys.argv) > 1 else None)
    except KeyboardInterrupt:  # Ctrl-C: main() has cleared the face; a quiet end
        pass
    except (RuntimeError, lamp.LampError) as error:
        sys.exit(" ".join(str(error).split()))
