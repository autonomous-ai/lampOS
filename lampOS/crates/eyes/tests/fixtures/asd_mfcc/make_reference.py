"""The reference for asd::mfcc's test (#9157): python_speech_features' MFCCs, as Light-ASD's
Columbia_test.py takes them (`mfcc(audio, 16000, numcep=13, winlen=0.025, winstep=0.010)` with its
defaults), of a made-up signal (never a voice), and twenty of the signal's samples, so the test can check it
makes the same signal.

    python3 make_reference.py > reference.json     # needs numpy, scipy and python_speech_features

The signal is `made_up()` in asd/mfcc.rs, number for number, 0.5 s in five tenths: a triangle chirp from 200
Hz to 3.2 kHz, two triangle tones (440 Hz and 3.1 kHz) in noise, silence, a 150 Hz triangle clipped at full
scale, and loud noise. It is made with integers only, so both languages make the same samples.
python_speech_features pads a last part frame the eyes never make: only whole windows are kept.
"""
import json
import sys

import numpy as np
from python_speech_features import mfcc

SAMPLES = 8000


def triangle(phase, amplitude):
    """A triangle of +-amplitude from a 32-bit phase."""
    p = phase >> 16
    t = p if p < 32768 else 65535 - p
    return t * 2 * amplitude // 32767 - amplitude


def made_up():
    out, st = [], 12345
    chirp = tone_a = tone_b = clip = 0
    for n in range(SAMPLES):
        st = (st * 1103515245 + 12345) % (1 << 31)
        part = n // 1600
        if part == 0:
            chirp = (chirp + 53687091 + n * 503000) % (1 << 32)
            x = triangle(chirp, 8000)
        elif part == 1:
            tone_a = (tone_a + 118111600) % (1 << 32)
            tone_b = (tone_b + 832149914) % (1 << 32)
            x = triangle(tone_a, 6000) + triangle(tone_b, 3000) + (st >> 16) % 401 - 200
        elif part == 2:
            x = 0
        elif part == 3:
            clip = (clip + 40265318) % (1 << 32)
            x = triangle(clip, 40000)
        else:
            x = (st >> 16) % 16001 - 8000
        out.append(max(-32768, min(32767, x)))
    return out


def main():
    signal = made_up()
    frames = mfcc(np.array(signal, np.int16), 16000, numcep=13, winlen=0.025, winstep=0.010)
    whole = (SAMPLES - 400) // 160 + 1
    json.dump({"samples": SAMPLES, "first_samples": signal[4790:4810],
               "frames": [[float(v) for v in frame] for frame in frames[:whole]]}, sys.stdout)


if __name__ == "__main__":
    main()
