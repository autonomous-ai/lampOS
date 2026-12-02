# Read camera and microphone data

## Goal

Inspect one camera frame and one audio block without displaying, saving or playing their contents.

**Time needed:** 5 minutes (up to 8 minutes for first-time setup).

## Background

`camera/jpeg` is an event stream of base64 JPEGs in JSON. It has no retained latest value; wait for one new frame with a bounded listener. Audio topics carry an `audio` header plus base64 PCM samples. Topic names are discovered; not every lamp has `mic1/audio`.

## Before you start

Finish [Topics](02-topics.md). Camera/audio permission for this developer lamp. Keep privacy controls as found. This page only reads and prints byte counts.

Enabling the independent developer kit does not grant a camera permit or override microphone privacy. A connected bridge alone does not establish that either stream is available.

If you later extend this into a camera-following program, `body/gaze` does nothing while the lamp is folded, even when its reply says `sent: true`. Complete setup and check that it is awake and standing before asking it to gaze. Reading a camera frame does not establish that the body can move; this read-only tutorial does not stand the lamp up.

## Tasks

### 1. Prepare

Open Mirror’s Camera pane, but leave its Sound **Listen** button off. The Python program below prints counts, never the image, PCM samples or transcript.

### 2. Run the program

Save this as `07-camera-and-mic.py` in your working folder, then run `.venv/bin/python 07-camera-and-mic.py` with the same Python environment. Copy the whole block, without the Markdown fence lines.

```python
import base64
import lamp

with lamp.connect(timeout=5):
    names = {item["topic"] for item in lamp.topics()}
    if "camera/jpeg" not in names:
        raise RuntimeError("camera/jpeg is not advertised")
    with lamp.listen("camera/jpeg", timeout=3, queue_size=1) as frames:
        frame = next(frames)
    if frame.get("format") != "jpeg":
        raise RuntimeError("Expected JPEG")
    jpeg = base64.b64decode(frame["data"], validate=True)
    print("JPEG bytes:", len(jpeg))
    candidates = [name for name in ("mic2/audio", "mic1/audio") if name in names]
    if not candidates:
        raise RuntimeError("No microphone topic advertised")
    topic = candidates[0]
    with lamp.listen(topic, timeout=3, queue_size=4) as blocks:
        block = next(blocks)
    header = block["audio"]
    if header["sample_format"] != "S16LE":
        raise RuntimeError("Expected S16LE audio")
    pcm = base64.b64decode(block["pcm_b64"], validate=True)
    print("Audio topic:", topic)
    print("Sample rate:", header["sample_rate"])
    print("Channels:", header["channels"])
    print("PCM bytes:", len(pcm))
```

### 3. Check the result

Expected output (device-dependent fields are shown in angle brackets):

```text
JPEG bytes: <positive count>
Audio topic: mic2/audio
Sample rate: <device rate>
Channels: <device channels>
PCM bytes: <positive count>
```

Counts and rates depend on the lamp. If no camera frame arrives within three seconds, the program raises `lamp.Timeout` and closes the connection; check whether the camera is available and enabled without changing its privacy setting. This chooses mic2 when advertised, otherwise mic1; an advertised but silent stream times out rather than silently changing microphones. In Mirror, the **Camera** pane displays the JPEG. Keep **Listen** off for this tutorial: it would play room audio on your laptop. `camera/image` is a lamp-side file reference; its path is not a file on your laptop. A frame read or successful base64 decode does not prove its age, visible scene, or image quality.

## Summary

You discovered available sources and decoded their wire format without retaining room recordings.

## Next steps

Continue with [think fast](08-think-fast.md).
