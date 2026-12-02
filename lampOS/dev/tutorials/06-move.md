<!-- checked: fake -->
# 6. Move the lamp

**Goal:** Play a move of your own with `lamp.move`, in degrees, and watch the lamp and Mirror do it.

**Time:** 10 minutes

## Background

A move is a few poses, `step_ms` apart, that the body plays smoothly from one to the next, as it
plays its own gestures. Each pose is five joints' degrees from the way the lamp stands: head pitch
(up is positive), head roll, base yaw (toward the lamp's right is positive), shoulder and elbow.

The body keeps every move safe and lifelike. It plays a move that begins and ends standing,
`[0, 0, 0, 0, 0]`, lasts 1.5 to 10 seconds, and keeps each joint within its reach and speed; it
drops any other, and says why on `body/gesture`.

## Prerequisites

[5. Your first reflex](05-reflex.md). The lamp standing, with room around it.

## Tasks

### 1 The joints, in a move's order

```pycon
>>> import lamp
>>> lamp.connect("lamp-xxxx.local")
<lamp.Lamp ws://lamp-xxxx.local:8765 open>
>>> lamp.MOVE_JOINTS
('head_pitch', 'head_roll', 'base_yaw', 'shoulder', 'elbow')
```

`body/joint_states` lists its joints in another order; there, each joint is named.

### 2 Look up, and back

```pycon
>>> gestures = lamp.listen("body/gesture")
>>> lamp.move([[0, 0, 0, 0, 0], [12, 0, 0, 0, 0], [0, 0, 0, 0, 0]], step_ms=750, name="look-up")
{'sent': True}
>>> next(gestures)
{'name': 'look-up', 'state': 'began'}
>>> next(gestures)
{'name': 'look-up', 'state': 'over'}
```

Three poses 750 ms apart: the head up 12 degrees, and back, in 1.5 seconds. Mirror's lamp does
the same.

### 3 A curious tilt

```pycon
>>> lamp.move([[0, 0, 0, 0, 0], [6, 10, 0, 0, 0], [6, 10, 0, 0, 0], [0, 0, 0, 0, 0]], step_ms=600, name="curious-tilt")
{'sent': True}
>>> next(gestures)
{'name': 'curious-tilt', 'state': 'began'}
>>> next(gestures)
{'name': 'curious-tilt', 'state': 'over'}
>>> gestures.close()
```

The head up a little and tilted, held a moment, and back. Small moves read as alive; big, fast
ones as a machine.

### 4 What the lamp is sent

`lamp.move` turns degrees into the body's encoder counts, 4,096 a turn, with the head's pitch
counted the other way:

```pycon
>>> lamp.move_counts([[0, 0, 0, 0, 0], [12, 0, 0, 0, 0], [0, 0, 0, 0, 0]])
[[0, 0, 0, 0, 0], [-137, 0, 0, 0, 0], [0, 0, 0, 0, 0]]
```

## Summary

`lamp.move(frames, step_ms, name)` plays poses in degrees from standing; the body judges each move
and tells how it went on `body/gesture`.

## Next steps

[7. Camera and microphone](07-camera-and-mic.md).
