"""CPU cost per call, one thread: turn-1-mini per 160 ms step (8 frames of 20 ms)
and Smart Turn v3.2 per verdict (8 s window). Host stand-in, named as such.
Usage: timing.py [STEPS]
"""
import platform
import statistics
import sys
import time

import numpy as np
import onnxruntime as ort
import torch

torch.set_num_threads(1)
torch.set_num_interop_threads(1)

from p99turn import Turn1MiniV2  # noqa: E402
from replay import SR, ST_MODEL, T1_REV, SmartTurn  # noqa: E402


def t1_steps(n):
    m = Turn1MiniV2(revision=T1_REV)
    s = m.stream()
    rng = np.random.default_rng(1)
    step = (rng.normal(0, 0.05, 2560)).astype(np.float32)  # 160 ms
    for _ in range(20):
        s.push([step])
    out = []
    for _ in range(n):
        t = time.perf_counter()
        s.push([step])
        out.append((time.perf_counter() - t) * 1000)
    return out


def st_verdicts(n):
    st = SmartTurn()
    so = ort.SessionOptions()
    so.intra_op_num_threads = 1
    so.inter_op_num_threads = 1
    st.sess = ort.InferenceSession(ST_MODEL, so, providers=["CPUExecutionProvider"])
    audio = (np.random.default_rng(2).normal(0, 0.05, 8 * SR)).astype(np.float32)
    for _ in range(3):
        st.p(audio)
    out = []
    for _ in range(n):
        t = time.perf_counter()
        st.p(audio)
        out.append((time.perf_counter() - t) * 1000)
    return out


def q(xs, p):
    xs = sorted(xs)
    return round(xs[min(len(xs) - 1, int(p * len(xs)))], 2)


if __name__ == "__main__":
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 500
    print("host", platform.machine(), platform.processor(), "1 thread")
    a = t1_steps(n)
    print(f"turn-1-mini per 160 ms step: p50 {q(a, .5)} ms, p90 {q(a, .9)}, p99 {q(a, .99)} (n {n}); "
          f"share of real time {round(statistics.median(a) / 160 * 100, 2)}%")
    b = st_verdicts(max(20, n // 10))
    print(f"Smart Turn v3.2 per verdict (features + model): p50 {q(b, .5)} ms, p90 {q(b, .9)} (n {len(b)})")
