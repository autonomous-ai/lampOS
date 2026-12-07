"""Independent listening marks on a stopped, isolated RAM microphone buffer (#9658).

Use from the operator's capture process. No reference, detector timestamps,
backend timings, arm or transcript are shown. Only numeric marks and the
operator's categorical verdict are returned.
"""

import math

from acoustic_capture import RATE, capture_slice


def sample_at(text, duration, rate):
    t = float(text)
    if not math.isfinite(t) or not 0 <= t <= duration:
        raise ValueError("time is outside the clip")
    return round(t * rate)


def mark_clip(pcm, origin, listen, read=input, tell=print):
    duration = len(pcm) / RATE
    tell(f"Clip length {duration:.3f} s. Times are relative to its beginning.")
    tell("p START END plays a slice. m ASK_END ANSWER_START records two marks.")
    tell("Mark the first word of the requested answer; skip chimes and stock openers.")
    tell("n records no answer; u records uncertainty. Overlap is allowed.")
    while True:
        try:
            fields = read("mark> ").split()
            if fields in (["u"], ["n"]):
                return {"reason": "unknown" if fields == ["u"] else "no_answer"}
            if len(fields) != 3 or fields[0] not in ("m", "p"):
                raise ValueError("use p, m, n or u")
            a, b = [sample_at(f, duration, RATE) for f in fields[1:]]
            if fields[0] == "p":
                if a >= b:
                    raise ValueError("playback needs a positive interval")
                listen(pcm[a:b])
                continue
            if b == len(pcm):
                raise ValueError("answer onset must be inside the clip")
            return {
                "reason": "marked",
                "origin_mac_s": origin,
                "rate": RATE,
                "ask_end": a,
                "answer_start": b,
            }
        except ValueError as exc:
            tell(str(exc))


def mark_play(buffer, play, end_mac_s, headphone_device):
    """Call after capture stops and before buffer disposal. Output device is explicit.

    The caller selects a scored play/isolated window independently of both
    endpoints, bounded before any other play. Keep the marks by utterance ID.
    """
    import sounddevice as sd

    window = capture_slice(buffer, play["t0"] - 0.7, end_mac_s)
    if window is None:
        return {"reason": "capture_discontinuity"}
    origin, pcm = window
    try:

        def listen(samples):
            sd.play(samples, samplerate=RATE, device=headphone_device, blocking=True)

        print("Playing the isolated clip once through the selected headphones.")
        listen(pcm)
        return mark_clip(pcm, origin, listen)
    finally:
        pcm.fill(0)
