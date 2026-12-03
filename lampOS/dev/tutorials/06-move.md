# A move

## Background

`lamp.move` plays your own frames, in degrees from standing, and waits until the body says it is done.
All zeros is standing; the body still keeps its own limits of reach and speed.

## Before you start

Finish [A reflex](05-reflex.md) and let its nod end. Stand the lamp fully (100% in the app) with
clear space around it: a partly standing lamp drops moves.

## Turn three degrees and back

Save as `06-move.py`; run `python 06-move.py`.

```python
import lamp

frames = [
    [0, 0, 0, 0, 0],
    [0, 0, 3, 0, 0],
    [0, 0, 0, 0, 0],
]
with lamp.connect(timeout=5):
    reply = lamp.move(frames, step_ms=1000, name="tutorial-turn", wait=True, timeout=20)
    if reply.get("name") != "tutorial-turn" or reply.get("state") != "over":
        raise RuntimeError("The body did not report this move complete")
    print("Body reported tutorial-turn complete")
```

## Check

```text
Body reported tutorial-turn complete
```

- **A frame** is `[head pitch, head roll, base yaw, shoulder, elbow]`: positive pitch is up,
  positive yaw is the lamp's right.
- **A move** starts and ends at zero and lasts 1.5 to 10 seconds.
- **The name** works like a filename: new frames under `tutorial-turn` replace the old ones.
- **A drop** raises `ServiceError` with the body's reason; no answer in time raises `Timeout`.
  Don't send it again by itself.

`lamp.gesture("nod")` waits the same way for a named gesture.

Next → [Camera and microphone](07-camera-and-mic.md)
