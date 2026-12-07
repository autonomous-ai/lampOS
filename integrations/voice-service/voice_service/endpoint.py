"""End of turn on the uplink audio: an energy VAD per 20 ms frame, then Smart Turn v3.2 at the likely end.
Silero VAD by default; the energy threshold remains for tests.

feed() is called for every frame and returns events; Smart Turn itself runs in a thread, started by the session.
"""
import glob
import os
from dataclasses import dataclass

import numpy as np

from .protocol import FRAME_MS, RATE_IN


@dataclass
class Event:
    kind: str          # "speech_start" | "likely_end" | "resume"
    t: float           # monotonic time of the frame's end
    silence_ms: int = 0


class SileroVAD:
    """Silero VAD v6 (MIT; the ONNX from the silero-vad wheel, not committed): speech probability per 32 ms
    (512 samples at 16 kHz, with the model's 64-sample context), state kept per session. Hysteresis as silero's
    own iterator: speech from p >= on, back to silence below off."""
    _sessions = {}

    def __init__(self, path: str, on: float = 0.5, off: float = 0.35):
        import onnxruntime as ort
        if path not in SileroVAD._sessions:
            so = ort.SessionOptions()
            so.intra_op_num_threads = 1
            so.inter_op_num_threads = 1
            SileroVAD._sessions[path] = ort.InferenceSession(path, sess_options=so, providers=["CPUExecutionProvider"])
        self.sess = SileroVAD._sessions[path]
        self.on, self.off = on, off
        self.state = np.zeros((2, 1, 128), dtype=np.float32)
        self.context = np.zeros(64, dtype=np.float32)
        self.pending = np.zeros(0, dtype=np.float32)
        self.sr = np.array(16000, dtype=np.int64)
        self.p = 0.0
        self.speech = False

    def voiced(self, frame: bytes) -> bool:
        x = np.frombuffer(frame, dtype=np.int16).astype(np.float32) / 32768
        self.pending = np.concatenate([self.pending, x])
        while len(self.pending) >= 512:
            chunk, self.pending = self.pending[:512], self.pending[512:]
            inp = np.concatenate([self.context, chunk])[None, :]
            out, self.state = self.sess.run(None, {"input": inp, "state": self.state, "sr": self.sr})
            self.context = chunk[-64:]
            self.p = float(out[0][0])
            if self.speech and self.p < self.off:
                self.speech = False
            elif not self.speech and self.p >= self.on:
                self.speech = True
        return self.speech


