# Make a small custom move

## Goal

Describe a small base-yaw movement in degrees from standing.

**Time needed:** 5 minutes (up to 8 minutes for first-time setup).

## Background

`lamp.move` converts degrees to the body’s counts and signs. The body still applies its own reach, speed and gesture rules. Standing is the all-zero frame, not a raw motor encoder value.

In 0.1.32, `lamp.move` waits for the body’s completion report by default; this lesson writes `wait=True` explicitly. For an existing gesture instead of custom frames, `lamp.gesture("nod", timeout=20)` uses the same waiting behavior. With either helper, `wait=False` returns the raw delivery reply and does not establish completion.

## Before you start

Finish [Reflex](05-reflex.md). A standing, awake lamp with room to turn. A folded lamp stands up first, which can unfold the whole arm before the small turn. Its first move may be dropped. Finish setup and check that it is awake and standing before running this example; do not automatically resend a dropped move.

## Tasks

### 1. Prepare

Check the space around the lamp. The second frame below turns the base three degrees to the lamp’s right, then returns to its starting direction. Keep the other four joint values at zero.

### 2. Run the program

Save this as `06-move.py` in your working folder, then run `.venv/bin/python 06-move.py` with the same Python environment. Copy the whole block, without the Markdown fence lines.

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

### 3. Check the result

Expected output (device-dependent fields are shown in angle brackets):

```text
Body reported tutorial-turn complete
```

A move name is like a file name: reuse it. Keep `tutorial-turn` when editing these frames; the same name replaces the earlier move instead of consuming another name.

Each frame is `[head_pitch, head_roll, base_yaw, shoulder, elbow]`: positive pitch is up; positive yaw is the lamp’s right. These three frames span two one-second intervals after the move begins. Startup or standing can delay that beginning. This example uses yaw because pitch has a small reach and may be clamped on some lamps; changing the joint does not repair that limitation. Moves must start/end at zero, last 1.5–10 seconds and fit body constraints. In Mirror, filter `body/gesture` for acceptance/refusal/lifecycle messages and watch the joint view. With `wait=True`, the program waits for matching began and over events and prints completion only after the body reports over. The 20-second timeout bounds admission and completion, including startup delays; the requested turn itself takes two seconds after it begins. A dropped move raises `lamp.ServiceError` with the body’s reason, such as asleep, busy or held by a hand; missing completion raises `lamp.Timeout`. A body event or a drawing in Mirror is not independent physical verification. If it stays folded or no matching lifecycle appears, stop and check that it is awake and standing before continuing. Do not enlarge the move, automatically wake the lamp, or resend to debug a refusal.

## Summary

You sent a bounded custom move and waited for the body’s completion report.

## Next steps

Continue with [camera mic](07-camera-and-mic.md).
