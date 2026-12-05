# A move

## Background

`lamp.move` plays your frames and waits until the body is done.
Frames are in degrees from standing. All zeros is standing.

## Before you start

Finish [A reflex](05-reflex.md). Stand the lamp fully (100% in the app), with clear space around it.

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

- **A frame** is `[head pitch, head roll, base yaw, shoulder, elbow]`. Positive pitch is up.
  Positive yaw is the lamp's right.
- **A move** starts and ends at all zeros, and lasts 1.5 to 10 seconds.
- **The name** works like a filename: new frames under it replace the old move.

Next → [Camera and microphone](07-camera-and-mic.md)