class Endpointer:
    def __init__(self, energy: float, likely_end_ms: int, keep_s: float = 8.0, vad: "SileroVAD | None" = None,
                 min_speech_ms: int = 0):
        self.energy = energy
        self.vad = vad   # None: the energy threshold (tests); else Silero
        self.likely_end_ms = likely_end_ms
        self.speaking = False        # inside a turn (speech seen, not yet reset)
        self.silence_ms = 0
        self.speech_ms = 0           # voiced time since the turn's start
        self.voiced_run_ms = 0       # voiced time since the last silence (barge-in)
        self.speech_end_t = None     # time of the end of the last voiced frame
        self.likely_sent = False
        self.audio = bytearray()     # this turn's audio, for Smart Turn (last keep_s)
        self.keep = int(keep_s * RATE_IN * 2)
        self.min_speech_ms = min_speech_ms   # a turn opens only after this much continuous speech
        self.onset = bytearray()             # speech before the turn opened (kept for Smart Turn)
        self.onset_ms = 0
        self.onset_t = None
        self.last_voiced = False
        self.gate = None                     # (frame, voiced, t) -> voiced; the session's echo gate

    def reset(self):
        self.speaking = False
        self.silence_ms = self.speech_ms = self.voiced_run_ms = 0
        self.speech_end_t = None
        self.likely_sent = False
        self.audio.clear()
        self.onset.clear()
        self.onset_ms = 0
        self.onset_t = None

    @staticmethod
    def rms(frame: bytes) -> float:
        x = np.frombuffer(frame, dtype=np.int16).astype(np.float32)
        return float(np.sqrt(np.mean(x * x))) if len(x) else 0.0

    def feed(self, frame: bytes, t: float) -> list[Event]:
        ms = len(frame) * 1000 // (RATE_IN * 2) or FRAME_MS
        voiced = self.vad.voiced(frame) if self.vad is not None else self.rms(frame) > self.energy
        self.raw_voiced = voiced                    # before the echo gate
        if self.gate is not None:
            voiced = self.gate(frame, voiced, t)   # speech beyond the reply's own echo only
        self.last_voiced = voiced
        ev = []
        if voiced:
            self.voiced_run_ms += ms
            if not self.speaking:
                if self.onset_t is None:
                    self.onset_t = t
                self.onset += frame
                self.onset_ms += ms
                if self.onset_ms < self.min_speech_ms:
                    return ev
                self.speaking = True
                self.audio += self.onset[: len(self.onset) - len(frame)]   # this frame is added below
                self.speech_ms = self.onset_ms - ms
                ev.append(Event("speech_start", self.onset_t))
                self.onset.clear()
                self.onset_ms = 0
                self.onset_t = None
            elif self.likely_sent:
                ev.append(Event("resume", t, self.silence_ms))
            self.likely_sent = False
            self.silence_ms = 0
            self.speech_ms += ms
            self.speech_end_t = t
        else:
            self.voiced_run_ms = 0
            if not self.speaking and self.onset_ms:
                self.onset.clear()      # a gap before min_speech_ms: that burst opens no turn
                self.onset_ms = 0
                self.onset_t = None
            if self.speaking:
                self.silence_ms += ms
        if self.speaking:
            self.audio += frame
            if len(self.audio) > self.keep:
                del self.audio[: len(self.audio) - self.keep]
            if not self.likely_sent and self.silence_ms >= self.likely_end_ms:
                self.likely_sent = True
                ev.append(Event("likely_end", t, self.silence_ms))
        return ev

    def audio_f32(self) -> np.ndarray:
        return np.frombuffer(bytes(self.audio), dtype=np.int16).astype(np.float32) / 32768


class SmartTurn:
    """pipecat-ai Smart Turn v3.2 (BSD-2-Clause, Whisper-tiny encoder, ONNX on CPU): from the last 8 s of audio,
    is the turn complete?"""

    def __init__(self, path: str = ""):
        import onnxruntime as ort
        from transformers import WhisperFeatureExtractor
        path = path or glob.glob(os.path.expanduser(
            "~/.cache/huggingface/hub/models--pipecat-ai--smart-turn-v3/snapshots/*/smart-turn-v3.2-cpu.onnx"))[0]
        so = ort.SessionOptions()
        so.intra_op_num_threads = 1
        so.inter_op_num_threads = 1
        self.sess = ort.InferenceSession(path, sess_options=so, providers=["CPUExecutionProvider"])
        self.fe = WhisperFeatureExtractor(chunk_length=8)
        self.complete(np.zeros(RATE_IN, dtype=np.float32))  # warm-up

    def complete(self, audio: np.ndarray) -> float:
        n = 8 * RATE_IN
        audio = audio[-n:]
        if len(audio) < n:
            audio = np.concatenate([np.zeros(n - len(audio), dtype=np.float32), audio])
        f = self.fe(audio, sampling_rate=RATE_IN, return_tensors="np", padding="max_length",
                    max_length=n, truncation=True, do_normalize=True).input_features.astype(np.float32)
        v = float(self.sess.run(None, {"input_features": f})[0][0][0])
        return v if 0.0 <= v <= 1.0 else float(1 / (1 + np.exp(-v)))


class FixedTurn:
    """Test stand-in for Smart Turn: always the same probability."""

    def __init__(self, p: float = 0.9):
        self.p = p

    def complete(self, audio) -> float:
        return self.p
