"""The reference for own_speech's model test (#9157): Silero VAD's probabilities under ONNX Runtime, as the silero-vad
package runs it, window by window with its state carried, on a made-up signal (never a voice), and twenty of the
signal's samples, so the test can check it makes the same signal.

    python3 make_reference.py MODEL.onnx > reference.json     # needs numpy and onnxruntime

The signal is `made_up()` in own_speech/tests.rs, number for number: an LCG's noise of +-200, and from 0.5 to 1.5 s
and 2.0 to 2.6 s a pulse train through three two-pole resonators (700, 1220 and 2600 Hz), made with additions and
multiplications only, so both languages make the same samples.
"""
import json
import math
import sys

import numpy as np
import onnxruntime as ort

R = [(1.876397, -0.950231), (1.706480, -0.924465), (0.994942, -0.906491)]
SAMPLES = 48000


def made_up():
    out, st, ys, next_pulse = [], 12345, [[0.0, 0.0] for _ in R], 0
    for n in range(SAMPLES):
        st = (st * 1103515245 + 12345) % (1 << 31)
        noise = (st >> 16) % 401 - 200
        tenth = n // 1600
        voiced = 5 <= tenth < 15 or 20 <= tenth < 26
        x = 0.0
        if n == next_pulse:
            next_pulse = n + 100 + (n // 800) % 7 * 5
            if voiced:
                x = 300.0 * (1 + (n // 1200) % 3)
        for i, (a1, a2) in enumerate(R):
            y = a1 * ys[i][0] + a2 * ys[i][1] + x
            ys[i][1] = ys[i][0]
            ys[i][0] = y
            x = y * 0.5
        out.append(max(-32768, min(32767, math.floor(x + 0.5) + noise)))
    return out


def main():
    o = ort.SessionOptions()
    o.intra_op_num_threads = 1
    o.inter_op_num_threads = 1
    s = ort.InferenceSession(sys.argv[1], sess_options=o, providers=["CPUExecutionProvider"])
    x = np.array(made_up(), np.float32) / 32768.0
    state, ctx, probs = np.zeros((2, 1, 128), np.float32), np.zeros(64, np.float32), []
    for k in range(len(x) // 512):
        w = x[k * 512:(k + 1) * 512]
        p, state = s.run(None, {"input": np.concatenate([ctx, w])[None, :], "state": state,
                                "sr": np.array(16000, np.int64)})
        probs.append(float(p[0, 0]))
        ctx = w[-64:]
    json.dump({"samples": SAMPLES, "first_samples": made_up()[7990:8010], "probabilities": probs}, sys.stdout)


if __name__ == "__main__":
    main()
