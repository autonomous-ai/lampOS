# Camera and microphone

## Background

`camera/jpeg` carries JPEG frames; `mic1/audio`, `mic2/audio` carry sound.
Read one of each.

## Before you start

Finish [Topics](02-topics.md).

On `pai sim` you will see a positive JPEG byte count, then
`No microphone samples. Check your input or use the full virtual lamp.` That is expected, not a fault.
`pai sim` sends a picture (its test card, or your webcam once you pick the room **This computer**, marked LIVE, in
Mirror's Change room) but never sound on `mic1/audio`.
Mirror's microphone button (the microphone icon) doesn't send sound either: in that room it turns what you say into
words on `voice/heard`, and only with a relay key set. Without a relay key, Mirror's microphone hears nothing.
For sound, use a robot with a microphone or the [full virtual lamp](../../../os/crates/sim/README.md#without-a-build-or-docker),
and enable both inputs on its browser page.

## Read one frame and one block

Save as `07-camera-and-mic.py`; run `python 07-camera-and-mic.py`.

```python
import base64
import pai

with pai.connect(timeout=5):
    names = {item["topic"] for item in pai.topics()}
    if "camera/jpeg" not in names:
        raise RuntimeError("camera/jpeg is not advertised")
    with pai.listen("camera/jpeg", timeout=3, queue_size=1) as frames:
        frame = next(frames)
    if frame.get("format") != "jpeg":
        raise RuntimeError("Expected JPEG")
    jpeg = base64.b64decode(frame["data"], validate=True)
    print("JPEG bytes:", len(jpeg))
    candidates = [name for name in ("mic2/audio", "mic1/audio") if name in names]
    if not candidates:
        raise RuntimeError("No microphone topic advertised")
    for topic in candidates:
        try:
            with pai.listen(topic, timeout=3, queue_size=4) as blocks:
                block = next(blocks)
        except pai.Timeout:
            continue
        header = block["audio"]
        if header["sample_format"] != "S16LE":
            raise RuntimeError("Expected S16LE audio")
        pcm = base64.b64decode(block["pcm_b64"], validate=True)
        print("Audio topic:", topic)
        print("Sample rate:", header["sample_rate"])
        print("Channels:", header["channels"])
        print("PCM bytes:", len(pcm))
        break
    else:
        print("No microphone samples. Check your input or use the full virtual lamp.")
```

## Check

With `pai sim`, expect a positive JPEG byte count followed by
`No microphone samples. Check your input or use the full virtual lamp.`
That is a successful run: the simulator sends an image and no audio.

With live audio, expect a positive PCM byte count. The full virtual lamp sends `mic1/audio`
when microphone input is enabled. The program tries it if `mic2/audio` is silent.

```text
JPEG bytes: <positive count>
Audio topic: mic2/audio
Sample rate: <device rate>
Channels: <device channels>
PCM bytes: <positive count>
```

Next → [Think fast](08-think-fast.md)
