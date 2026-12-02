<!-- checked: read-only -->
# 7. Camera and microphone

**Goal:** Take a frame from the lamp's camera, see how loud the room is, and read its microphone.

**Time:** 10 minutes

## Background

The camera's newest frame comes on `camera/jpeg` a few times a second, as a JPEG in base64
(`foxglove.CompressedImage`). How loud the room is comes on `ears/level`, and the microphone itself
on `mic2/audio`, in 20 ms pieces of 16-bit sound. Mirror shows the camera live and plays the
microphone.

What the camera sees and the microphone hears belongs to the people in the room: keep it to your
own desk, and share it with no one without asking.

## Prerequisites

[1. Connect, and open Mirror](01-connect.md) and [2. Topics](02-topics.md).

## Tasks

### 1 A frame from the camera

```pycon
>>> import base64, lamp
>>> from pathlib import Path
>>> lamp.connect("lamp-xxxx.local")
<lamp.Lamp ws://lamp-xxxx.local:8765 open>
>>> frame = next(lamp.listen("camera/jpeg", timeout=3))
>>> frame["format"], frame["frame_id"], sorted(frame)
('jpeg', 'camera', ['data', 'format', 'frame_id', 'timestamp'])
>>> Path("frame.jpg").write_bytes(base64.b64decode(frame["data"]))
22363
```

`frame.jpg` is what the lamp sees now, 320 by 240 pixels.

### 2 How loud the room is

```pycon
>>> lamp.latest("ears/level")
{'level_db': -52.59869, 'floor_db': -52.980476, 'own_voice': False}
```

`level_db` is the room's sound now, `floor_db` its quiet floor, and `own_voice` whether the sound
is the lamp's own speech.

### 3 The microphone itself

```pycon
>>> sound = next(lamp.listen("mic2/audio"))
>>> sound["audio"]
{'channels': 1, 'sample_format': 'S16LE', 'sample_rate': 16000, 'sequence': 1248755}
>>> len(base64.b64decode(sound["pcm_b64"]))
640
```

640 bytes are 320 samples: 20 ms of 16 kHz sound. `lamp.listen("mic2/audio")` gives 50 of them a
second, to record or to hear.

## Summary

The camera, the room's loudness and the microphone are topics like any other: `latest` for a kept
value such as the loudness, `next(lamp.listen(...))` for a stream's next frame or sound.

## Next steps

[8. Think fast](08-think-fast.md).
