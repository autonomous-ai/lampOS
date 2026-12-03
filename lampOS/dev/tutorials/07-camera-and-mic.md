# Read camera and microphone data

## Background

`camera/jpeg` carries new base64 JPEGs; audio topics carry a header and base64 PCM.
This program decodes one of each and prints counts, without saving or playing their contents.

## Before you start

Finish [Topics](02-topics.md). Use a lamp whose camera/audio you may read; leave privacy
controls unchanged. Connect SDK does not grant camera permission or override microphone privacy.
Open Mirror’s Camera pane; keep Sound **Listen** off so room audio stays off your laptop speakers.
`lm sim` has no camera or microphone: this step needs a lamp.

## Inspect one frame and block

Save as `07-camera-and-mic.py`; run `.venv/bin/python 07-camera-and-mic.py`.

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

## Check

```text
JPEG bytes: <positive count>
Audio topic: mic2/audio
Sample rate: <device rate>
Channels: <device channels>
PCM bytes: <positive count>
```

Counts and rates vary. The program chooses mic2 if advertised, otherwise mic1.
A silent advertised stream times out after three seconds rather than switching microphones.
Check availability without changing privacy settings.

JPEG is an event stream, not a retained latest image. `camera/image` is a lamp-side
file reference, not a laptop path. Decoding does not prove capture age or image quality.

If you later add gaze, a folded lamp does not move even when `body/gaze` reports
`sent: true`. Finish standing setup first; this read-only lesson does not stand it up.

Next → [Ask the fast model](08-think-fast.md)
