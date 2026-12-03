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
