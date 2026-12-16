# Camera frames

For a desk arrival, start with `room/presence`. Use a picture only if the
task needs one and the user has authorized the capture. Respect camera
privacy and keep image bytes out of logs.

On the virtual lamp, check a test frame without saving it.

```python
import base64
import pai

with pai.connect():
    with pai.listen("camera/jpeg", timeout=5) as frames:
        frame = next(frames)
    image = base64.b64decode(frame["data"], validate=True)
    if frame.get("format") != "jpeg" or not image.startswith(b"\xff\xd8"):
        raise ValueError("Expected a JPEG frame")
    print("JPEG bytes", len(image))
```

The bridge produces `camera/jpeg` from the latest frame. Inspect its
`timestamp` before using it for timing. A simulated image tests decoding
only. An unavailable or timed-out camera is not evidence of an empty room.
