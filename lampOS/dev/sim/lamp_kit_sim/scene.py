"""Synthetic room observations on the same 36-second timeline as the desk occupant."""


def activity(t):
    phase = t % 36
    if phase < 4 or phase >= 25:
        away = int(phase - 25 if phase >= 25 else phase + (60 if t < 36 else 11))
        return {"state": "away", "for_s": away, "sitting_s": 0, "baseline": False}
    since = int(phase - 4)
    if phase < 15:
        state, start = "at_desk", 4
    elif phase < 21:
        state, start = "head_down", 15
    else:
        state, start = "at_desk", 21
    return {"state": state, "for_s": int(phase - start), "sitting_s": since, "baseline": since >= 5}


def music_playing(t):
    return 5 <= t % 36 < 23


def sound_classes(t, now_us, own_voice):
    if own_voice:
        return {"status": "unavailable", "reason": "own_voice"}
    return {
        "status": "scored",
        "model_id": "sim-desk-v1",
        "own_voice": "clear",
        "window": {
            "start_us": now_us - 500_000,
            "end_us": now_us,
            "completed_us": now_us,
            "capture_epoch": 1,
        },
        "scores": {
            "speech": 0.03,
            "music": 0.92 if music_playing(t) else 0.02,
            "laughter": 0.01,
            "door": 0.0,
            "footsteps": 0.8 if 4 <= t % 36 < 5 else 0.0,
        },
    }
