"""#9658 (B): Smart Turn v3.2 (the lamp's model) against p99lab turn-1-mini on the
1,167 held-out human clips (pipecat-ai/smart-turn-data-v3.2-test @ dfc17924,
shards 4-5, human English and Spanish), at the same pauses.

Each clip is replayed as lampOS's endpoint-eval does: 600 ms lead-in, the clip,
2.5 s tail, a -63 dBFS noise floor. Pauses come from Silero VAD (32 ms windows,
speech at 0.5), so both models are judged at identical pauses. A pause that
speech resumes after is internal: ending there is a split (a cut-off). The pause
after the clip's last speech is final: for a finished clip its end time is the
delay; for an unfinished clip an end before 1,200 ms ends it early.

Policies (each pause, ms from its start):
  product  Smart Turn asked at 200 ms; with >= 800 ms of speech so far, p >= 0.9
           ends at 400, p < 0.5 at 1,500, else 1,200; a shorter line ends at
           600, or 1,500 if p < 0.01.
  t1@c,t   turn-1-mini's eot score at c ms >= t ends at c, else the product's.
  both@c,t the same, and Smart Turn's p >= 0.9 too.
Only numbers are written. Usage: replay.py OUT.json [LIMIT]
"""
import glob
import io
import json
import math
import sys
import time

import numpy as np
import onnxruntime as ort
import pyarrow.parquet as pq
import soundfile as sf
import torch
from p99turn import Turn1MiniV2
from silero_vad import load_silero_vad
from transformers import WhisperFeatureExtractor

SR = 16000
T1_REV = "d548240397d5449901559eb09f87cdfcad70420e"
ST_MODEL = "models/smart-turn-v3.2-gpu.onnx"


def clips(limit=None):
    n = 0
    for f in sorted(glob.glob("data/**/*.parquet", recursive=True)):
        t = pq.read_table(f)
        for r in t.to_pylist():
            if r["synthetic"] or r["language"] not in ("eng", "spa"):
                continue
            audio, sr = sf.read(io.BytesIO(r["audio"]["bytes"]), dtype="float32")
            if audio.ndim > 1:
                audio = audio.mean(axis=1)
            assert sr == SR, sr
            yield dict(id=r["id"], dataset=r["dataset"], finished=bool(r["endpoint_bool"]), audio=audio)
            n += 1
            if limit and n >= limit:
                return


def stream_of(audio, rng):
    s = np.concatenate([np.zeros(int(0.6 * SR), np.float32), audio, np.zeros(int(2.5 * SR), np.float32)])
    return (s + rng.normal(0, 10 ** (-63 / 20), s.shape)).astype(np.float32)


def speech_windows(vad, s):
    """Silero's speech flag per 32 ms window (512 samples)."""
    vad.reset_states()
    flags = []
    for i in range(0, len(s) - 511, 512):
        p = vad(torch.from_numpy(s[i:i + 512]), SR).item()
        flags.append(p >= 0.5)
    return flags


def pauses(flags):
    """(start_ms, length_ms, speech_ms_before, final) for each run of
    non-speech after speech; final when no speech follows."""
    W = 32
    out, speech, i = [], 0, 0
    seen = False
    while i < len(flags):
        if flags[i]:
            seen = True
            speech += W
            i += 1
            continue
        j = i
        while j < len(flags) and not flags[j]:
            j += 1
        if seen:
            out.append((i * W, (j - i) * W, speech, j >= len(flags)))
        i = j
    return out


class SmartTurn:
    def __init__(self):
        self.sess = ort.InferenceSession(ST_MODEL, providers=["CPUExecutionProvider"])
        self.fe = WhisperFeatureExtractor(chunk_length=8)
        self.name = self.sess.get_inputs()[0].name

    def p(self, audio):
        audio = audio[-8 * SR:]
        f = self.fe(audio, sampling_rate=SR, return_tensors="np", padding="max_length",
                    max_length=8 * SR, truncation=True, do_normalize=True)
        x = f.input_features.astype(np.float32)
        return float(self.sess.run(None, {self.name: x})[0].reshape(-1)[0])


def eot_track(model, s):
    st = model.stream()
    scores = []
    for i in range(0, len(s) - 319, 320):
        out = st.push([s[i:i + 320]])
        for v in out["eot"][0]:
            scores.append(float(v))
    return scores  # one per finished 20 ms frame


def product_end(p, speech_ms):
    if speech_ms >= 800:
        return 400 if p >= 0.9 else (1500 if p < 0.5 else 1200)
    return 1500 if p < 0.01 else 600


def main(out_path, limit=None):
    rng = np.random.default_rng(9658)
    vad = load_silero_vad()
    st = SmartTurn()
    t1 = Turn1MiniV2(revision=T1_REV)
    rows, began = [], time.time()
    for c in clips(limit):
        s = stream_of(c["audio"], rng)
        flags = speech_windows(vad, s)
        eot = eot_track(t1, s)
        for start, length, speech, final in pauses(flags):
            at200 = (start + 200) * SR // 1000
            p = st.p(s[:at200]) if length >= 200 or final else None
            t1s = {cm: (eot[(start + cm) // 20 - 1] if (start + cm) // 20 - 1 < len(eot) else None)
                   for cm in (200, 300, 400, 500, 600)}
            rows.append(dict(clip=c["id"], dataset=c["dataset"], finished=c["finished"], final=final,
                             pause_ms=length, speech_ms=speech, st=p, t1=t1s))
        if len(rows) and len({r["clip"] for r in rows}) % 100 == 0:
            print(len({r["clip"] for r in rows}), "clips", round(time.time() - began), "s", file=sys.stderr)
    json.dump(dict(rows=rows), open(out_path, "w"))
    print(len(rows), "pauses in", len({r["clip"] for r in rows}), "clips", file=sys.stderr)


if __name__ == "__main__":
    main(sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else None)
