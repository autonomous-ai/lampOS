#!/usr/bin/env python3
"""Tests for repeat_hold.py on made-up sound: a clip looping every 35.85 s
under room noise, fresh sounds between, and one kit clip played twice.
No recorded sound and no words are used."""

import contextlib
import io
import sys
import tempfile
import unittest
import wave
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).parent))
import repeat_hold as rh  # noqa: E402

RATE = 16000
LOOP = 35.85
OCC = 12


def clip(seed, seconds):
    """Speech-like sound: 100 ms pieces, each a few random tones and a
    little noise, so its spectrum moves the way speech's does."""
    g = np.random.default_rng(seed)
    out = []
    t = np.arange(int(0.1 * RATE)) / RATE
    for _ in range(int(seconds / 0.1)):
        piece = np.zeros_like(t)
        for _ in range(4):
            piece += g.uniform(0.2, 1.0) * np.sin(2 * np.pi * g.uniform(300, 3000) * t)
        piece += 0.1 * g.standard_normal(len(t))
        out.append(piece * g.uniform(0.3, 1.0))
    return np.concatenate(out) * 2500.0


def build(tmp):
    g = np.random.default_rng(7)
    total = 5 + LOOP * OCC + 20
    x = g.standard_normal(int(total * RATE)) * 250.0
    loop = clip(1, 8.0)
    lines, plays = [], []
    req = 0

    def put(sound, at, gain=1.0):
        a = int(at * RATE)
        x[a:a + len(sound)] += sound * gain

    for k in range(OCC):
        t0 = 5 + LOOP * k
        put(loop, t0, g.uniform(0.8, 1.2))
        j = g.uniform(-0.3, 0.3, 4)
        lines.append((req, t0 + 0.2 + j[0], t0 + 3.5 + j[1], 1, "called", t0 + 3.9))
        lines.append((req + 1, t0 + 4.0 + j[2], t0 + 7.8 + j[3], 1, "going_on", t0 + 7.8 + j[3] + 4.0))
        req += 2
    for n, k in enumerate((0, 3, 6, 9)):
        at = 5 + LOOP * k + 18
        put(clip(100 + n, 3.0), at)
        lines.append((req, at, at + 3.0, 0, "-", None))
        req += 1
    kit = clip(50, 3.0)
    for k in (2, 7):
        at = 5 + LOOP * k + 26
        put(kit, at)
        plays.append((at - 0.1, at + 3.1))
        lines.append((req, at, at + 3.0, 1, "called", at + 6.0))
        req += 1
    wav = Path(tmp) / "night.wav"
    with wave.open(str(wav), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(np.clip(x, -32000, 32000).astype("<i2").tobytes())
    lp = Path(tmp) / "LINES.tsv"
    with open(lp, "w") as f:
        f.write("req\tstart\tend\tanswered\twhy\tsaid_end\n")
        for r, s, e, a, why, se in lines:
            f.write(f"{r}\t{s:.3f}\t{e:.3f}\t{a}\t{why}\t{'-' if se is None else f'{se:.3f}'}\n")
    pp = Path(tmp) / "PLAYS.tsv"
    with open(pp, "w") as f:
        f.write("start\tend\n")
        for s, e in plays:
            f.write(f"{s:.3f}\t{e:.3f}\n")
    return wav, lp, pp


def run(*args):
    buf = io.StringIO()
    with contextlib.redirect_stdout(buf):
        rh.main(["repeat_hold.py", *map(str, args)])
    return buf.getvalue()


def field(out, head, key, nth=0):
    rows = [ln for ln in out.splitlines() if ln.startswith(head)]
    for tok in rows[nth].split():
        if tok.startswith(key + "="):
            return tok.split("=", 1)[1]
    raise KeyError(key)


class RepeatHold(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        wav, lp, pp = build(cls.tmp.name)
        cls.out = run(wav, lp, pp)
        cls.wav, cls.lp = wav, lp

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_night_counts(self):
        self.assertEqual(field(self.out, "NIGHT", "answered_outside_plays"), str(2 * OCC))
        self.assertEqual(field(self.out, "NIGHT", "play_lines"), "2")

    def test_loop_held_from_its_second_hearing(self):
        # lookback 60 s: only the first pass of the loop is answered
        self.assertEqual(field(self.out, "HOLD", "after", 0), "2")
        self.assertEqual(field(self.out, "HOLD", "heads_held", 0), str(OCC - 1))
        sound = [ln for ln in self.out.splitlines() if ln.startswith("SOUND ")][0]
        self.assertIn("first_held_at_hearing=2", sound)

    def test_matched_lags_sit_on_the_loop(self):
        near = field(self.out, "MATCHES", f"lag_within_1s_of_{LOOP}s_multiple")
        a, b = near.split("/")
        self.assertEqual(a, b)
        self.assertGreater(int(b), 0)

    def test_fresh_sounds_never_held(self):
        held_lines = int(field(self.out, "HOLD", "held_lines", 2))
        # every loop line from the second pass, and the kit's second play
        self.assertEqual(held_lines, 2 * (OCC - 1) + 1)

    def test_kit_repeat_is_the_cost(self):
        self.assertEqual(field(self.out, "HOLD", "play_answers_held", 0), "0")  # 179 s apart
        self.assertEqual(field(self.out, "HOLD", "play_answers_held", 1), "1")
        self.assertEqual(field(self.out, "HOLD", "play_answers_held", 2), "1")

    def test_without_plays_file(self):
        out = run(self.wav, self.lp)
        self.assertEqual(field(out, "NIGHT", "play_lines"), "0")

    def test_going_on_needs_a_kept_answer(self):
        lines = [
            {"start": 0.0, "end": 2.0, "answered": True, "why": "called", "said_end": 6.0},
            {"start": 10.0, "end": 12.0, "answered": True, "why": "going_on", "said_end": 16.0},
            {"start": 30.0, "end": 32.0, "answered": True, "why": "going_on", "said_end": 36.0},
        ]
        self.assertEqual(rh.replay(lines, set()), [0, 1, 2])
        self.assertEqual(rh.replay(lines, {0}), [])
        self.assertEqual(rh.replay(lines, {1}), [0])


if __name__ == "__main__":
    unittest.main()
