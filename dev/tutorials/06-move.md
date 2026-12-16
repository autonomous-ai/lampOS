# A move

## Background

`pai.move` plays your frames and waits for the end.
Frames are in degrees from standing. All zeros is standing.

Use these frames only on the desk lamp or its simulator. A robot without an arm may
omit `body/mood`. Calling an absent service raises `pai.UnknownService`. Check
`pai.services()` before sending a move and skip this lesson on other bodies.

## Before you start

Finish [A reflex](05-reflex.md). A real robot: stand it fully (100% in the app), space clear.
`pai mirror` shows a simulated one.

## Turn three degrees and back

Save as `06-move.py`; run `python 06-move.py`.

```python
import pai

frames = [
    [0, 0, 0, 0, 0],
    [0, 0, 3, 0, 0],
    [0, 0, 0, 0, 0],
]
with pai.connect(timeout=5):
    reply = pai.move(frames, step_ms=1000, name="tutorial-turn", wait=True, timeout=20)
    if reply.get("name") != "tutorial-turn" or reply.get("state") != "over":
        raise RuntimeError("The body did not report this move complete")
    print("Body reported tutorial-turn complete")
```

## Check

```text
Body reported tutorial-turn complete
```

- **A frame** is `[head pitch, head roll, base yaw, shoulder, elbow]`. Positive pitch is up.
  Positive yaw is the robot's right.
- **A move** starts and ends at all zeros, and lasts 1.5 to 10 seconds.
- **The name** is like a filename: new frames replace it.

Next → [Camera and microphone](07-camera-and-mic.md)
