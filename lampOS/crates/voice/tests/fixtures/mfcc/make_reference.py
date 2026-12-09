"""The reference for lamp-voice's MFCC (`mfcc_for_eyes`, LAMP_VOICE_MFCC_FOR_EYES): a made-up signal, never a voice,
through python_speech_features.mfcc with the defaults Light-ASD was trained on.

The signal is integers only, so Rust makes the same samples bit for bit (`mfcc_for_eyes::tests::signal`):
two triangle waves and a linear congruential noise, its level stepping every 0.1 s.

Run with python_speech_features 0.6 and numpy: python3 make_reference.py > reference.json
"""
import json
import numpy
import python_speech_features as psf

def signal(n=9600):
    out, x = [], 12345
    for i in range(n):
        t1 = i % 61
        v1 = (t1 if t1 < 31 else 61 - t1) * 400 - 6000
        t2 = i % 23
        v2 = (t2 if t2 < 12 else 23 - t2) * 150 - 900
        x = (1103515245 * x + 12345) % (1 << 31)
        v3 = ((x >> 16) % 2001) - 1000
        level = 1 + (i // 1600) % 4
        v = (v1 + v2) * level // 4 + v3
        out.append(max(-32768, min(32767, v)))
    return out

s = signal()
feat = psf.mfcc(numpy.array(s, dtype=numpy.int16), 16000, numcep=13, winlen=0.025, winstep=0.010)
# Only whole windows: the library pads the last with zeros, the lamp's stream never does.
whole = 1 + (len(s) - 400) // 160
print(json.dumps({"samples": len(s), "first": s[:8], "frames": [[round(float(v), 9) for v in row] for row in feat[:whole]]}))
