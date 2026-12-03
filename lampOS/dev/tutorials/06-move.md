# Make a small custom move

## Background

`lamp.move` takes degrees from standing and waits for the body’s completion report.
The all-zero frame is standing; the body still enforces reach, speed and gesture rules.

## Before you start

Finish [Reflex](05-reflex.md) and wait for its nod to finish. Check clear space and an
awake lamp, standing fully (100% in the app): a partly standing lamp drops moves. A folded lamp stands up first, moving its whole arm, and may drop
the first move. Complete setup before running; do not automatically resend a drop.

## Turn three degrees and return

Save as `06-move.py`; run `.venv/bin/python 06-move.py`.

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

Frames are `[head_pitch, head_roll, base_yaw, shoulder, elbow]`; positive pitch is up,
positive yaw is the lamp’s right. Keep the other joints zero. These frames span two
one-second intervals after beginning; startup can take longer. Moves must start/end
at zero, last 1.5–10 seconds and fit body constraints. Pitch has limited reach and may clamp.

Reuse `tutorial-turn` like a file name when editing: the name replaces the earlier move.
`wait=True` waits for matching began/over events within 20 seconds, including admission.
A drop raises `ServiceError` with the body’s reason; missing completion raises `Timeout`.
`wait=False` reports delivery only. `lamp.gesture` offers the same waiting behavior for named gestures.

Watch the body and Mirror’s `body/gesture` row. A body report or drawing is not independent
physical verification. If the move fails, stop; do not enlarge it, wake the lamp automatically,
or resend to diagnose the refusal.

Next → [Read camera and microphone data](07-camera-and-mic.md)
