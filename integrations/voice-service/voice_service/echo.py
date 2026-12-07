"""Speech over the reply that is not explained by the reply's own audio (lamp parity: duplex.rs yields only on
speech beyond its echo reference). Two checks:

- EchoGate, per 20 ms mic frame: Silero's "speech" counts only when the mic level is above the expected echo,
  the reply's own playback level over the last lag_ms (client and room lag) times the learned coupling, plus a
  margin. The coupling is learned from reply frames that Silero calls silence.
- strip_echo_words: interim STT words that repeat a run of 2+ words of the reply being played are dropped
  before the cut-in's words are counted, so our own words never commit a cut-in.
"""
import re

import numpy as np

OUT_FRAME = 960   # 20 ms of 24 kHz PCM16
DECAY = 0.995     # per 20 ms frame: about -2 dB a second
PEAK_MAX = 0.15   # a mic/playback ratio above this (about -16 dB) is not taken as echo
G_MIN = 0.01
RISE = 1.02       # judge_first: a speech frame raises the coupling by at most 2 % (about 0.17 dB)


def rms(pcm: bytes) -> float:
    x = np.frombuffer(pcm, dtype="<i2").astype(np.float32)
    return float(np.sqrt(np.mean(x * x))) if len(x) else 0.0


def envelope(pcm: bytes) -> list[float]:
    """Playback level per 20 ms of a downlink chunk."""
    return [rms(pcm[i:i + OUT_FRAME]) for i in range(0, len(pcm) - OUT_FRAME + 1, OUT_FRAME)] or [rms(pcm)]


class EchoGate:
    def __init__(self, margin_db: float = 6.0, lag_ms: int = 300, coupling0: float = 0.25, yield_margin_db: float = 0.0,
                 peak_max: float = PEAK_MAX, judge_first: bool = False):
        self.peak_max = peak_max
        # judge_first: judge the frame against the coupling learned BEFORE it, and let a speech frame raise the
        # coupling only slowly (RISE per frame). Otherwise a person's quiet word raises the coupling with its own
        # first frames and is then taken as echo.
        self.judge_first = judge_first
        self.margin = 10 ** (margin_db / 20)
        self.yield_margin = 10 ** (yield_margin_db / 20)
        self.soft = False      # the last frame: speech above the expected echo with the (lower) yield margin
        self.lag_frames = max(1, lag_ms // 20)
        self.g = coupling0
        self.counts = {"frames": 0, "speech": 0, "gated": 0}

    def expected(self, env: list[float], pos_ms: float) -> float:
        hi = min(len(env), int(pos_ms // 20) + 1)
        lo = max(0, hi - self.lag_frames - 1)
        return self.g * max(env[lo:hi], default=0.0)

    def allow(self, mic: bytes, voiced: bool, env: list[float], pos_ms: float) -> bool:
        """True when the frame is speech beyond the reply's echo."""
        self.counts["frames"] += 1
        hi = min(len(env), int(pos_ms // 20) + 1)
        ref = max(env[max(0, hi - self.lag_frames - 1):hi], default=0.0)
        level = rms(mic)
        if self.judge_first:
            self.soft = bool(voiced) and (ref <= 0 or level > self.g * ref * self.yield_margin)
            ok = bool(voiced) and (ref <= 0 or level > self.g * ref * self.margin)
            if ref > 300:
                ratio = level / ref
                if ratio < self.peak_max:
                    ratio = min(ratio, self.g * RISE) if voiced else ratio
                    self.g = max(self.g * DECAY, ratio, G_MIN)
                else:
                    self.g = max(self.g * DECAY, G_MIN)
            if not voiced:
                return False
            self.counts["speech"] += 1
            if not ok:
                self.counts["gated"] += 1
            return ok
        if ref > 300:
            # The coupling: a peak tracker of mic/playback over playing frames, slowly decaying. Ratios above
            # PEAK_MAX are taken as the person (not echo) and do not raise it.
            ratio = level / ref
            self.g = max(self.g * DECAY, ratio if ratio < self.peak_max else 0.0, G_MIN)
        self.soft = bool(voiced) and (ref <= 0 or level > self.g * ref * self.yield_margin)
        if not voiced:
            return False
        self.counts["speech"] += 1
        if ref <= 0 or level > self.g * ref * self.margin:
            return True
        self.counts["gated"] += 1
        return False


def _norm(text: str) -> list[str]:
    return [w for w in re.sub(r"[^\w\s'-]", " ", text.lower()).split() if w]


def drop_echo_prefix(heard: str, played: str) -> tuple[str, int]:
    """A turn that begins with the lamp's own words (heard through the mic before the person cut in): drop the
    longest leading run of 3+ words found, in order, in the played text, never the whole turn. Returns (the rest, words dropped)."""
    raw = heard.split()
    h = [(_norm(w) or [""])[0] for w in raw]
    p = _norm(played)
    if len(h) < 2 or len(p) < 2:
        return heard, 0
    best = 0
    for i in range(len(p)):
        n = 0
        while n < len(h) and i + n < len(p) and h[n] == p[i + n]:
            n += 1
        best = max(best, n)
    if best < 3 or best >= len(h):
        return heard, 0     # a short match, or the whole turn: the person may be repeating the lamp's words
    return " ".join(raw[best:]), best


def strip_echo_runs(heard: str, played: str) -> str:
    """The earlier rule (barge_final_words off): drop every run of 2+ heard words that also appears, in order, in
    the played text."""
    h, p = _norm(heard), _norm(played)
    if len(h) < 2 or len(p) < 2:
        return " ".join(h)
    pairs = {(p[i], p[i + 1]) for i in range(len(p) - 1)}
    drop = [False] * len(h)
    for i in range(len(h) - 1):
        if (h[i], h[i + 1]) in pairs:
            drop[i] = drop[i + 1] = True
    return " ".join(w for w, d in zip(h, drop) if not d)


def strip_echo_words(heard: str, played: str) -> str:
    """Drop every run of 2+ heard words that also appears, in order, in the played text, and, in a short (1-2 word)
    utterance, any word that is in the played text (stop words aside), since one word can commit a cut-in."""
    from .languages import CUT_IN_STOPS as STOP_PHRASES
    h, p = _norm(heard), _norm(played)
    if not h or not p:
        return " ".join(h)
    if len(h) < 2 or len(p) < 2:
        ps = set(p)
        return " ".join(w for w in h if w not in ps or w in STOP_PHRASES)
    pairs = {(p[i], p[i + 1]) for i in range(len(p) - 1)}
    drop = [False] * len(h)
    for i in range(len(h) - 1):
        if (h[i], h[i + 1]) in pairs:
            drop[i] = drop[i + 1] = True
    ps = set(p) if len(h) <= 2 else set()   # lone words only: a longer utterance keeps its common words
    return " ".join(w for w, d in zip(h, drop) if not d and (w not in ps or w in STOP_PHRASES))
