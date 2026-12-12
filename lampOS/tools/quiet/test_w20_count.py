#!/usr/bin/env python3
"""Tests for w20_count.py on made-up times. No words."""

import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import w20_count as wc  # noqa: E402

TRIALS = [
    # trial kind gap call_start said_end room_start room_end
    ("1", "O", "2", 0, 6, 8, 20),
    ("2", "S", "12", 60, 66, 78, 90),
    ("3", "O", "12", 120, "-", 138, 150),
    ("4", "S", "2", 180, 186, 188, 200),
]
ANSWERS = [
    (1, "called"),
    (61, "called"),
    (79, "going_on"),      # trial 2: room reply, own gap 13 s
    (95, "going_on"),      # trial 2: its chain
    (121, "called"),
    (181, "called"),
    (189, "going_on"),     # trial 4: room reply, own gap 3 s
]


def write(tmp):
    tp, ap = Path(tmp) / "T.tsv", Path(tmp) / "A.tsv"
    with open(tp, "w") as f:
        f.write("trial\tkind\tgap\tcall_start\tsaid_end\troom_start\troom_end\n")
        for r in TRIALS:
            f.write("\t".join(map(str, r)) + "\n")
    with open(ap, "w") as f:
        f.write("t\twhy\n")
        for t, w in ANSWERS:
            f.write(f"{t}\t{w}\n")
    return tp, ap


class W20(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        tp, ap = write(self.tmp.name)
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            wc.main(["w20_count.py", str(tp), str(ap)])
        self.out = buf.getvalue().splitlines()

    def tearDown(self):
        self.tmp.cleanup()

    def line(self, start):
        return next(ln for ln in self.out if ln.startswith(start))

    def test_trials(self):
        self.assertIn("room_replies=0 chain_after=0", self.line("TRIAL 1 "))
        self.assertIn("room_replies=1 chain_after=1 whys=going_on,going_on own_gaps=13.0",
                      self.line("TRIAL 2 "))
        self.assertIn("void", self.line("TRIAL 3 "))

    def test_kinds(self):
        o = self.line("KIND O gap=all")
        self.assertIn("valid=1 answered_the_room=0", o)
        s = self.line("KIND S gap=all")
        self.assertIn("valid=2 answered_the_room=2 share=1.000", s)
        self.assertIn("replies_with_chains=3", s)
        self.assertIn("held_by_10s=1/2 held_by_12s=1/2 held_by_15s=0/2", s)

    def test_void(self):
        self.assertEqual(self.line("VOID"), "VOID 1 of 4 (call not answered)")

    def test_upper95(self):
        self.assertAlmostEqual(wc.upper95(0, 18), 1 - 0.05 ** (1 / 18), places=6)
        self.assertGreater(wc.upper95(1, 18), wc.upper95(0, 18))
        self.assertEqual(wc.upper95(3, 3), 1.0)


if __name__ == "__main__":
    unittest.main()
