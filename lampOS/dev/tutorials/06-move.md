# Make a small custom move

## Goal

Describe a small base-yaw movement in degrees from standing.

**Time needed:** 5 minutes (up to 8 minutes for first-time setup).

## Background

`lamp.move` converts degrees to the body’s counts and signs. The body still applies its own reach, speed and gesture rules. Standing is the all-zero frame, not a raw motor encoder value.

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
    reply = lamp.move(frames, step_ms=1000, name="tutorial-turn", timeout=5)
    if reply.get("sent") is not True:
        raise RuntimeError("Move request was not delivered")
    print("Move datagram sent; observe the body before claiming it played")
```

### 3. Check the result

Expected output (device-dependent fields are shown in angle brackets):

```text
Move datagram sent; observe the body before claiming it played
```

A move name is like a file name: reuse it. Keep `tutorial-turn` when editing these frames; the same name replaces the earlier move instead of consuming another name.

Each frame is `[head_pitch, head_roll, base_yaw, shoulder, elbow]`: positive pitch is up; positive yaw is the lamp’s right. These three frames span two one-second intervals after the move begins. Startup or standing can delay that beginning. This example uses yaw because pitch has a small reach and may be clamped on some lamps; changing the joint does not repair that limitation. Moves must start/end at zero, last 1.5–10 seconds and fit body constraints. In Mirror, filter `body/gesture` for acceptance/refusal/lifecycle messages and watch the joint view. A returned `sent` value, or a drawing in Mirror, is not independent physical verification. A sleeping or otherwise constrained lamp can drop a delivered move later; `sent: true` and exit 0 do not mean it played. If it stays folded or no matching lifecycle appears, stop and check that it is awake and standing before continuing. Do not enlarge the move, automatically wake the lamp, or resend to debug a refusal.

## Summary

You sent a bounded custom move through the body’s normal gesture path.

## Next steps

Continue with [camera mic](07-camera-and-mic.md).
